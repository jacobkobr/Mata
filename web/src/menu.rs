use super::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_name=mataEdit)]
    async fn edit_text(action: &str) -> Result<JsValue, JsValue>;
}

pub fn search_sessions(u: Ui) {
    explorer::view_panel(u, "Sessions");
    u.show_search.set(true);
    request_animation_frame(|| {
        if let Some(s) = document()
            .get_element_by_id("search")
            .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
        {
            let _ = s.focus();
            s.select();
        }
    })
}

pub fn close_search(u: Ui) {
    u.show_search.set(false);
    if !u.search.get_untracked().is_empty() {
        u.search.set(String::new());
        send(Cmd::Search(String::new()));
    }
    if let Ok(Some(el)) = document().query_selector(".find-conversations")
        && let Some(button) = el.dyn_ref::<web_sys::HtmlElement>()
    {
        let _ = button.focus();
    }
}

pub fn save(u: Ui, all: bool) {
    let side = document()
        .active_element()
        .is_some_and(|el| el.closest("#cm-side").ok().flatten().is_some());
    u.space.save(u, all, side)
}

fn item(label: &'static str, key: &'static str, run: impl Fn() + 'static) -> impl IntoView {
    view! {
        <button role="menuitem" tabindex="-1" on:click=move |_|run()>
            {label}<kbd>{key}</kbd>
        </button>
    }
}

fn edit(u: Ui, name: &'static str, key: &'static str, command: &'static str) -> impl IntoView {
    view! {
        <button role="menuitem" tabindex="-1" data-edit=command on:click=move |_|{
            wasm_bindgen_futures::spawn_local(async move {
                if edit_text(command).await.is_err(){
                    u.notice.set(format!("{name} unavailable. Try {key} in the focused text field."))
                }
            })
        }>{name}<kbd>{key}</kbd></button>
    }
}

fn group(name: &'static str, contents: impl IntoView) -> impl IntoView {
    view! {
        <div class="menu-group">
            <button class="menu-trigger" role="menuitem" aria-haspopup="menu" aria-expanded="false">{name}</button>
            <div class="menu-panel" role="menu" aria-label=name>{contents}</div>
        </div>
    }
}

#[derive(Default)]
pub struct History {
    entries: Vec<(i32, Thread)>,
    index: usize,
    pending: Option<usize>,
}
impl History {
    pub fn visit(&mut self, view: &Snapshot, reset: bool) {
        if reset {
            *self = Self::default()
        }
        let entry = (view.mode, view.thread);
        if let Some(index) = self.pending.take()
            && self.entries.get(index) == Some(&entry)
        {
            self.index = index;
        } else if self.entries.get(self.index) != Some(&entry) {
            self.entries.truncate(self.index + 1);
            if self.entries.len() >= 100 {
                self.entries.remove(0);
            }
            self.entries.push(entry);
            self.index = self.entries.len() - 1;
        }
    }
    fn step(&mut self, delta: isize) {
        if let Some(i) = self.index.checked_add_signed(delta)
            && let Some(&(mode, id)) = self.entries.get(i)
        {
            self.pending = Some(i);
            send(Cmd::Open(mode, id))
        }
    }
}
fn navigation(u: Ui) -> impl IntoView {
    view! {
        <div class="window-navigation">
            <button title="Toggle sidebar" aria-label="Toggle sidebar" aria-pressed=move||(!u.collapsed.get()).to_string() on:click=move |_|u.collapsed.update(|v|*v = !*v)>{icon!("panel-left")}</button>
            <button title="Back" aria-label="Back" disabled=move||u.history.with(|h|h.index==0) on:click=move |_|u.history.update(|h|h.step(-1))>{icon!("chevron-left")}</button>
            <button title="Forward" aria-label="Forward" disabled=move||u.history.with(|h|h.index+1>=h.entries.len()) on:click=move |_|u.history.update(|h|h.step(1))>{icon!("chevron-right")}</button>
        </div>
    }
}

pub fn bar(u: Ui) -> impl IntoView {
    let code = move || u.state.with(|s| s.mode == 1);
    let project = move || code() && u.state.with(|s| s.project.is_some());
    let editing = move || code() && u.space.editing.get();
    // Keyboard navigation moves focus into the menu. Keep Save tied to
    // the pane the user was editing before opening it.
    let side = RwSignal::new(false);
    let _track_pane = window_event_listener(ev::focusin, move |e| {
        if let Some(el) = e
            .target()
            .and_then(|v| v.dyn_into::<web_sys::Element>().ok())
            && el.closest(".menu-group").ok().flatten().is_none()
        {
            side.set(el.closest("#cm-side").ok().flatten().is_some());
        }
    });
    let cannot_save = move || {
        u.state.with(|s| {
            let active = if side.get() { &s.side } else { &s.file };
            s.busy
                || s.checking
                || !active
                    .as_ref()
                    .is_some_and(|f| u.space.dirty.with(|paths| paths.contains(&f.0)))
        })
    };
    let running = move || {
        u.state
            .with(|s| s.running.is_some() || s.preview.is_some() || s.checking)
    };
    let mode = move |m, name, icon| {
        view! {
            <button role="menuitemradio" tabindex="-1" data-mode=name
                aria-checked=move|| (code() == (m==1)).to_string()
                on:click=move |_|if u.mode()!=m {u.switch(m)}>
                {icon}{name}<span class="grow"></span>
                <span hidden=move||code()!=(m==1)>{icon!("check")}</span>
                <kbd hidden=move||code()==(m==1)>"Ctrl+Tab"</kbd>
            </button>
        }
    };
    view! {
        <div class="titlebar">
        {navigation(u)}
        <div class="app-menus" role="menubar" aria-label="Application">
            <div class="menu-group mode-group">
                <button class="menu-trigger" id="mode-toggle" title="Switch mode (Ctrl+Tab)" role="menuitem" aria-haspopup="menu" aria-expanded="false">
                    {move||if code(){"Code"}else{"Chat"}}
                    <i class="on" hidden=move||!running() title="Code activity"></i>
                    {icon!("chevron-down")}
                </button>
                <div class="menu-panel" role="menu" aria-label="Switch mode">
                    {mode(0,"Chat",icon!("message-circle").into_any())}
                    {mode(1,"Code",icon!("square-terminal").into_any())}
                </div>
            </div>
            {group("File",view!{
                <button role="menuitem" tabindex="-1" on:click=move |_|send(Cmd::New(u.mode()))>
                    {move||if code(){"New task"}else{"New chat"}}<kbd>"Ctrl+N"</kbd>
                </button>
                <div hidden=move||!code()>
                    <hr/>
                    {item("Open folder…","Ctrl+Shift+O",move||explorer::browse(u))}
                    {item("Add folders to workspace…","",move||sessions::workspace(u,mata_shared::WorkspaceAction::AddFolders))}
                    <div hidden=move||!project()>
                        {item("Open file…","Ctrl+P",move||navigator::open(u,false))}
                        {item("Task folders…","",move||u.modal.set("task-folders"))}
                        {item("Projects…","",move||u.modal.set("projects"))}
                        <hr/>
                        <button role="menuitem" tabindex="-1" disabled=move||!editing()||cannot_save()
                            on:click=move |_|save(u,false)>"Save"<kbd>"Ctrl+S"</kbd></button>
                        <button role="menuitem" tabindex="-1" disabled=move||u.state.with(|s|s.busy||s.checking)||u.space.dirty.with(Vec::is_empty)
                            on:click=move |_|save(u,true)>"Save all"<kbd>"Ctrl+Shift+S"</kbd></button>
                        <button role="menuitem" tabindex="-1" disabled=move||u.state.with(|s|s.file.is_none())
                            on:click=move |_|u.space.close(u,false)>"Close file"<kbd>"Ctrl+W"</kbd></button>
                    </div>
                </div>
                <hr/>
                {item("Manage models…","",move||u.modal.set("library"))}
                {item("Settings…","Ctrl+,",move||u.modal.set("appearance"))}
            })}
            {group("Edit",view!{
                {edit(u,"Undo","Ctrl+Z","undo")}
                {edit(u,"Redo","Ctrl+Y","redo")}
                <hr/>
                {edit(u,"Cut","Ctrl+X","cut")}
                {edit(u,"Copy","Ctrl+C","copy")}
                {edit(u,"Paste","Ctrl+V","paste")}
                <hr/>
                {edit(u,"Select all","Ctrl+A","selectAll")}
                <hr/>
                <div hidden=move||!editing()>{item("Find and replace","Ctrl+F",move||workspace::tool("find"))}</div>
                <div hidden=move||!project()>{item("Search project","Ctrl+Shift+F",move||navigator::select(u,">Search project"))}</div>
                {item("Search conversations","Ctrl+K",move||search_sessions(u))}
            })}
            {group("View",view!{
                {item("Command palette…","Ctrl+Shift+P",move||navigator::open(u,true))}
                <hr/>
                {item("Toggle sidebar","Ctrl+B",move||u.collapsed.update(|b| *b = !*b))}
                <div hidden=move||!project()>
                    {item("Sessions","",move||explorer::view_panel(u,"Sessions"))}
                    {item("Explorer","Ctrl+Shift+E",move||explorer::view_panel(u,"Explorer"))}
                    {item("Source control","Ctrl+Shift+G",move||explorer::view_panel(u,"Git"))}
                    <hr/>
                    {item("Toggle terminal","Ctrl+`",move||u.space.toggle_terminal(u))}
                    {item("New terminal","Ctrl+Shift+`",move||u.space.start(u,None,false))}
                </div>
                <hr/>
                {item("Toggle theme","",move||u.theme())}
            })}
            {group("Help",view!{
                {item("About Mata","",move||u.modal.set("about"))}
                {item("Open-source licenses","",move||u.modal.set("licenses"))}
            })}
        </div>
        <div class="drag-space" data-tauri-drag-region=""></div>
        <div class="window-controls">
            <button id="minimize" aria-label="Minimize" title="Minimize"><span></span></button>
            <button id="maximize" aria-label="Maximize" title="Maximize"><span></span></button>
            <button id="close-window" aria-label="Close window" title="Close window">{icon!("x")}</button>
        </div>
        </div>
    }
}
