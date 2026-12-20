use super::*;
use mata_shared::TermInput as Shell;
#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name=mataEditorBind)]
    fn bind(cb: &Closure<dyn FnMut(String, bool, bool)>);
    #[wasm_bindgen(js_name=mataEditorShow)]
    fn show(path: &str, text: &str, dark: bool, line: usize, saved: bool);
    #[wasm_bindgen(js_name=mataEditorText)]
    fn text(part: &str) -> String;
    #[wasm_bindgen(js_name=mataEditorTool)]
    pub fn tool(action: &str);
    #[wasm_bindgen(js_name=mataTermOpen)]
    fn terminal(input: &Closure<dyn FnMut(String)>, resize: &Closure<dyn FnMut(u16, u16)>);
    #[wasm_bindgen(js_name=mataTermWrite)]
    fn write(bytes: &[u8]);
    #[wasm_bindgen(js_name=mataTermClose)]
    fn dispose();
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
    pub console: RwSignal<bool>,
    pub discard: RwSignal<bool>,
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
            console: RwSignal::new(false),
            discard: RwSignal::new(false),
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
        bind(&cb);
        cb.forget();
    }
    pub fn update(self, u: Ui, s: &mut Snapshot) {
        let (reset, changed, started) = u.state.with_untracked(|old| {
            (
                old.epoch != s.epoch,
                old.file != s.file || old.mode != s.mode,
                old.terminal != s.terminal,
            )
        });
        if reset {
            tool("reset");
            self.tabs.set(vec![]);
            self.dirty.set(vec![]);
            self.editing.set(false);
            self.full.set(false);
            self.console.set(false)
        }
        if changed || s.saved.is_some() || s.line.is_some() {
            self.discard.set(false);
            if let Some((name, data)) = &s.file {
                self.tabs.update(|paths| {
                    if !paths.contains(name) {
                        paths.push(name.clone())
                    }
                });
                if self.editing.get_untracked() && s.mode == 1 {
                    let (name, data, line, saved) = (
                        name.clone(),
                        data.clone(),
                        s.line.unwrap_or(0),
                        s.saved.is_some(),
                    );
                    request_animation_frame(move || {
                        show(&name, &data, u.dark.get_untracked(), line, saved)
                    });
                }
            } else {
                self.full.set(false);
                self.editing.set(false)
            }
        }
        if started && let Some(id) = s.terminal {
            self.console.set(true);
            u.drawer.set(false);
            {
                let input =
                    Closure::wrap(Box::new(move |s| send(Cmd::Terminal(Shell::Text(id, s))))
                        as Box<dyn FnMut(String)>);
                let resize =
                    Closure::wrap(
                        Box::new(move |r, c| send(Cmd::Terminal(Shell::Resize(id, r, c))))
                            as Box<dyn FnMut(u16, u16)>,
                    );
                terminal(&input, &resize);
                input.forget();
                resize.forget();
            }
        }
        if !s.bytes.is_empty() {
            write(&s.bytes);
            s.bytes.clear()
        }
    }
    pub fn save(self, u: Ui) {
        if self.editing.get_untracked()
            && u.mode() == 1
            && let Some((path, _)) = u.state.with_untracked(|s| s.file.clone())
        {
            send(Cmd::Save(u.thread(), path, text("base"), text("draft")))
        }
    }
    fn close(self, u: Ui, force: bool) {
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
        if let Some(next) = self.tabs.with_untracked(|paths| paths.last().cloned()) {
            send(Cmd::Read(next))
        } else {
            send(Cmd::CloseFile)
        }
    }
    pub fn toggle_terminal(self, u: Ui) {
        if u.state.with_untracked(|s| s.terminal.is_some()) {
            self.console.update(|v| *v = !*v);
            u.drawer.set(false)
        } else {
            u.modal.set("terminal")
        }
    }
}
pub(super) fn editor(u: Ui) -> impl IntoView {
    let w = u.space;
    view! {<section class="editor">
    <div class="tabs editor-tabs">
    {move||w.tabs.get().into_iter().map(|name|{
    let tab=name.clone();let target=name.clone();let selected=name.clone();
    view!{<button title=format!("Open {tab}") class:selected=move||u.state.with(|s|s.file.as_ref().is_some_and(|f|f.0==selected)) on:click=move |_|send(Cmd::Read(target.clone()))>
    {move||if w.dirty.with(|paths|paths.contains(&name)){"● "}else{""}}{tab.rsplit('/').next().unwrap_or_default().to_owned()}
    </button>}}).collect_view()}
    </div>
    <div class="filebar">
    <span title=move||u.state.with(|s|s.file.as_ref().map(|f|f.0.clone()))>{move||u.state.with(|s|s.file.as_ref().map(|f|f.0.clone()))}</span>
    <button class="edit-file" hidden=move||w.editing.get() title="Edit file" on:click=move |_|{
    if let Some((path,data))=u.state.with_untracked(|s|s.file.clone()){
    w.editing.set(true);request_animation_frame(move||show(&path,&data,u.dark.get_untracked(),0,false))
    }
    }>{icon!("pencil")}"Edit"</button>
    <button hidden=move||!w.editing.get() title="Find and replace" on:click=move |_|tool("find")>{icon!("search")}</button>
    <button hidden=move||!w.editing.get() title="Go to line" on:click=move |_|tool("line")>{icon!("list-checks")}</button>
    <button class="save-file" hidden=move||!w.editing.get() title="Save file (Ctrl+S)" disabled=move||u.state.with(|s|s.busy||s.checking||!s.file.as_ref().is_some_and(|f|w.dirty.with(|paths|paths.contains(&f.0)))) on:click=move |_|w.save(u)>"Save"</button>
    <button title="Include file in task" on:click=move |_|if let Some((path,data))=u.state.with_untracked(|s|s.file.clone()){
    let selected=if w.editing.get_untracked(){text("selection")}else{String::new()};
    if !selected.is_empty(){u.attach(format!("{path} (selection) ---\n{selected}"))}
    else{let contents=if w.editing.get_untracked(){text("draft")}else{data};u.attach(format!("{path} ---\n{contents}"))}
    }>{icon!("plus")}<span hidden=move||w.editing.get()>"Include"</span></button>
    <button title="Toggle focused editor" on:click=move |_|w.full.update(|v|*v = !*v)>{icon!("monitor")}</button>
    <button title="Close file" on:click=move |_|w.close(u,false)>{icon!("x")}</button></div>
    <div class="discard" hidden=move||!w.discard.get()>"Discard unsaved edits?"
    <button on:click=move |_|w.discard.set(false)>"Keep editing"</button><button on:click=move |_|w.close(u,true)>"Discard"</button></div>
    <div id="cm" hidden=move||!w.editing.get()></div>
    <pre hidden=move||w.editing.get()>{move||u.state.with(|s|s.file.as_ref().map(|(_,text)|text.lines().enumerate().map(|(i,line)|view!{<div id=format!("source-{}",i+1)><span>{i+1}</span>{line.to_owned()}</div>}).collect_view()))}</pre>
    </section>}
}
pub(super) fn console(u: Ui) -> impl IntoView {
    let w = u.space;
    view! {<section class="console" hidden=move||!w.console.get()||u.state.with(|s|s.mode!=1)||u.drawer.get()>
    <div class="filebar">{icon!("square-terminal")}<strong>"PowerShell"</strong><span>{move||u.state.with(|s|s.exit.clone().unwrap_or_else(||"Your account permissions".into()))}</span>
    <button title="Hide terminal" on:click=move |_|w.console.set(false)>{icon!("chevron-down")}</button>
    <button title="End terminal" on:click=move |_|{if let Some(id)=u.state.with_untracked(|s|s.terminal){send(Cmd::Terminal(Shell::Close(id)))}dispose();w.console.set(false)}>{icon!("x")}</button></div>
    <div id="pty"></div>
    </section>}
}
pub(super) fn approval(u: Ui) -> impl IntoView {
    view! {<h2>"Start PowerShell?"</h2><p>{format!("Open a terminal in {} with your Windows account permissions. Commands you type can change files and access the network.",u.state.with_untracked(|s|s.project.clone().unwrap_or_default()))}</p>
    <p>"Agent commands run separately. Mata never sends a model response into this terminal."</p>
    <footer><button on:click=move |_|u.modal.set("")>"Cancel"</button><button class="primary start-pty" on:click=move |_|{u.modal.set("");send(Cmd::Terminal(Shell::Start(u.thread())))}>"Start terminal"</button></footer>}
}
