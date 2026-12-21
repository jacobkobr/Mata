use super::*;
use mata_shared::{Session, WorkspaceAction as Root};

#[derive(Clone)]
pub struct Target {
    row: Session,
    archived: bool,
    x: i32,
    y: i32,
}

pub fn label(root: &str) -> &str {
    root.rsplit(['/', '\\']).next().unwrap_or(root)
}
pub fn allowed(u: Ui) -> bool {
    if u.space.dirty.with_untracked(Vec::is_empty) {
        true
    } else {
        u.notice
            .set("Save or discard open edits before switching folders.".into());
        false
    }
}
pub fn workspace(u: Ui, op: Root) {
    if !matches!(op, Root::AddFolders) && !allowed(u) {
        return;
    }
    u.modal.set("");
    send(Cmd::Workspace(u.state.with_untracked(|s| s.epoch), op))
}
pub fn roots(u: Ui) -> impl IntoView {
    view! {
        <div class="workspace-folders">
            <div class="root-heading"><strong>"Workspace"</strong>
            <button title="Add folders to workspace" aria-label="Add folders to workspace" on:click=move |_|workspace(u,Root::AddFolders)>{icon!("plus")}</button></div>
            {move||u.state.with(|s|s.roots.iter().map(|path|{
                let path=path.clone();
                let root=path.clone();let other=path.clone();
                let selected=s.root==path;
                let text=folder_label(&path,&s.roots);
                view!{<div class="workspace-root" class:selected=selected>
                <button class="root-open" title=path.clone() aria-pressed=selected.to_string() on:click=move |_|{
                    if !selected {workspace(u,Root::Select(root.clone()))}
                }>{if selected{icon!("folder-open").into_any()}else{icon!("folder").into_any()}}<span>{text}</span></button>
                <button class="root-remove" title="Remove from workspace" aria-label=format!("Remove {} from workspace",label(&path)) on:click=move |_|workspace(u,Root::Remove(other.clone()))>{icon!("x")}</button></div>}
            }).collect_view())}
        </div>
    }
}
pub fn folder_label(path: &str, paths: &[String]) -> String {
    let leaf = label(path);
    if paths
        .iter()
        .any(|p| p != path && label(p).eq_ignore_ascii_case(leaf))
    {
        path.to_owned()
    } else {
        leaf.to_owned()
    }
}
fn title(row: &Session, mode: i32) -> String {
    match (row.title.as_str(), mode) {
        ("Untitled", 0) => "New chat".into(),
        ("Untitled", _) => "New task".into(),
        _ => row.title.clone(),
    }
}
fn item(u: Ui, s: &Snapshot, row: &Session) -> impl IntoView + use<> {
    let mode = s.mode;
    let id = row.thread;
    let selected = id == s.thread;
    let caption = title(row, mode);
    let state = if s.running == Some(id) {
        "Running"
    } else if selected && s.preview.is_some() {
        "Review"
    } else {
        match row.state.as_str() {
            "Interrupted" | "Stopped" | "Needs attention" => &row.state,
            _ => "",
        }
    };
    let cross = mode == 1 && row.project != s.root;
    let target = Target {
        row: row.clone(),
        archived: s.archive_view,
        x: 0,
        y: 0,
    };
    let open = move |x, y| {
        u.session_target.set(Some(Target {
            x,
            y,
            ..target.clone()
        }));
        u.session_menu.set(true);
        request_animation_frame(|| {
            if let Ok(Some(el)) = document().query_selector(".session-menu button")
                && let Some(button) = el.dyn_ref::<web_sys::HtmlElement>()
            {
                let _ = button.focus();
            }
        });
    };
    let dots = open.clone();
    view! {<div class="session-entry" class:selected=selected on:contextmenu=move|e|{
        e.prevent_default();e.stop_propagation();open(e.client_x(),e.client_y())
    }>
        <button class="row" title=caption.clone() aria-current=selected.to_string() on:click=move |_|{
            if !cross || allowed(u){send(Cmd::Open(mode,id))}
        }>
        {if row.pinned{view!{<span class="pinned" title="Pinned">"★"</span>}.into_any()}else{icon!("message-square").into_any()}}
        <span class="session-name">{caption.clone()}</span>
        {(!state.is_empty()).then(||view!{<span class="session-state">{state.to_owned()}</span>})}</button>
        <button class="session-more" title="Session actions" aria-label=format!("Actions for {caption}") aria-haspopup="menu"
          on:click=move|e|{
            if let Some(el)=e.target().and_then(|x|x.dyn_into::<web_sys::Element>().ok()).and_then(|x|x.closest("button").ok().flatten()){
                let rect=el.get_bounding_client_rect();
                dots(rect.left() as i32,rect.bottom() as i32)
            }
        }>{icon!("ellipsis")}</button>
    </div>}
}
pub fn list(u: Ui) -> impl IntoView {
    let collapsed = RwSignal::new(Vec::<String>::new());
    // Preserve the focused row and its scroll position across streamed tokens.
    let rows = Memo::new(move |_| {
        u.state.with(|s| {
            (
                s.mode,
                s.root.clone(),
                s.roots.clone(),
                s.recent.clone(),
                s.thread,
                s.running,
                s.preview.is_some(),
                s.archive_view,
                s.list.clone(),
            )
        })
    });
    view! {
        <div class="session-head">
        <button class:chosen=move||!u.state.with(|s|s.archive_view) aria-pressed=move||(!u.state.with(|s|s.archive_view)).to_string() on:click=move |_|send(Cmd::ArchiveView(false))>{move||if u.state.with(|s|s.mode==1){"Tasks"}else{"Recent"}}</button>
        <button class="archived-view" class:chosen=move||u.state.with(|s|s.archive_view) aria-pressed=move||u.state.with(|s|s.archive_view).to_string() on:click=move |_|send(Cmd::ArchiveView(true))>"Archived"</button>
        </div>
        <nav aria-label="Conversations">
        {move||rows.with(|_|u.state.with_untracked(|s|{
            if s.mode==0 {
                return view!{<div>{s.list.iter().map(|r|item(u,s,r)).collect_view()}
                {s.list.is_empty().then(||view!{<small>"No results"</small>})}</div>}.into_any()
            }
            let mut paths=vec![s.root.clone()];
            for path in s.recent.iter().map(|r|&r.1).chain(s.roots.iter()) {
                if !paths.contains(path){paths.push(path.clone())}
            }
            let search=!u.search.get().is_empty()||s.archive_view;
            view!{<div class="task-groups">
                {paths.iter().filter_map(|path|{
                    let rows=s.list.iter().filter(|r|r.project==*path).collect::<Vec<_>>();
                    if rows.is_empty() && (search||!s.roots.contains(path)){return None}
                    let group=path.clone();let toggle=group.clone();
                    let name=if path.is_empty(){"No folder".to_owned()}else{folder_label(path,&paths)};
                    let active=path==&s.root;
                    let closed=move||collapsed.with(|v|v.contains(&group));let hidden=closed.clone();
                    let count=rows.len();
                    let new_path=path.clone();
                    let new_label=format!("New task in {name}");
                    Some(view!{<section class="task-group">
                        <div class="group-tools">
                        <button class="group-heading" title=path.clone() class:current=active aria-expanded=move||(!closed()).to_string()
                            on:click=move |_|collapsed.update(|v|if v.contains(&toggle){v.retain(|p|p!=&toggle)}else{v.push(toggle.clone())})>
                            {icon!("chevron-down")}{icon!("folder")}<span class="group-label">{name}</span><small>{count}</small>
                        </button>
                        <button class="group-new" hidden=search title=new_label.clone() aria-label=new_label on:click=move |_|{
                            collapsed.update(|v|v.retain(|p|p!=&new_path));
                            if active {send(Cmd::New(1))}else{workspace(u,Root::NewTask(new_path.clone()))}
                        }>{icon!("plus")}</button>
                        </div>
                        <div hidden=hidden>{rows.into_iter().map(|row|item(u,s,row)).collect_view()}</div>
                    </section>})
                }).collect_view()}
                {s.list.is_empty().then(||view!{<small>"No results"</small>})}
            </div>}.into_any()
        }))}
        </nav>
        {move||u.session_menu.get().then(||menu(u))}
    }
}
fn menu(u: Ui) -> impl IntoView {
    let Target {
        row,
        archived,
        x,
        y,
    } = u.session_target.get_untracked().unwrap();
    let t = row.thread;
    let pin = row.pinned;
    let dismiss = move || u.session_menu.set(false);
    let style = format!("left:min({x}px,calc(100vw - 198px));top:min({y}px,calc(100vh - 162px))");
    view! {<div class="catch" on:click=move |_|dismiss() on:contextmenu=move |e|{e.prevent_default();dismiss()}></div>
    <div class="context session-menu" role="menu" style=style on:keydown=move |e|{
        if matches!(e.key().as_str(),"Tab"|"Escape"){dismiss();e.stop_propagation();return}
        if matches!(e.key().as_str(),"ArrowDown"|"ArrowUp")&&let Some(el)=document().active_element(){
            e.prevent_default();
            let down=e.key()=="ArrowDown";
            let next=if down{el.next_element_sibling()}else{el.previous_element_sibling()};
            let next=next.or_else(||document().query_selector(if down{".session-menu button:first-child"}else{".session-menu button:last-child"}).ok().flatten());
            if let Some(b)=next.and_then(|el|el.dyn_into::<web_sys::HtmlElement>().ok()){let _=b.focus();}
        }
    }>
        <button role="menuitem" on:click=move |_|{dismiss();u.modal.set("rename-row");request_animation_frame(||{
            if let Some(input)=document().get_element_by_id("rename-row").and_then(|e|e.dyn_into::<HtmlInputElement>().ok()){let _=input.focus();input.select();}
        })}>{icon!("pencil")}"Rename"</button>
        <button role="menuitem" on:click=move |_|{dismiss();send(Cmd::Mark(t,!pin,archived))}><span class="pinned" aria-hidden="true">"★"</span>{if pin{"Unpin"}else{"Pin to top"}}</button>
        <button role="menuitem" on:click=move |_|{dismiss();send(Cmd::Mark(t,pin,!archived))}>{icon!("history")}{if archived{"Restore"}else{"Archive"}}</button>
        <button role="menuitem" class="danger" on:click=move |_|{dismiss();u.modal.set("delete-row")}>{icon!("trash-2")}"Delete…"</button>
    </div>}
}
pub fn dialog(u: Ui) -> impl IntoView {
    let target = u.session_target.get_untracked().unwrap();
    let t = target.row.thread;
    let delete = u.modal.get_untracked() == "delete-row";
    let save = move || {
        if delete {
            send(Cmd::Delete(t))
        } else {
            let title = field("rename-row");
            if title.trim().is_empty() {
                return;
            }
            send(Cmd::Rename(t, title.trim().into()))
        }
        u.modal.set("");
    };
    view! {
        <h2>{if delete{"Delete this conversation?"}else{"Rename conversation"}}</h2>
        {if delete{view!{<p>{format!("“{}” and its messages and draft will be deleted.",title(&target.row,u.mode()))}</p>}.into_any()}
        else{view!{<input class="box" id="rename-row" maxlength="160" aria-label="Conversation title" value=title(&target.row,u.mode()) on:keydown=move|e|if e.key()=="Enter"&&!e.is_composing(){save()}/>}.into_any()}}
        <footer><button on:click=move |_|u.modal.set("")>"Cancel"</button>
        <button class="primary" on:click=move |_|save()>{if delete{"Delete"}else{"Save"}}</button></footer>
    }
}
