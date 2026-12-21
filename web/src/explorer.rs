use super::*;
use mata_shared::FileAction as Op;

fn act(u: Ui, op: Op) {
    u.space.menu.set(None);
    u.space.fs_error.set(String::new());
    send(Cmd::Files(u.state.with_untracked(|s| s.epoch), op))
}
pub fn view_panel(u: Ui, which: &str) {
    u.collapsed.set(false);
    u.space.menu.set(None);
    if which == "Git" {
        if !u.git_visible.get_untracked() {
            git::open(u)
        }
        return;
    }
    u.git_visible.set(false);
    u.right_hidden.set(which == "Sessions");
    u.find.set(which == "Search");
    u.files.set(which == "Explorer");
}
fn join(dir: &str, leaf: &str) -> String {
    if dir.is_empty() {
        leaf.to_owned()
    } else {
        format!("{dir}/{leaf}")
    }
}
fn parent(path: &str) -> String {
    path.rsplit_once('/')
        .map_or(String::new(), |(p, _)| p.to_owned())
}
fn folder(u: Ui, name: &str) -> bool {
    name.is_empty()
        || u.state
            .with_untracked(|s| s.folders.iter().any(|f| f == name))
}
fn directory(u: Ui) -> String {
    let p = u.space.selected.get_untracked();
    if folder(u, &p) { p } else { parent(&p) }
}
fn expand(u: Ui, path: &str) {
    let mut ancestor = path;
    while !ancestor.is_empty() {
        u.space.expanded.update(|v| {
            if !v.iter().any(|s| s == ancestor) {
                v.push(ancestor.to_owned())
            }
        });
        ancestor = ancestor.rsplit_once('/').map_or("", |(dir, _)| dir);
    }
}
fn name(u: Ui, kind: &'static str) {
    let w = u.space;
    w.menu.set(None);
    w.fs_error.set(String::new());
    let path = w.selected.get_untracked();
    let dir = if kind == "Rename" {
        parent(&path)
    } else {
        directory(u)
    };
    expand(u, &dir);
    w.naming.set(Some((kind, dir)));
    request_animation_frame(move || {
        if let Some(el) = document()
            .get_element_by_id("new-name")
            .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
        {
            el.scroll_into_view();
            let _ = el.focus();
            if kind == "Rename" {
                let leaf = path.rsplit('/').next().unwrap_or_default();
                el.set_value(leaf);
                let _ = el.set_selection_range(
                    0,
                    leaf.rsplit_once('.')
                        .map_or(leaf, |(stem, _)| stem)
                        .encode_utf16()
                        .count() as u32,
                );
            }
        }
    });
}
fn input(u: Ui, dir: &str) -> impl IntoView + use<> {
    let w = u.space;
    let dir = dir.to_owned();
    view! {{move||w.naming.get().filter(|(_,p)|p==&dir).map(|(kind,p)|{
        view!{<input class="box" id="new-name" placeholder=kind aria-label=kind on:keydown=move|e|{
            e.stop_propagation();
            if e.key()=="Escape"{w.naming.set(None);w.fs_error.set(String::new())}
            else if e.key()=="Enter"&&!e.is_composing(){
                let value=field("new-name");
                if value.is_empty()||value.starts_with(['/',char::from(92)]){w.fs_error.set("Enter a relative name.".into());return}
                let dest=join(&p,&value.replace(char::from(92),"/"));
                act(u,if kind=="Rename"{Op::Move(w.selected.get_untracked(),dest)}else{Op::Create(dest,kind=="New folder")})
            }
        }/>}
    })}}
}
fn open(u: Ui, path: &str, is_dir: bool) {
    let w = u.space;
    w.selection.set(vec![]);
    w.selected.set(path.into());
    w.menu.set(None);
    if is_dir {
        w.expanded.update(|v| {
            if v.iter().any(|p| p == path) {
                v.retain(|p| p != path)
            } else {
                v.push(path.to_owned())
            }
        })
    } else {
        w.only_agent.set(false);
        send(Cmd::Read(path.into()))
    }
}
fn visible(u: Ui) -> Vec<(String, bool)> {
    let w = u.space;
    let q = u.file_filter.get().to_lowercase();
    let expanded = w.expanded.get();
    u.state.with(|s| {
        let mut rows = s
            .folders
            .iter()
            .map(|p| (p, true))
            .chain(s.files.iter().map(|p| (p, false)))
            .filter(|(p, _)| {
                if !q.is_empty() {
                    return p.to_lowercase().contains(&q);
                }
                let mut path = p.as_str();
                while let Some((ancestor, _)) = path.rsplit_once('/') {
                    if !expanded.iter().any(|p| p == ancestor) {
                        return false;
                    }
                    path = ancestor;
                }
                true
            })
            .collect::<Vec<_>>();
        rows.sort_by_key(|(p, dir)| {
            let mut fields = p.split('/').map(|f| (false, f)).collect::<Vec<_>>();
            if let Some(last) = fields.last_mut() {
                last.0 = !*dir
            }
            fields
        });
        rows.into_iter().map(|(p, d)| (p.clone(), d)).collect()
    })
}
fn selected(u: Ui, path: &str) -> Vec<String> {
    let list = u.space.selection.get_untracked();
    if list.iter().any(|item| item == path) {
        list
    } else {
        vec![path.to_string()]
    }
}
fn pick(u: Ui, path: &str, range: bool) {
    let w = u.space;
    if range {
        let items = visible(u);
        let anchor = w.selected.get_untracked();
        if let (Some(a), Some(b)) = (
            items.iter().position(|p| p.0 == anchor),
            items.iter().position(|p| p.0 == path),
        ) {
            w.selection.set(
                items[a.min(b)..=a.max(b)]
                    .iter()
                    .map(|p| p.0.clone())
                    .collect(),
            );
            return;
        }
    }
    let mut files = w.selection.get_untracked();
    let anchor = w.selected.get_untracked();
    if files.is_empty() && !anchor.is_empty() {
        files.push(anchor)
    }
    if files.iter().any(|s| s == path) {
        files.retain(|s| s != path)
    } else {
        files.push(path.into())
    }
    w.selected.set(files.last().cloned().unwrap_or_default());
    w.selection.set(files);
}
fn clear_drag(u: Ui) {
    u.space.dragging.set(vec![]);
    u.space.drop_dir.set(None);
}
fn move_here(u: Ui, dir: String) {
    let items = u.space.dragging.get_untracked();
    clear_drag(u);
    if !items.is_empty() {
        act(u, Op::Transfer(items, dir, true))
    }
}
fn row(u: Ui, path: String, is_dir: bool) -> impl IntoView + use<> {
    let w = u.space;
    let target = path.clone();
    let key = path.clone();
    let focus = path.clone();
    let active = path.clone();
    let drag = path.clone();
    let dest = path.clone();
    let hover = path.clone();
    let mark = path.clone();
    let aria = path.clone();
    let filename = path.rsplit('/').next().unwrap_or_default().to_owned();
    let indent = path.matches('/').count() * 13 + 5;
    let icon = if is_dir {
        icon!("folder").into_any()
    } else if filename.ends_with(".md") || filename.ends_with(".txt") {
        icon!("file-text").into_any()
    } else {
        icon!("file-code").into_any()
    };
    let label = path.clone();
    let flag = u
        .state
        .with_untracked(|s| {
            s.repo.as_ref().and_then(|repo| {
                repo.entries
                    .iter()
                    .find(|(_, p)| p == &path)
                    .map(|(f, _)| f.clone())
            })
        })
        .unwrap_or_default();
    view! {<button class="row tree-row" role="treeitem" style:padding-left=format!("{indent}px") title=path.clone()
    class:selected=move||w.selected.with(|p|p==&active)||w.selection.with(|v|v.contains(&active))
    aria-selected=move||(w.selected.with(|p|p==&aria)||w.selection.with(|v|v.contains(&aria))).to_string()
    draggable="true" class:drop-target=move||w.drop_dir.with(|d|d.as_ref()==Some(&mark))
    on:dragstart=move |_|{w.dragging.set(selected(u,&drag))}
    on:dragover=move|e|{e.prevent_default();e.stop_propagation();if is_dir&&!w.dragging.with_untracked(Vec::is_empty){w.drop_dir.set(Some(hover.clone()))}else{w.drop_dir.set(None)}}
    on:drop=move|e|{e.prevent_default();e.stop_propagation();if is_dir{move_here(u,dest.clone())}else{clear_drag(u)}}
    on:dragend=move |_|clear_drag(u)
    on:click=move |e|if e.ctrl_key()||e.meta_key()||e.shift_key(){pick(u,&target,e.shift_key())}else{open(u,&target,is_dir)}
    on:keydown=move|e|{
        if matches!(e.key().as_str(),"ArrowUp"|"ArrowDown"){
            e.prevent_default();
            let down=e.key()=="ArrowDown";
            let mut el=e.target().and_then(|t|t.dyn_into::<web_sys::Element>().ok());
            while let Some(current)=el{
                el=if down{current.next_element_sibling()}else{current.previous_element_sibling()};
                if let Some(row)=&el && row.get_attribute("role").as_deref()==Some("treeitem"){
                    let name=row.get_attribute("title").unwrap_or_default();
                    if e.shift_key(){pick(u,&name,true)}else{w.selection.set(vec![]);w.selected.set(name)}
                    if let Some(item)=row.dyn_ref::<web_sys::HtmlElement>(){let _=item.focus();}
                    break
                }
            }
        }
        if e.key()=="F2"{w.selection.set(vec![]);w.selected.set(key.clone());name(u,"Rename");e.prevent_default()}
        if e.key()=="ContextMenu"||e.shift_key()&&e.key()=="F10"{w.selected.set(key.clone());w.menu.set(Some((110,160)));e.prevent_default()}
    }
    on:contextmenu=move|e|{e.prevent_default();e.stop_propagation();w.selection.set(selected(u,&focus));w.selected.set(focus.clone());w.menu.set(Some((e.client_x(),e.client_y())))}>
    {if is_dir{view!{<span class="twisty" class:expanded=move||w.expanded.with(|v|v.contains(&label))>{icon!("chevron-right")}</span>}.into_any()}else{view!{<span class="twisty"></span>}.into_any()}}
    {icon}<span class="leaf">{filename}</span><small>{flag}</small>
    </button>
    {is_dir.then(||input(u,&path))}}
}
fn menu(u: Ui, x: i32, y: i32) -> impl IntoView {
    let w = u.space;
    let path = w.selected.get_untracked();
    let is_dir = folder(u, &path);
    let root = path.is_empty();
    let height = window()
        .inner_height()
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(700.) as i32;
    let width = window()
        .inner_width()
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(720.) as i32;
    let pos = format!(
        "left:{}px;top:{}px",
        x.min(width - 245).max(5),
        y.min(height - 470).max(5)
    );
    let p = move || w.selected.get_untracked();
    let dismiss = move || w.menu.set(None);
    let many = selected(u, &path).len() > 1;
    view! {<div class="catch" on:click=move |_|dismiss() on:contextmenu=move|e|{e.prevent_default();dismiss()}></div>
    <div class="context" role="menu" style=pos>
    <div hidden=!many>
    <button on:click=move |_|{dismiss();u.modal.set("folder-context")}>"Add to Agent Context"</button>
    <button on:click=move |_|{dismiss();w.clipboard.set(Some((selected(u,&p()),true)))}>"Cut"</button>
    <button on:click=move |_|{dismiss();w.clipboard.set(Some((selected(u,&p()),false)))}>"Copy"</button>
    <button on:click=move |_|{dismiss();copy(u,selected(u,&p()).join("\n"))}>"Copy Relative Paths"</button>
    <hr/>
    <button class="danger" on:click=move |_|{dismiss();u.modal.set("trash")}>"Move selection to Recycle Bin…"</button>
    </div>
    <div hidden=many>
    <button hidden=is_dir on:click=move |_|open(u,&p(),false)>"Open"</button>
    <button hidden=is_dir on:click=move |_|{dismiss();w.only_agent.set(false);w.editing.set(true);send(Cmd::Side(u.state.with_untracked(|s|s.epoch),Some(p())));request_animation_frame(move||w.render(u,0))}>"Open to Side"</button>
    <button hidden=!is_dir on:click=move |_|name(u,"New file")>"New File"</button>
    <button hidden=!is_dir on:click=move |_|name(u,"New folder")>"New Folder"</button>
    <button on:click=move |_|{dismiss();w.start(u,Some(directory(u)),false)}>"Open in Integrated Terminal"</button>
    <button on:click=move |_|act(u,Op::Reveal(p()))>"Reveal in File Manager"</button>
    <button hidden=root on:click=move |_|{dismiss();if is_dir{u.modal.set("folder-context")}else{act(u,Op::Context(p()))}}>"Add to Agent Context"</button>
    <button hidden=!is_dir||root on:click=move |_|{dismiss();w.folder.set(p());view_panel(u,"Search");request_animation_frame(move||if let Some(i)=document().get_element_by_id("grep").and_then(|v|v.dyn_into::<HtmlInputElement>().ok()){let _=i.focus();})}>"Find in Folder"</button>
    <hr/>
    <button hidden=root on:click=move |_|{dismiss();w.clipboard.set(Some((vec![p()],true)))}>"Cut"</button>
    <button hidden=root on:click=move |_|{dismiss();w.clipboard.set(Some((vec![p()],false)))}>"Copy"</button>
    <button hidden=!is_dir disabled=move||w.clipboard.get().is_none() on:click=move |_|{
        if let Some((from,cut))=w.clipboard.get_untracked(){
            act(u,Op::Transfer(from,p(),cut))
        }
    }>"Paste"</button>
    <button hidden=root on:click=move |_|{
        let path=p();let leaf=path.rsplit('/').next().unwrap_or_default();
        let copy=if let Some((stem,ext))=leaf.rsplit_once('.') {format!("{stem} copy.{ext}")}else{format!("{leaf} copy")};
        act(u,Op::Copy(path.clone(),join(&parent(&path),&copy)))
    }>"Duplicate"</button>
    <button on:click=move |_|{dismiss();let full=u.state.with_untracked(|s|s.root.clone());copy(u,if root{full}else{format!("{full}\\{}",p().replace('/',"\\"))})}>"Copy Path"</button>
    <button hidden=root on:click=move |_|{dismiss();copy(u,p())}>"Copy Relative Path"</button>
    <hr/>
    <button hidden=root on:click=move |_|name(u,"Rename")>"Rename"<kbd>"F2"</kbd></button>
    <button hidden=!root on:click=move |_|act(u,Op::Refresh)>"Refresh"</button>
    <button hidden=!root on:click=move |_|{dismiss();w.expanded.set(vec![])}>"Collapse All"</button>
    <button class="danger" hidden=root on:click=move |_|{dismiss();u.modal.set("trash")}> "Move to Recycle Bin…"</button>
    </div></div>}
}
pub fn copy(u: Ui, s: String) {
    let promise = window().navigator().clipboard().write_text(&s);
    wasm_bindgen_futures::spawn_local(async move {
        if wasm_bindgen_futures::JsFuture::from(promise).await.is_err() {
            u.notice.set("Clipboard unavailable.".into())
        }
    });
}
pub fn confirm(u: Ui) -> impl IntoView {
    let trash = u.modal.get_untracked() == "trash";
    let path = u.space.selected.get_untracked();
    let items = selected(u, &path);
    let blocked = trash
        && u.space.dirty.with_untracked(|paths| {
            paths.iter().any(|p| {
                items
                    .iter()
                    .any(|path| p == path || p.starts_with(&format!("{path}/")))
            })
        });
    view! {<h2>{if trash{"Move to Recycle Bin?"}else{"Attach folder?"}}</h2><pre>{items.join("\n")}</pre>
    <p>{if blocked{"Save or discard unsaved edits in this selection first."}else if trash{"This moves the item and its contents to the Windows Recycle Bin. Restore it from there if needed."}else{"Preview up to 30 indexed text files and 128 KiB in your draft. Hidden, ignored, sensitive and binary files are excluded. Nothing is sent until you submit."}}</p>
    <footer><button on:click=move |_|u.modal.set("")>"Cancel"</button><button disabled=blocked class="primary" on:click=move |_|{
        u.modal.set("");act(u,if trash{Op::Trash(items.clone())}else{Op::AttachMany(items.clone())})
    }>{if trash{"Move to Recycle Bin"}else{"Attach to draft"}}</button></footer>}
}
pub fn tree(u: Ui) -> impl IntoView {
    let w = u.space;
    view! {<div class="tree-wrap">
    {sessions::roots(u)}
    <div class="tree-head"><strong>"Explorer"</strong><div class="grow"></div>
    <button title="New File" on:click=move |_|name(u,"New file")>{icon!("square-pen")}</button>
    <button title="New Folder" on:click=move |_|name(u,"New folder")>{icon!("folder-open")}</button>
    <button title="Refresh Explorer" on:click=move |_|act(u,Op::Refresh)>{icon!("rotate-ccw")}</button>
    <button title="Collapse All" on:click=move |_|w.expanded.set(vec![])>{icon!("chevron-down")}</button></div>
    <input class="tree-filter" aria-label="Filter files" placeholder="Filter files" prop:value=move||u.file_filter.get() on:input=move|e|u.file_filter.set(event_target_value(&e))/>
    <small class="fs-error" role="alert">{move||w.fs_error.get()}</small>
    <div class="tree" role="tree" aria-multiselectable="true"
    class:drop-target=move||w.drop_dir.with(|p|p.as_deref()==Some(""))
    on:dragover=move|e|{e.prevent_default();if !w.dragging.with_untracked(Vec::is_empty){w.drop_dir.set(Some(String::new()))}}
    on:drop=move |e|{e.prevent_default();move_here(u,String::new())}
    on:contextmenu=move|e|{e.prevent_default();w.selection.set(vec![]);w.selected.set(String::new());w.menu.set(Some((e.client_x(),e.client_y())))}>
    {input(u,"")}
    {move||{
        let rows=visible(u);
        rows.into_iter().map(|(p,d)|row(u,p,d)).collect_view()
    }}
    </div>
    {move||w.menu.get().map(|(x,y)|menu(u,x,y))}
    </div>}
}

pub fn browse(u: Ui) {
    u.modal.set("");
    if u.space.dirty.with_untracked(Vec::is_empty) {
        send(Cmd::Folder)
    } else {
        u.notice
            .set("Save or discard open edits before changing projects.".into())
    }
}
pub fn projects(u: Ui) -> impl IntoView {
    let room = u.space.dirty.with_untracked(Vec::is_empty);
    view! {<h2>"Projects"</h2>
    {sessions::roots(u)}
    <p class="destination">{u.state.with_untracked(|s|s.root.clone())}</p>
    <div class="gitbuttons">
    <button class="primary" disabled=!room on:click=move |_|browse(u)>{icon!("folder-open")}"Open Folder"</button>
    <button on:click=move |_|{u.modal.set("");act(u,Op::Reveal(String::new()))}>"Reveal"</button>
    <button on:click=move |_|copy(u,u.state.with_untracked(|s|s.root.clone()))>"Copy Path"</button>
    </div>
    {(!room).then_some("Save or discard open edits before switching projects.")}
    {u.state.with_untracked(|s|s.recent.iter().map(|(t,path,_)|{
        let id=*t;
        view!{<button class="resume row" disabled=!room on:click=move |_|send(Cmd::Resume(id))>{icon!("folder")}<span title=path.clone()>{path.clone()}</span></button>}
    }).collect_view())}
    <p>"Running terminals stay with their original folder until you end them or quit Mata."</p>
    <footer><button disabled=!room on:click=move |_|{u.modal.set("");send(Cmd::CloseProject(u.state.with_untracked(|s|s.epoch)))}>"Close Project"</button></footer>}
}
