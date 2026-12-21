use super::*;
use mata_shared::TermInput as Shell;
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name=mataEditorBind)]
    fn bind(cb: &Closure<dyn FnMut(String, bool, bool)>);
    #[wasm_bindgen(js_name=mataEditorShow)]
    fn show(path: &str, text: &str, dark: bool, line: usize, host: &str);
    #[wasm_bindgen(js_name=mataEditorText)]
    fn text(part: &str, path: &str) -> String;
    #[wasm_bindgen(js_name=mataEditorAck)]
    fn ack(path: &str, disk: &str, reload: bool);
    #[wasm_bindgen(js_name=mataEditorTool)]
    pub fn tool(action: &str);
    #[wasm_bindgen(js_name=mataEditorDirty)]
    fn dirty_status(dirty: bool);
    #[wasm_bindgen(js_name=mataEditorMove)]
    fn relocate(from: &str, to: &str);
    #[wasm_bindgen(js_name=mataTermBind)]
    fn bind_term(
        input: &Closure<dyn FnMut(u32, String)>,
        resize: &Closure<dyn FnMut(u32, u16, u16)>,
        focus: &Closure<dyn FnMut(u32)>,
    );
    #[wasm_bindgen(js_name=mataTermOpen)]
    fn terminal(id: u32);
    #[wasm_bindgen(js_name=mataTermLayout)]
    fn layout(id: u32, other: u32, focus: bool);
    #[wasm_bindgen(js_name=mataTermClear)]
    fn clear(id: u32);
    #[wasm_bindgen(js_name=mataTermWrite)]
    pub fn write(id: u32, bytes: &[u8]);
    #[wasm_bindgen(js_name=mataTermClose)]
    fn dispose(id: u32);
}
#[derive(Copy, Clone)]
pub(super) struct Workspace {
    pub plan: RwSignal<(i64, String)>,
    pub query: RwSignal<String>,
    pub index: RwSignal<usize>,
    pub editing: RwSignal<bool>,
    pub tabs: RwSignal<Vec<String>>,
    pub dirty: RwSignal<Vec<String>>,
    pub full: RwSignal<bool>,
    pub active: RwSignal<u32>,
    pub other: RwSignal<u32>,
    pub shell_menu: RwSignal<bool>,
    pub split: RwSignal<bool>,
    pub zoom: RwSignal<bool>,
    pub selected: RwSignal<String>,
    pub folder: RwSignal<String>,
    pub expanded: RwSignal<Vec<String>>,
    pub menu: RwSignal<Option<(i32, i32)>>,
    pub naming: RwSignal<Option<(&'static str, String)>>,
    pub clipboard: RwSignal<Option<(Vec<String>, bool)>>,
    pub selection: RwSignal<Vec<String>>,
    pub dragging: RwSignal<Vec<String>>,
    pub drop_dir: RwSignal<Option<String>>,
    pub fs_error: RwSignal<String>,
    pub only_agent: RwSignal<bool>,
    pub console: RwSignal<bool>,
    pub discard: RwSignal<bool>,
    pub conflict: RwSignal<(String, String)>,
}
impl Workspace {
    pub fn new() -> Self {
        Self {
            plan: RwSignal::new((0, String::new())),
            query: RwSignal::new(String::new()),
            index: RwSignal::new(0),
            editing: RwSignal::new(false),
            tabs: RwSignal::new(vec![]),
            dirty: RwSignal::new(vec![]),
            full: RwSignal::new(false),
            active: RwSignal::new(0),
            other: RwSignal::new(0),
            shell_menu: RwSignal::new(false),
            split: RwSignal::new(false),
            zoom: RwSignal::new(false),
            selected: RwSignal::new(String::new()),
            folder: RwSignal::new(String::new()),
            expanded: RwSignal::new(vec![]),
            menu: RwSignal::new(None),
            naming: RwSignal::new(None),
            clipboard: RwSignal::new(None),
            selection: RwSignal::new(vec![]),
            dragging: RwSignal::new(vec![]),
            drop_dir: RwSignal::new(None),
            fs_error: RwSignal::new(String::new()),
            only_agent: RwSignal::new(false),
            console: RwSignal::new(false),
            discard: RwSignal::new(false),
            conflict: RwSignal::new(Default::default()),
        }
    }
    pub fn bind(self, u: Ui) {
        let cb = Closure::wrap(Box::new(move |name: String, dirty: bool, conflict: bool| {
            self.dirty.update(|paths| {
                paths.retain(|p| p != &name);
                if dirty {
                    paths.push(name.clone())
                }
            });
            if conflict {
                u.notice.set(format!(
                    "{name} changed on disk. Your edits are still open."
                ))
            }
        }) as Box<dyn FnMut(String, bool, bool)>);
        let dirty = Memo::new(move |_| !self.dirty.with(Vec::is_empty));
        Effect::new(move || dirty_status(dirty.get()));
        bind(&cb);
        cb.forget();
        let input = Closure::wrap(
            Box::new(move |id, s| send(Cmd::Terminal(Shell::Text(id, s))))
                as Box<dyn FnMut(u32, String)>,
        );
        let resize =
            Closure::wrap(
                Box::new(move |id, r, c| send(Cmd::Terminal(Shell::Resize(id, r, c))))
                    as Box<dyn FnMut(u32, u16, u16)>,
            );
        let focus = Closure::wrap(Box::new(move |id| {
            if self.active.get_untracked() != id {
                self.other.set(self.active.get_untracked());
                self.active.set(id);
                layout(id, self.other.get_untracked(), false);
            }
        }) as Box<dyn FnMut(u32)>);
        bind_term(&input, &resize, &focus);
        input.forget();
        resize.forget();
        focus.forget();
    }
    pub fn update(self, u: Ui, s: &mut Snapshot) {
        let (reset, changed, started) = u.state.with_untracked(|old| {
            (
                old.epoch != s.epoch,
                old.file != s.file || old.side != s.side || old.mode != s.mode,
                old.terminals != s.terminals || old.epoch != s.epoch || old.mode != s.mode,
            )
        });
        if reset || s.mode != 1 {
            self.shell_menu.set(false);
        }
        if reset {
            self.selected.set(String::new());
            self.folder.set(String::new());
            self.expanded.set(vec![]);
            self.menu.set(None);
            self.naming.set(None);
            self.clipboard.set(None);
            self.selection.set(vec![]);
            self.dragging.set(vec![]);
            self.drop_dir.set(None);
            self.fs_error.set(String::new());
            self.only_agent.set(false);
            self.other.set(0);
            tool("reset");
            self.tabs.set(vec![]);
            self.dirty.set(vec![]);
            self.editing.set(false);
            self.full.set(false);
            self.console.set(false)
        }
        if let Some(result) = s.fs_result.take() {
            match result {
                Ok(paths) => {
                    self.fs_error.set(std::mem::take(&mut s.fs_warning));
                    self.selection.set(vec![]);
                    self.naming.set(None);
                    for (from, to) in paths {
                        if !from.is_empty() {
                            relocate(&from, &to);
                            for signal in [self.tabs, self.dirty, self.expanded] {
                                signal.update(|paths| {
                                    paths.retain_mut(|p| {
                                        if p == &from || p.starts_with(&format!("{from}/")) {
                                            if to.is_empty() {
                                                return false;
                                            }
                                            *p = format!("{to}{}", &p[from.len()..]);
                                        }
                                        true
                                    })
                                })
                            }
                        }
                        self.selected.set(to.clone());
                        let mut parent = to.as_str();
                        while let Some((dir, _)) = parent.rsplit_once('/') {
                            self.expanded.update(|v| {
                                if !v.iter().any(|s| s == dir) {
                                    v.push(dir.into())
                                }
                            });
                            parent = dir;
                        }
                        if from.is_empty()
                            && s.files.contains(&to)
                            && s.file.as_ref().is_some_and(|f| f.0 == to)
                        {
                            self.editing.set(true)
                        }
                    }
                }
                Err(e) => self.fs_error.set(e),
            }
        }
        for (path, disk) in s.saved.drain(..) {
            ack(&path, &disk, false);
        }
        if let Some(pair) = s.conflict.take() {
            self.conflict.set(pair);
            u.modal.set("disk");
        }
        if changed || s.line.is_some() {
            self.discard.set(false);
            if s.mode == 1 && s.file.is_some() {
                self.only_agent.set(false);
                if s.side.is_some() {
                    self.editing.set(true);
                }
            }
            for (name, _) in [&s.file, &s.side].into_iter().flatten() {
                self.tabs.update(|paths| {
                    if !paths.contains(name) {
                        paths.push(name.clone())
                    }
                });
            }
            if s.file.is_none() {
                self.full.set(false);
                self.editing.set(false)
            }
            if s.mode == 1 {
                let line = s.line.unwrap_or(0);
                request_animation_frame(move || self.render(u, line));
            }
        }
        if started {
            let previous = u.state.with_untracked(|old| old.terminals.clone());
            for t in &previous {
                if !s.terminals.iter().any(|v| v.id == t.id) {
                    dispose(t.id)
                }
            }
            let mut new = false;
            for t in &s.terminals {
                if !previous.iter().any(|v| v.id == t.id) {
                    terminal(t.id);
                    self.other.set(if self.split.get_untracked() {
                        self.active.get_untracked()
                    } else {
                        0
                    });
                    self.active.set(t.id);
                    self.console.set(true);
                    u.drawer.set(false);
                    new = true;
                    request_animation_frame(|| {
                        if let Ok(Some(tab)) = document().query_selector(".term-tabs .chosen") {
                            tab.scroll_into_view_with_bool(false)
                        }
                    });
                }
            }
            let ids = s
                .terminals
                .iter()
                .filter(|t| t.root == s.root)
                .map(|t| t.id)
                .collect::<Vec<_>>();
            if !ids.contains(&self.active.get_untracked()) {
                self.active.set(ids.last().copied().unwrap_or(0));
                self.other.set(0)
            }
            if !ids.contains(&self.other.get_untracked()) {
                self.other.set(0)
            }
            if ids.is_empty() {
                self.console.set(false);
                self.zoom.set(false)
            }
            layout(self.active.get_untracked(), self.other.get_untracked(), new);
        }
        for (id, data) in s.chunks.drain(..) {
            write(id, &data)
        }
    }
    pub fn render(self, u: Ui, line: usize) {
        let dark = u.dark.get_untracked();
        let (file, side) = u.state.with_untracked(|s| (s.file.clone(), s.side.clone()));
        if let Some((name, data)) = file
            && self.editing.get_untracked()
        {
            show(&name, &data, dark, line, "cm");
        } else {
            show("", "", dark, 0, "cm");
        }
        let (name, data) = side.unwrap_or_default();
        show(&name, &data, dark, 0, "cm-side");
    }
    pub fn save(self, u: Ui, all: bool, side: bool) {
        let active = u.state.with_untracked(|s| {
            if side { &s.side } else { &s.file }
                .as_ref()
                .map(|f| f.0.clone())
        });
        let edits: Vec<_> = self
            .dirty
            .get_untracked()
            .into_iter()
            .filter(|p| all || active.as_ref() == Some(p))
            .map(|p| (p.clone(), text("base", &p), text("draft", &p)))
            .collect();
        if !edits.is_empty() && u.mode() == 1 {
            send(Cmd::Save(u.thread(), edits))
        }
    }
    pub fn close(self, u: Ui, force: bool) {
        let Some((name, _)) = u.state.with_untracked(|s| s.file.clone()) else {
            return;
        };
        if !force && self.dirty.with_untracked(|paths| paths.contains(&name)) {
            self.discard.set(true);
            return;
        }
        self.dirty.update(|paths| paths.retain(|p| p != &name));
        self.tabs.update(|paths| paths.retain(|p| p != &name));
        if self.editing.get_untracked() {
            tool("close")
        }
        let side = u
            .state
            .with_untracked(|s| s.side.as_ref().map(|f| f.0.clone()));
        if let Some(next) = self.tabs.with_untracked(|paths| {
            paths
                .iter()
                .rev()
                .find(|p| Some(*p) != side.as_ref())
                .cloned()
        }) {
            send(Cmd::Read(next))
        } else {
            send(Cmd::CloseFile)
        }
    }
    pub fn toggle_terminal(self, u: Ui) {
        self.shell_menu.set(false);
        if u.state
            .with_untracked(|s| s.terminals.iter().any(|t| t.root == s.root))
        {
            self.console.update(|v| *v = !*v);
            u.drawer.set(false);
            layout(
                self.active.get_untracked(),
                self.other.get_untracked(),
                self.console.get_untracked(),
            )
        } else {
            self.start(u, None, false)
        }
    }
    pub fn start(self, u: Ui, folder: Option<String>, split: bool) {
        self.launch(u, folder, None, split);
    }
    fn launch(self, u: Ui, folder: Option<String>, profile: Option<String>, split: bool) {
        self.shell_menu.set(false);
        let (dir, profile) = u.state.with_untracked(|s| {
            let current = s
                .terminals
                .iter()
                .find(|t| t.root == s.root && t.id == self.active.get_untracked());
            let dir = folder
                .or_else(|| current.map(|t| t.dir.clone()))
                .unwrap_or_default();
            let shell = profile
                .or_else(|| current.map(|t| t.profile.clone()))
                .or_else(|| storage()?.get_item("shell").ok().flatten())
                .filter(|p| s.shells.contains(p))
                .or_else(|| s.shells.first().cloned());
            (dir, shell)
        });
        let Some(profile) = profile else {
            u.notice.set("No supported shell is installed.".into());
            return;
        };
        self.split.set(split);
        send(Cmd::Terminal(Shell::Start(u.thread(), dir, profile)));
    }
}
pub(super) fn editor(u: Ui) -> impl IntoView {
    let w = u.space;
    view! {<section class="editor">
    <div class="tabs editor-tabs">
    {move||w.tabs.with(|tabs|tabs.iter().map(|path|{
    let tab=path.clone();let target=tab.clone();let selected=tab.clone();let name=tab.clone();
    let current=move||u.state.with(|s|s.file.as_ref().is_some_and(|f|f.0==selected));
    let leaf=sessions::label(&tab).to_owned();
    let duplicate=tabs.iter().any(|other|other!=path && sessions::label(other)==leaf);
    let folder=tab.rsplit_once('/').map(|(dir,_)|dir.to_owned()).unwrap_or_else(||u.state.with_untracked(|s|s.project.clone().unwrap_or_default()));
    view!{<button title=format!("Open {tab}") class:selected=current.clone() aria-pressed=move||current().to_string() on:click=move |_|send(Cmd::Read(target.clone()))>
    <span>{move||if w.dirty.with(|paths|paths.contains(&name)){"● "}else{""}}{leaf}</span>{duplicate.then(||view!{<small>{folder}</small>})}
    </button>}}).collect_view())}
    </div>
    <div class="edit-panes">
    <div class="edit-pane">
    <div class="filebar">
    <span title=move||u.state.with(|s|s.file.as_ref().map(|f|f.0.clone()))>{move||u.state.with(|s|s.file.as_ref().map(|f|f.0.clone()))}</span>
    <button class="edit-file" hidden=move||w.editing.get() title="Edit file" on:click=move |_|{
    if let Some((path,data))=u.state.with_untracked(|s|s.file.clone()){
    w.editing.set(true);request_animation_frame(move||show(&path,&data,u.dark.get_untracked(),0,"cm"))
    }
    }>{icon!("pencil")}"Edit"</button>
    <button hidden=move||!w.editing.get() title="Find and replace" on:click=move |_|tool("find")>{icon!("search")}</button>
    <button hidden=move||!w.editing.get() title="Go to line" on:click=move |_|tool("line")>{icon!("list-checks")}</button>
    <button class="save-file" hidden=move||!w.editing.get() title="Save file (Ctrl+S)" disabled=move||u.state.with(|s|s.busy||s.checking||!s.file.as_ref().is_some_and(|f|w.dirty.with(|paths|paths.contains(&f.0)))) on:click=move |_|w.save(u,false,false)>"Save"</button>
    <button class="save-all" hidden=move||w.dirty.with(|paths|paths.len()<2) title="Save all (Ctrl+Shift+S)" on:click=move |_|w.save(u,true,false)>"Save all"</button>
    <button title="Include file in task" on:click=move |_|if let Some((path,data))=u.state.with_untracked(|s|s.file.clone()){
    let selected=if w.editing.get_untracked(){text("selection",&path)}else{String::new()};
    if !selected.is_empty(){u.attach(format!("{path} (selection) ---\n{selected}"))}
    else{let contents=if w.editing.get_untracked(){text("draft",&path)}else{data};u.attach(format!("{path} ---\n{contents}"))}
    }>{icon!("plus")}<span hidden=move||w.editing.get()>"Include"</span></button>
    <button title="Toggle focused editor" on:click=move |_|w.full.update(|v|*v = !*v)>{icon!("monitor")}</button>
    <button title="Close file" on:click=move |_|w.close(u,false)>{icon!("x")}</button></div>
    <div class="discard" hidden=move||!w.discard.get()>"Discard unsaved edits?"
    <button on:click=move |_|w.discard.set(false)>"Keep editing"</button><button on:click=move |_|w.close(u,true)>"Discard"</button></div>
    <div id="cm" hidden=move||!w.editing.get()></div>
    <pre hidden=move||w.editing.get()>{move||u.state.with(|s|s.file.as_ref().map(|(_,text)|text.lines().enumerate().map(|(i,line)|view!{<div id=format!("source-{}",i+1)><span>{i+1}</span>{line.to_owned()}</div>}).collect_view()))}</pre>
    </div>
    <div class="edit-pane secondary" hidden=move||u.state.with(|s|s.side.is_none())>
    <div class="filebar">
    <span title=move||u.state.with(|s|s.side.as_ref().map(|f|f.0.clone()))>{move||u.state.with(|s|s.side.as_ref().map(|f|f.0.clone()))}</span>
    <button class="save-side" disabled=move||u.state.with(|s|!s.side.as_ref().is_some_and(|f|w.dirty.with(|paths|paths.contains(&f.0)))) on:click=move |_|w.save(u,false,true)>"Save"</button>
    <button title="Return to one pane" on:click=move |_|send(Cmd::Side(u.state.with_untracked(|s|s.epoch),None))>{icon!("x")}</button>
    </div><div id="cm-side"></div></div></div>
    </section>}
}

pub(super) fn compare_disk(u: Ui) -> impl IntoView {
    let (name, disk) = u.space.conflict.get_untracked();
    let draft = text("draft", &name);
    let (file, contents) = (name.clone(), disk.clone());
    view! {
    <h2>"File changed on disk"</h2>
    <p>{name.clone()}" changed since you opened it. Reload replaces your buffer and can be undone. Overwrite replaces the disk version shown here."</p>
    <div class="disk-compare"><section><strong>"Your edits"</strong><pre>{draft}</pre></section>
    <section><strong>"On disk"</strong><pre>{disk.clone()}</pre></section></div>
    <footer><button on:click=move |_|u.modal.set("")>"Keep editing"</button>
    <button class="reload-disk" on:click=move |_|{
        ack(&file,&contents,true);
        u.modal.set("");
        send(Cmd::Files(u.state.with_untracked(|s|s.epoch),mata_shared::FileAction::Refresh));
    }>"Reload"</button>
    <button class="overwrite-disk" on:click=move |_|{
        u.modal.set("");
        send(Cmd::Save(u.thread(),vec![(name.clone(),disk.clone(),text("draft",&name))]));
    }>"Overwrite disk"</button></footer>}
}

pub(super) fn console(u: Ui) -> impl IntoView {
    let w = u.space;
    view! {<section class="console" class:zoom=move||w.zoom.get() hidden=move||!w.console.get()||u.state.with(|s|s.mode!=1)||u.drawer.get()>
        <div class="divider horizontal" data-divider="bottom"></div>
        <div class="filebar">
        <div class="term-tabs">
        {move||u.state.with(|s|s.terminals.iter().filter(|t|t.root==s.root).map(|t|{
            let id=t.id;
            let name=format!("{} {id}{}",t.profile,t.exit.as_ref().map_or(String::new(),|e|format!(" · {e}")));
            view!{<button title=t.dir.clone() class:chosen=move||w.active.get()==id on:click=move |_|{
                w.active.set(id);w.other.set(0);layout(id,0,true)
            }>{icon!("square-terminal")}{name}</button>}
        }).collect_view())}
        </div>
        {launcher(u)}
        <button title="Split terminal" on:click=move |_|w.start(u,None,true)>{icon!("columns-2")}</button>
        <button title="Clear scrollback" on:click=move |_|clear(w.active.get_untracked())>{icon!("text-select")}</button>
        <button title="Maximize terminal" on:click=move |_|w.zoom.update(|v|*v = !*v)>{icon!("monitor")}</button>
        <button title="Hide terminal" on:click=move |_|w.console.set(false)>{icon!("chevron-down")}</button>
        <button title="End terminal" on:click=move |_|u.modal.set("kill")>{icon!("trash-2")}</button></div>
        <div id="pty" class:split=move||w.other.get()!=0><div hidden=move||w.other.get()==0 class="divider" data-divider="split"></div></div>
    </section>}
}
pub(super) fn kill(u: Ui) -> impl IntoView {
    let id = u.space.active.get_untracked();
    view! {<h2>{format!("End terminal {id}?")}</h2><p>"This closes the shell and interrupts its running commands. Hide the panel to keep them running."</p>
    <footer><button on:click=move |_|u.modal.set("")>"Cancel"</button><button class="primary confirm-kill" on:click=move |_|{send(Cmd::Terminal(Shell::Close(id)));u.modal.set("")}>"End terminal"</button></footer>}
}
fn focus_shell(selector: &str) {
    if let Ok(Some(el)) = document().query_selector(selector)
        && let Some(button) = el.dyn_ref::<web_sys::HtmlElement>()
    {
        let _ = button.focus();
    }
}

fn launcher(u: Ui) -> impl IntoView {
    let w = u.space;
    let menu = w.shell_menu;
    let profiles = Memo::new(move |_| u.state.with(|s| s.shells.clone()));
    let current = Memo::new(move |_| {
        u.state.with(|s| {
            s.terminals
                .iter()
                .find(|t| t.root == s.root && t.id == w.active.get())
                .map(|t| t.profile.clone())
                .unwrap_or_default()
        })
    });
    let open = move |last: bool| {
        menu.set(true);
        request_animation_frame(move || {
            if menu.get_untracked() {
                focus_shell(if last {
                    "#shell-menu button:last-child"
                } else {
                    "#shell-menu button:first-child"
                })
            }
        });
    };
    let _outside = window_event_listener(ev::pointerdown, move |e| {
        if menu.get_untracked()
            && !e
                .target()
                .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                .is_some_and(|el| el.closest(".shell-picker").ok().flatten().is_some())
        {
            menu.set(false)
        }
    });
    let keys = move |e: web_sys::KeyboardEvent| {
        let key = e.key();
        if !menu.get_untracked() {
            if matches!(key.as_str(), "ArrowDown" | "ArrowUp") {
                e.prevent_default();
                open(key == "ArrowUp");
            }
            return;
        }
        let Some(item) = document().active_element() else {
            return;
        };
        let next = match key.as_str() {
            "Escape" | "Tab" => {
                menu.set(false);
                focus_shell("#shell-toggle");
                e.stop_propagation();
                if key == "Escape" {
                    e.prevent_default()
                }
                return;
            }
            "ArrowUp" => item.previous_element_sibling(),
            "ArrowDown" => item.next_element_sibling(),
            "Home" | "End" => None,
            _ => return,
        };
        e.prevent_default();
        if let Some(button) = next.and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok()) {
            let _ = button.focus();
        } else {
            focus_shell(if matches!(key.as_str(), "ArrowUp" | "End") {
                "#shell-menu button:last-child"
            } else {
                "#shell-menu button:first-child"
            })
        }
    };
    view! {
        <div class="terminal-launcher">
            <button title="New terminal" aria-label="New terminal" on:click=move |_|w.start(u,None,false)>{icon!("plus")}</button>
            <div class="shell-picker" on:keydown=keys>
                <button id="shell-toggle" title="Choose terminal profile" aria-label="Choose terminal profile" aria-haspopup="menu"
                    aria-controls="shell-menu" aria-expanded=move||menu.get().to_string()
                    on:click=move |_|if menu.get_untracked(){menu.set(false)}else{open(false)}>{icon!("chevron-down")}</button>
                <div id="shell-menu" role="menu" aria-label="New terminal" hidden=move||!menu.get()>
                    {move||profiles.get().into_iter().map(|name|{
                        let chosen=name.clone();
                        let profile=name.clone();
                        view!{<button role="menuitem" tabindex="-1" on:click=move |_|{
                            if let Some(store)=storage(){let _=store.set_item("shell",&profile);}
                            w.launch(u,None,Some(profile.clone()),false)
                        }>{icon!("square-terminal")}{name}<span class="grow"></span>
                        <span hidden=move||current.get()!=chosen>{icon!("check")}</span></button>}
                    }).collect_view()}
                </div>
            </div>
        </div>
    }
}
