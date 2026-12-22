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
    folder_list(u, ())
}
fn projects(u: Ui) -> impl IntoView {
    let recent = Memo::new(move |_| u.state.with(|s| s.recent.clone()));
    let controls = view! {
        <button class="new" on:click=move |_|explorer::browse(u)>{icon!("folder-open")}"Open folder"</button>
        <details class="recent-folders" hidden=move||recent.with(Vec::is_empty)>
            <summary>"Recent folders"</summary>
            {move||recent.with(|rows|rows.iter().map(|(t,path,n)|{
                let id=*t;
                let name=label(path).to_owned();
                view!{<button class="project resume" title=path.clone() on:click=move |_|{
                    if allowed(u){send(Cmd::Resume(id))}
                }>{icon!("folder")}<span>{name}</span><small>{n.to_string()}</small></button>}
            }).collect_view())}
        </details>
    };
    folder_list(u, controls)
}
fn folder_list(u: Ui, extra: impl IntoView) -> impl IntoView {
    let expanded = RwSignal::new(true);
    let folders = Memo::new(move |_| u.state.with(|s| (s.root.clone(), s.roots.clone())));
    view! {
        <div class="workspace-folders">
            <div class="root-heading">
            <button class="workspace-toggle" aria-expanded=move||expanded.get().to_string()
                on:click=move |_|expanded.update(|v|*v = !*v)>"Workspace"{icon!("chevron-down")}</button>
            <button title="Add folders to workspace" aria-label="Add folders to workspace" on:click=move |_|{expanded.set(true);workspace(u,Root::AddFolders)}>{icon!("plus")}</button></div>
            <div hidden=move||!expanded.get()>
            {move||folders.with(|(current,paths)|paths.iter().map(|path|{
                let path=path.clone();
                let root=path.clone();let other=path.clone();
                let selected=*current==path;
                let text=folder_label(&path,paths);
                view!{<div class="workspace-root" class:selected=selected>
                <button class="root-open" title=path.clone() aria-pressed=selected.to_string() on:click=move |_|{
                    if !selected {workspace(u,Root::Select(root.clone()))}
                }>{if selected{icon!("folder-open").into_any()}else{icon!("folder").into_any()}}<span>{text}</span></button>
                <button class="root-remove" title="Remove from workspace" aria-label=format!("Remove {} from workspace",label(&path)) on:click=move |_|workspace(u,Root::Remove(other.clone()))>{icon!("x")}</button></div>}
            }).collect_view())}
            {extra}
            </div>
        </div>
    }
}
pub fn scope_label(s: &Snapshot) -> String {
    std::iter::once(&s.root)
        .chain(&s.task_folders)
        .map(|p| folder_label(p, &s.roots))
        .collect::<Vec<_>>()
        .join(", ")
}
pub fn check_target(u: Ui) -> impl IntoView {
    u.state.with_untracked(|s| {
        (!s.task_folders.is_empty()).then(|| {
            view! {
                <label for="check-folder">"Run in"</label>
                <select class="box" id="check-folder">
                    {std::iter::once(&s.root).chain(&s.task_folders).map(|path|view!{
                        <option title=path.clone()>{folder_label(path,&s.roots)}</option>
                    }).collect_view()}
                </select>
            }
        })
    })
}
pub fn task_folders(u: Ui) -> impl IntoView {
    let (thread, home, chosen, locked) = u.state.with_untracked(|s| {
        (
            s.thread,
            s.root.clone(),
            s.task_folders.clone(),
            s.preview.is_some() || s.busy || s.checking,
        )
    });
    let selected = RwSignal::new(chosen);
    let remember = RwSignal::new(false);
    let name = label(&home).to_owned();
    let roots = Memo::new(move |_| u.state.with(|s| s.roots.clone()));
    view! {
        <h2>"Task folders"</h2>
        <p>"Ask, Plan and Agent can read indexed files in the folders you select. Review edits together before applying them."</p>
        <div class="scope-list">
        {move||roots.with(|paths|paths.iter().map(|path|{
            let primary=*path==home;
            let key=path.clone();
            let target=path.clone();
            view!{<label class="scope-folder" title=path.clone()>
                <input type="checkbox" disabled=primary||locked prop:checked=move||primary||selected.with(|v|v.contains(&key))
                    on:change=move|e|selected.update(|v|{v.retain(|p|p!=&target);if event_target_checked(&e){v.push(target.clone())}})/>
                <span><strong>{label(path).to_owned()}</strong><small>{path.clone()}</small></span>
                {primary.then_some("Primary")}
            </label>}
        }).collect_view())}
        </div>
        {move||selected.with(|v|v.iter().filter(|path|!roots.with(|list|list.contains(path))).map(|p|view!{
            <p class="destination">{format!("Missing folder · {p}. Add it again or save to exclude it.")}</p>
        }).collect_view())}
        <button class="scope-add" disabled=locked on:click=move |_|send(Cmd::Workspace(u.state.with_untracked(|s|s.epoch),Root::AddFolders))>{icon!("plus")}"Add folders to workspace…"</button>
        <label class="scope-default"><input type="checkbox" disabled=locked on:change=move|e|remember.set(event_target_checked(&e))/>{format!("Also use this selection for new tasks in {name}")}</label>
        {locked.then_some("Finish the current request or review to change folders.")}
        <footer><button on:click=move |_|u.modal.set("")>"Cancel"</button>
        <button class="primary" disabled=locked on:click=move |_|{
            let mut folders=selected.get_untracked();
            folders.retain(|p|roots.with_untracked(|v|v.contains(p)));
            send(Cmd::Session(thread,mata_shared::SessionAction::TaskFolders(folders,remember.get_untracked())));
            u.modal.set("")
        }>"Save selection"</button></footer>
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
        <span class="session-name">{caption.clone()}</span>
        {row.pinned.then(||view!{<span class="pinned" role="img" aria-label="Pinned" title="Pinned">{icon!("pin")}</span>})}
        {(!state.is_empty()).then(||view!{
            <span class="session-state" role="img" data-state=state.to_owned() title=state.to_owned() aria-label=state.to_owned()>
            {match state {
                "Running"=>icon!("rotate-ccw").into_any(),
                "Review"=>icon!("eye").into_any(),
                "Stopped"=>icon!("square").into_any(),
                _=>icon!("circle-alert").into_any(),
            }}</span>
        })}
        {row.unread.then(||view!{<i class="unread-dot" role="img" aria-label="Unread" title="Unread"></i>})}</button>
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
        <button class="archive-back" hidden=move||!u.state.with(|s|s.archive_view)
          on:click=move |_|send(Cmd::ArchiveView(false)) title="Back to recent conversations">{icon!("arrow-left")}"Archived"</button>
        <div class="session-scroll">
        <div class="projects" hidden=move||u.show_search.get()||u.state.with(|s|s.archive_view)>
            {projects(u)}
        </div>
        <nav aria-label="Conversations">
        {move||rows.with(|_|u.state.with_untracked(|s|{
            if s.mode==0 {
                return view!{<div>{grouped(u,s,s.list.iter().collect())}
                {s.list.is_empty().then(||view!{<small>"No results"</small>})}</div>}.into_any()
            }
            let mut paths=s.roots.clone();
            for path in s.recent.iter().map(|r|&r.1).chain(s.list.iter().map(|r|&r.project)) {
                if !paths.contains(path){paths.push(path.clone())}
            }
            // Folder order follows conversation activity, even across workspace switches.
            paths.sort_by_cached_key(|path|std::cmp::Reverse(s.list.iter()
                .filter(|row|row.project==*path)
                .filter_map(|row|row.last_turn.map(|turn|(row.last_sent,turn))).max()));
            let search=!u.search.get().is_empty()||s.archive_view;
            view!{<div class="task-groups">
                {paths.iter().filter_map(|path|{
                    let rows=s.list.iter().filter(|r|r.project==*path).collect::<Vec<_>>();
                    if rows.is_empty() && (search||!s.roots.contains(path)){return None}
                    let group=path.clone();let toggle=group.clone();
                    let name=if path.is_empty(){"No folder".to_owned()}else{folder_label(path,&paths)};
                    let active=path==&s.root;
                    let closed=move||!search&&collapsed.with(|v|v.contains(&group));let hidden=closed.clone();
                    let new_path=path.clone();
                    let new_label=format!("New task in {name}");
                    Some(view!{<section class="task-group">
                        <div class="group-tools">
                        <button class="group-heading" disabled=search title=path.clone() class:current=active aria-expanded=move||(!closed()).to_string()
                            on:click=move |_|collapsed.update(|v|if v.contains(&toggle){v.retain(|p|p!=&toggle)}else{v.push(toggle.clone())})>
                            <span class="group-label">{name}</span>{icon!("chevron-down")}
                        </button>
                        <button class="group-new" hidden=search title=new_label.clone() aria-label=new_label on:click=move |_|{
                            collapsed.update(|v|v.retain(|p|p!=&new_path));
                            if active {send(Cmd::New(1))}else{workspace(u,Root::NewTask(new_path.clone()))}
                        }>{icon!("plus")}</button>
                        </div>
                        <div hidden=hidden>{grouped(u,s,rows)}</div>
                    </section>})
                }).collect_view()}
                {s.list.is_empty().then(||view!{<small>"No results"</small>})}
            </div>}.into_any()
        }))}
        </nav>
        </div>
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

use mata_shared::SessionAction as Op;

pub fn copy(u: Ui, text: String) {
    let result = window().navigator().clipboard().write_text(&text);
    wasm_bindgen_futures::spawn_local(async move {
        if wasm_bindgen_futures::JsFuture::from(result).await.is_err() {
            u.notice.set("Could not copy to the clipboard.".into())
        }
    })
}

fn caption(s: &Snapshot) -> String {
    match (s.title.as_str(), s.mode) {
        ("Untitled", 1) => "New task".into(),
        ("Untitled", _) => "New chat".into(),
        _ => s.title.clone(),
    }
}

fn active_dialog(u: Ui, modal: &'static str) {
    u.session_target
        .set(Some(u.state.with_untracked(|s| Target {
            row: Session {
                last_sent: s.messages.last().and_then(|m| m.sent_at),
                last_turn: s.messages.last().and_then(|m| m.id.parse().ok()),
                project: s.root.clone(),
                thread: s.thread,
                title: s.title.clone(),
                pinned: s.pinned,
                state: String::new(),
                unread: s.unread,
                section: s.section.clone(),
            },
            archived: s.archived,
            x: 0,
            y: 0,
        })));
    u.modal.set(modal);
    if modal == "rename-row" || modal == "section" {
        request_animation_frame(move || {
            if let Some(input) = document()
                .get_element_by_id(modal)
                .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
            {
                let _ = input.focus();
                input.select();
            }
        })
    }
}

fn prompt(m: &Message) -> String {
    split_prompt(m.prompt.strip_suffix(navigator::PLAN).unwrap_or(&m.prompt)).0
}
fn transcript(s: &Snapshot) -> String {
    let mut body = format!("# {}\n", caption(s));
    for m in &s.messages {
        body.push_str(&format!(
            "\n## You\n\n{}\n\n## Mata\n\n{}\n",
            prompt(m),
            m.answer
        ));
    }
    body
}
pub fn heading(u: Ui) -> impl IntoView {
    let completed = move || {
        u.state.with(|s| {
            s.messages
                .iter()
                .rev()
                .find(|m| m.state == "Complete")
                .and_then(|m| m.id.parse::<i64>().ok())
        })
    };
    let answer = move || {
        u.state.with(|s| {
            s.messages
                .iter()
                .rev()
                .find(|m| m.state == "Complete" && !m.answer.is_empty())
                .map(|m| m.answer.clone())
        })
    };
    let empty = move || u.state.with(|s| s.messages.is_empty());
    let pin = move || {
        send(
            u.state
                .with_untracked(|s| Cmd::Mark(s.thread, !s.pinned, s.archived)),
        )
    };
    let archive = move || {
        send(
            u.state
                .with_untracked(|s| Cmd::Mark(s.thread, s.pinned, !s.archived)),
        )
    };
    view! {
    <div class="menu-group conversation">
        <button class="menu-trigger title" title="Session options" aria-haspopup="menu" aria-expanded="false">
            <span>{move||u.state.with(caption)}</span>{icon!("chevron-down")}
        </button>
        <div class="menu-panel" role="menu" aria-label="Conversation">
            <button role="menuitem" tabindex="-1" data-key="p" class="pin" on:click=move |_|pin()>{icon!("pin")}{move||if u.state.with(|s|s.pinned){"Unpin"}else{"Pin"}}<kbd>"P"</kbd></button>
            <button role="menuitem" tabindex="-1" data-key="r" class="rename" on:click=move |_|active_dialog(u,"rename-row")>{icon!("pencil")}"Rename"<kbd>"R"</kbd></button>
            <button role="menuitem" tabindex="-1" class="share" disabled=empty on:click=move |_|u.modal.set("share")>{icon!("share")}"Share…"</button>
            <button role="menuitem" tabindex="-1" class="copy-session" on:click=move |_|u.modal.set("copy-session")>{icon!("copy")}"Copy…"</button>
            <hr/>
            <button role="menuitem" tabindex="-1" data-key="u" class="unread" on:click=move |_|send(Cmd::Session(u.thread(),Op::Unread(!u.state.with_untracked(|s|s.unread))))>{icon!("mail")}{move||if u.state.with(|s|s.unread){"Mark as read"}else{"Mark as unread"}}<kbd>"U"</kbd></button>
            <button role="menuitem" tabindex="-1" class="move-task" hidden=move||u.state.with(|s|s.mode!=1) on:click=move |_|if allowed(u){u.modal.set("move-task")}>{icon!("folder-input")}"Move to project…"</button>
            <button role="menuitem" tabindex="-1" class="move-section" on:click=move |_|active_dialog(u,"section")>{icon!("list-tree")}"Move to section…"</button>
            <hr/>
            <button role="menuitem" tabindex="-1" class="fork" disabled=move||completed().is_none()||u.state.with(|s|s.busy||s.checking) title="Fork through the last completed answer" on:click=move |_|if let Some(id)=completed(){send(Cmd::Fork(u.thread(),id))}>{icon!("git-branch")}"Fork"</button>
            <button role="menuitem" tabindex="-1" class="handoff" title="Open the last completed answer as a new draft" disabled=move||u.state.with(|s|!s.messages.iter().any(|m|m.state=="Complete"&&!m.answer.is_empty())) on:click=move |_|if let Some(text)=answer(){send(Cmd::Handoff(u.thread(),text))}>{icon!("external-link")}{move||if u.state.with(|s|s.mode==1){"Open in Chat"}else{"Open in Code"}}</button>
            <button role="menuitem" tabindex="-1" hidden=move||u.state.with(|s|s.origin.is_none()) on:click=move |_|send(Cmd::Back)>{icon!("arrow-left")}"Back to source"</button>
            <hr/>
            <button role="menuitem" tabindex="-1" data-key="a" class="archive" on:click=move |_|archive()>{icon!("archive")}{move||if u.state.with(|s|s.archived){"Restore"}else{"Archive"}}<kbd>"A"</kbd></button>
            <button role="menuitem" tabindex="-1" class="danger" on:click=move |_|active_dialog(u,"delete-row")>{icon!("trash-2")}"Delete…"</button>
        </div>
    </div>
    }
}

pub fn organize(u: Ui) -> impl IntoView {
    let close = move || u.modal.set("");
    let apply = move |op| {
        send(Cmd::Session(u.thread(), op));
        close()
    };
    let copy_text = move |text| {
        copy(u, text);
        close()
    };
    u.state.with_untracked(|s|match u.modal.get_untracked(){
        "share"=>view!{
            <h2>"Share conversation"</h2>
            <p>"Save a Markdown file or copy the conversation. Review the messages and responses for private information before sharing. Drafts and attached files are excluded."</p>
            <footer>
                <button on:click=move |_|close()>"Cancel"</button>
                <button on:click=move |_|copy_text(u.state.with_untracked(transcript))>"Copy text"</button>
                <button class="primary" on:click=move |_|apply(Op::Export(u.state.with_untracked(transcript)))>"Save Markdown…"</button>
            </footer>
        }.into_any(),
        "copy-session"=>view!{
            <h2>"Copy"</h2>
            <div class="list-options">
            <button on:click=move |_|copy_text(u.state.with_untracked(caption))>{icon!("text-select")}"Title"</button>
            <button disabled=s.messages.is_empty() on:click=move |_|copy_text(u.state.with_untracked(transcript))>{icon!("message-circle")}"Conversation"</button>
            {s.messages.last().map(|m|{
                let question=prompt(m);let response=m.answer.clone();
                view!{
                    <button on:click=move |_|copy_text(question.clone())>{icon!("message-square")}"Last message"</button>
                    <button disabled=response.is_empty() on:click=move |_|copy_text(response.clone())>{icon!("copy")}"Last response"</button>
                }
            })}
            </div>
        }.into_any(),
        "move-task"=>view!{
            <h2>"Move to project"</h2>
            <p>"Move this conversation and its draft to another workspace folder. Files stay in place. Future requests will use the selected project."</p>
            <div class="list-options">
            {s.roots.iter().filter(|p|**p!=s.root).map(|p|{
                let dest=p.clone();view!{<button title=p.clone() on:click=move |_|apply(Op::Move(dest.clone()))>{icon!("folder")}{p.clone()}</button>}
            }).collect_view()}
            <button on:click=move |_|workspace(u,Root::AddFolders)>{icon!("plus")}"Add folders to workspace…"</button>
            </div>
        }.into_any(),
        _=>{
            let sections=s.list.iter().map(|r|r.section.clone()).filter(|name|!name.is_empty()).collect::<std::collections::BTreeSet<_>>();
            let save=move||apply(Op::Section(field("section")));
            view!{
                <h2>"Move to section"</h2>
                <input class="box" id="section" aria-label="Section name" placeholder="Section name" maxlength="60" value=s.section.clone() on:keydown=move|e|if e.key()=="Enter"&&!e.is_composing(){save()}/>
                <div class="list-options">
                {sections.into_iter().map(|name|{let label=name.clone();view!{<button on:click=move |_|apply(Op::Section(name.clone()))>{icon!("list-tree")}{label}</button>}}).collect_view()}
                </div>
                <footer>
                <button hidden=s.section.is_empty() on:click=move |_|apply(Op::Section(String::new()))>"Remove from section"</button>
                <button on:click=move |_|close()>"Cancel"</button><button class="primary" on:click=move |_|save()>"Move"</button>
                </footer>
            }.into_any()
        }
    })
}

fn grouped(u: Ui, s: &Snapshot, rows: Vec<&Session>) -> impl IntoView + use<> {
    // Calendar boundaries use the local time zone, including daylight saving changes.
    use web_sys::js_sys::Date;
    let now = Date::new_0();
    let midnight = |days| {
        Date::new_with_year_month_day(
            now.get_full_year(),
            now.get_month() as i32,
            now.get_date() as i32 - days,
        )
        .get_time() as i64
            / 1000
    };
    let (today, yesterday) = if s.mode == 0 {
        (midnight(0), midnight(1))
    } else {
        (0, 0)
    };
    let mut groups = std::collections::BTreeMap::<(u8, &str), Vec<_>>::new();
    for row in rows {
        let key = if s.mode == 1 {
            (0, row.section.as_str())
        } else if row.pinned {
            (0, "Pinned")
        } else if !row.section.is_empty() {
            (1, row.section.as_str())
        } else {
            match row.last_sent {
                Some(t) if t >= today => (2, "Today"),
                Some(t) if t >= yesterday => (3, "Yesterday"),
                None if row.last_turn.is_none() => (5, "Drafts"),
                _ => (4, "Earlier"),
            }
        };
        groups.entry(key).or_default().push(row);
    }
    groups.into_iter().map(|((_,name),rows)|view!{
        {(!name.is_empty()).then(||view!{<div class="section-name">{name.to_owned()}</div>})}
        {rows.into_iter().map(|row|item(u,s,row)).collect_view()}
    }).collect_view()
}
