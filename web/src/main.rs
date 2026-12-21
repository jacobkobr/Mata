use leptos::{ev, prelude::*};
use mata_shared::{Command as Cmd, Message, Thread, View as Snapshot};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, html};
use wasm_bindgen::{JsCast, prelude::*};
use web_sys::{HtmlInputElement, HtmlTextAreaElement};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_name=mataConnect)]
    fn connect(cb: &Closure<dyn FnMut(String)>);
    #[wasm_bindgen(js_name=mataDispatch)]
    fn dispatch(value: &str);
}
fn send(cmd: Cmd) {
    if let Ok(value) = serde_json::to_string(&cmd) {
        dispatch(&value)
    }
}
macro_rules! icon{($n:literal)=>{view!{<span aria-hidden="true" class="icon" inner_html=include_str!(concat!("../icons/",$n,".svg"))></span>}}}
mod appearance;
mod compare;
mod explorer;
mod generation;
mod git;
mod library;
mod models;
mod navigator;
mod search;
mod workspace;
fn storage() -> Option<web_sys::Storage> {
    window().local_storage().ok().flatten()
}
fn field(id: &str) -> String {
    document()
        .get_element_by_id(id)
        .and_then(|x| x.dyn_into::<HtmlInputElement>().ok())
        .map(|x| x.value())
        .unwrap_or_default()
}
fn composer() -> Option<HtmlTextAreaElement> {
    document().get_element_by_id("draft")?.dyn_into().ok()
}
fn focus() {
    if let Some(el) = composer() {
        let _ = el.focus();
    }
}
fn markdown(content: &str) -> String {
    let mut out = String::new();
    // No raw HTML, clickable model URLs, external image loads or generated attributes.
    let events = Parser::new_ext(
        content,
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH,
    )
    .filter_map(|ev| match ev {
        Event::Html(t) | Event::InlineHtml(t) => Some(Event::Text(t)),
        Event::Start(Tag::Link { .. } | Tag::Image { .. })
        | Event::End(TagEnd::Link | TagEnd::Image) => None,
        e => Some(e),
    });
    let events=events.flat_map(|event|{
        let header=if let Event::Start(Tag::CodeBlock(kind))=&event {
            let lang=match kind{
                pulldown_cmark::CodeBlockKind::Fenced(lang)=>lang.split_whitespace().next().unwrap_or("code"),
                _=>"code"
            };
            let safe=lang.chars().filter(|c|c.is_ascii_alphanumeric()||matches!(c,'+'|'#'|'-')).take(30).collect::<String>();
            Some(Event::Html(format!("<div class='block-head'><span>{safe}</span><button class='block-copy'>Copy code</button></div>").into()))
        }else{None};
        header.into_iter().chain(std::iter::once(event))
    });
    html::push_html(&mut out, events);
    out
}
const ATTACH: &str = "\n\n--- Mata attachment: ";
fn split_prompt(s: &str) -> (String, Vec<String>) {
    let mut chunks = s.split(ATTACH);
    (
        chunks.next().unwrap_or_default().to_owned(),
        chunks.map(str::to_owned).collect(),
    )
}
fn chips(u: Ui, items: Vec<String>, editable: bool) -> impl IntoView + use<> {
    view! {<div class="chips">{items.into_iter().enumerate().map(|(i,t)|{
    let (name,text)=t.split_once(" ---\n").unwrap_or(("Text",&t));
    let title=format!("{name} · {} B",text.len());
    view!{<div class="chip"><details><summary title=title>{name.to_owned()}</summary><pre>{text.to_owned()}</pre></details>
    {editable.then(||view!{<button title="Remove attachment" on:click=move |_|{
    u.attachments.update(|v|{if i<v.len(){v.remove(i);}});u.save_draft()
    }>{icon!("x")}</button>})}</div>}
    }).collect_view()}</div>}
}
#[derive(Copy, Clone)]
struct Ui {
    scrolled: RwSignal<bool>,
    positions: RwSignal<std::collections::HashMap<i64, (i32, u32, u32)>>,
    appearance: appearance::Appearance,
    space: workspace::Workspace,
    comparing: RwSignal<bool>,
    picks: RwSignal<Vec<String>>,
    git_visible: RwSignal<bool>,
    right_hidden: RwSignal<bool>,
    git_busy: RwSignal<bool>,
    git_status: RwSignal<String>,
    git_decision: RwSignal<Option<(String, mata_shared::GitAction)>>,
    attachments: RwSignal<Vec<String>>,
    find: RwSignal<bool>,
    intent: RwSignal<&'static str>,
    drawer: RwSignal<bool>,
    state: RwSignal<Snapshot>,
    draft: RwSignal<String>,
    model: RwSignal<String>,
    port: RwSignal<String>,
    modal: RwSignal<&'static str>,
    dark: RwSignal<bool>,
    collapsed: RwSignal<bool>,
    remember: RwSignal<[Thread; 2]>,
    file_filter: RwSignal<String>,
    search: RwSignal<String>,
    notice: RwSignal<String>,
    files: RwSignal<bool>,
    fresh: RwSignal<bool>,
}
impl Ui {
    fn label(self, id: &str) -> String {
        if id.starts_with("mata-managed-") {
            return self.state.with(|s| {
                s.library
                    .entries
                    .iter()
                    .find(|e| Some(e.id) == s.library.running)
                    .map_or("Managed model".into(), |e| e.name.clone())
            });
        }
        self.state.with(|s| {
            s.available
                .iter()
                .find(|item| item.request == id || item.id == id)
                .map_or_else(|| id.to_string(), |item| item.label())
        })
    }
    fn thread(self) -> Thread {
        self.state.with_untracked(|s| s.thread)
    }
    fn mode(self) -> i32 {
        self.state.with_untracked(|s| s.mode)
    }
    fn message(self) -> String {
        let mut s = self.draft.get_untracked();
        self.attachments.with_untracked(|a| {
            for file in a {
                s.push_str(ATTACH);
                s.push_str(file)
            }
        });
        s
    }
    fn save_draft(self) {
        send(Cmd::Draft(self.thread(), self.message()))
    }
    fn attach(self, file: String) {
        self.attachments.update(|a| {
            if !a.contains(&file) {
                a.push(file)
            }
        });
        self.save_draft();
        focus()
    }
    fn set_draft(self, s: String) {
        let (text, files) = split_prompt(&s);
        self.draft.set(text);
        self.attachments.set(files);
        self.save_draft();
        request_animation_frame(focus);
    }
    fn switch(self, m: i32) {
        self.modal.set("");
        self.files
            .set(m == 1 && self.state.with_untracked(|s| s.project.is_some()));
        send(Cmd::Open(m, self.remember.get_untracked()[m as usize]))
    }
    fn submit(self) {
        if self.state.with_untracked(|s| s.busy || s.checking) {
            send(Cmd::Stop);
            return;
        }
        let s = self.message();
        if s.trim().is_empty() {
            focus();
            return;
        }
        if self.mode() == 0 && self.comparing.get_untracked() {
            let picks = self.picks.get_untracked();
            if !(2..=4).contains(&picks.len()) {
                self.notice
                    .set("Choose two to four distinct models.".into());
                return;
            }
            send(Cmd::Compare(
                self.thread(),
                self.port.get_untracked(),
                picks,
                s,
                self.fresh.get_untracked(),
            ));
            return;
        }
        if self.mode() == 1 && self.intent.get_untracked() == "Edit" {
            if self.state.with_untracked(|s| s.project.is_some()) {
                self.modal.set("propose")
            } else {
                self.notice
                    .set("Open a folder before requesting project edits.".into())
            }
            return;
        }
        let s = if self.mode() == 1 && self.intent.get_untracked() == "Plan" {
            format!(
                "{s}\n\nReturn only an actionable Markdown checklist. Do not change files or run commands."
            )
        } else {
            s
        };
        send(Cmd::Send(
            self.thread(),
            self.port.get_untracked(),
            self.model.get_untracked(),
            s,
            self.fresh.get_untracked(),
        ))
    }
    fn retry(self) {
        send(Cmd::Retry(
            self.thread(),
            self.port.get_untracked(),
            self.model.get_untracked(),
        ))
    }
    fn theme(self) {
        self.appearance.set_theme(if self.dark.get_untracked() {
            "light"
        } else {
            "dark"
        })
    }
    fn receive(self, line: String) {
        let mut next = match serde_json::from_str::<Result<Snapshot, String>>(&line) {
            Ok(Ok(s)) => s,
            Ok(Err(e)) => {
                self.notice.set(e);
                return;
            }
            _ => {
                self.notice.set("Invalid desktop event".into());
                return;
            }
        };
        if !next.chunks.is_empty() {
            for (id, data) in next.chunks {
                workspace::write(id, &data)
            }
            return;
        }
        self.space.update(self, &mut next);
        let first = self.thread().0 == 0;
        let last = self.state.with_untracked(|s| s.busy);
        if !first && self.state.with_untracked(|s| s.port != next.port) {
            self.port.set(next.port.clone());
            self.picks.set(vec![]);
            self.comparing.set(false)
        }

        if next.restore
            && let Some(value) = storage().and_then(|s| {
                s.get_item(&format!("model-{}-{}", next.port, next.mode))
                    .ok()
                    .flatten()
            })
        {
            self.model.set(value)
        }
        if first {
            self.appearance.connect(next.appearance.take());
            self.port.set(next.port.clone());
            if self.model.get_untracked().is_empty() {
                self.model
                    .set(next.models.first().cloned().unwrap_or_default());
            }
        }
        if next.connected
            && last
            && !next.busy
            && !next.models.contains(&self.model.get_untracked())
            && let Some(name) = next.models.first()
        {
            self.model.set(name.clone())
        }
        if next.approval.is_some() && self.state.with_untracked(|s| s.approval.is_none()) {
            self.modal.set("approve")
        }
        if next.checking && !self.state.with_untracked(|s| s.checking) {
            self.drawer.set(true)
        }
        let mut position = None;
        if next.restore {
            if let Some(scroller) = document().get_element_by_id("scroll")
                && let Some(draft) = composer()
            {
                let key = self.thread().0;
                let last =
                    if scroller.scroll_height() - scroller.scroll_top() - scroller.client_height()
                        <= 45
                    {
                        -1
                    } else {
                        scroller.scroll_top()
                    };
                self.positions.update(|map| {
                    map.insert(
                        key,
                        (
                            last,
                            draft.selection_start().ok().flatten().unwrap_or_default(),
                            draft.selection_end().ok().flatten().unwrap_or_default(),
                        ),
                    );
                });
                position = self
                    .positions
                    .with_untracked(|m| m.get(&next.thread.0).copied());
            }
            self.scrolled.set(false);
            self.comparing.set(false);
            self.picks.set(vec![]);
            if first || self.state.with_untracked(|s| s.epoch != next.epoch) {
                self.git_visible.set(false);
                self.right_hidden.set(next.project.is_none());
                self.find.set(false);
                self.git_status.set(String::new());
            }
            self.git_decision.set(None);
            if next.mode == 1
                && next.project.is_some()
                && self.state.with_untracked(|s| s.project != next.project)
            {
                self.files.set(true);
                self.file_filter.set(String::new())
            }
            let intent = storage().and_then(|s| {
                s.get_item(&format!("mode-{}", next.thread.0))
                    .ok()
                    .flatten()
            });
            self.intent.set(match intent.as_deref() {
                Some("Edit") => "Edit",
                Some("Plan") => "Plan",
                _ => "Ask",
            });
            self.remember
                .update(|v| v[next.mode as usize] = next.thread);
            self.search.set(String::new());
            let (text, files) = split_prompt(&next.draft);
            self.draft.set(text);
            self.attachments.set(files);
            self.fresh.set(false);
            self.modal.set("");
            request_animation_frame(focus);
        }
        if next.accepted.as_ref().is_some_and(|s|*s==self.message()||s.strip_suffix("\n\nReturn only an actionable Markdown checklist. Do not change files or run commands.").is_some_and(|x|x==self.message())){self.draft.set(String::new());self.comparing.set(false);self.attachments.set(Vec::new());self.fresh.set(false);request_animation_frame(focus);}
        if let Some(text) = next.attachment.take() {
            self.attach(text.trim_start_matches("--- ").to_owned());
        }
        if next.import_notice.is_some() {
            self.modal.set("import")
        }
        if next.preview.is_some()
            && self.state.with_untracked(|s| s.preview.is_none())
            && next.mode == 1
        {
            // Reviewing a proposal must not switch the user's sidebar to Sessions.
            self.modal.set("review");
        }
        if self.git_busy.get_untracked()
            && let Some(result) = next.git_result.take()
        {
            if result == "Git updated"
                && self.state.with_untracked(|s| {
                    s.repo.as_ref().is_some_and(|r| {
                        r.review && next.repo.as_ref().is_some_and(|n| n.head != r.head)
                    })
                })
                && let Some(store) = storage()
            {
                let _ = store.remove_item(&format!("commit-{}", self.thread().0));
            }
            self.git_busy.set(false);
            self.git_status.set(result);
            self.notice.set(String::new());
        } else if self.state.with_untracked(|s| s.status != next.status) {
            self.notice.set(
                if matches!(
                    next.status.as_str(),
                    "Local only"
                        | "Complete"
                        | "Stopped"
                        | "Connected to local server"
                        | "Checklist saved"
                        | "Read only"
                ) || next.busy
                    || next.status.starts_with("Saved ")
                {
                    String::new()
                } else {
                    next.status.clone()
                },
            );
        }
        let autoscroll = next.restore
            || document()
                .get_element_by_id("scroll")
                .is_some_and(|e| e.scroll_height() - e.client_height() - e.scroll_top() < 100);
        if let Some(row) = next.line {
            request_animation_frame(move || {
                if let Some(el) = document().get_element_by_id(&format!("source-{row}")) {
                    el.scroll_into_view();
                    el.set_class_name("matched")
                }
            })
        }
        self.state.set(next);
        if let Some((top, start, end)) = position {
            request_animation_frame(move || {
                if let Some(area) = composer() {
                    let _ = area.set_selection_range(start, end);
                }
                if let Some(el) = document().get_element_by_id("scroll") {
                    el.set_scroll_top(if top < 0 { el.scroll_height() } else { top });
                    self.scrolled
                        .set(el.scroll_height() - el.client_height() - el.scroll_top() > 95)
                }
            })
        } else if autoscroll {
            request_animation_frame(|| {
                if let Some(e) = document().get_element_by_id("scroll") {
                    e.set_scroll_top(e.scroll_height())
                }
            });
        }
        if first {
            send(Cmd::Test(self.port.get_untracked()))
        }
    }
}
fn main() {
    console_error_panic_hook::set_once();
    mount_to_body(app);
}
fn app() -> impl IntoView {
    let appearance = appearance::Appearance::new();
    let u = Ui {
        scrolled: RwSignal::new(false),
        positions: RwSignal::new(Default::default()),
        appearance,
        space: workspace::Workspace::new(),
        comparing: RwSignal::new(false),
        picks: RwSignal::new(vec![]),
        git_visible: RwSignal::new(false),
        right_hidden: RwSignal::new(false),
        git_busy: RwSignal::new(false),
        git_status: RwSignal::new(String::new()),
        git_decision: RwSignal::new(None),
        attachments: RwSignal::new(Vec::new()),
        find: RwSignal::new(false),
        intent: RwSignal::new("Ask"),
        drawer: RwSignal::new(false),
        state: RwSignal::new(Snapshot::default()),
        draft: RwSignal::new(String::new()),
        model: RwSignal::new(String::new()),
        port: RwSignal::new(String::new()),
        modal: RwSignal::new(""),
        dark: appearance.dark,
        collapsed: RwSignal::new(false),
        remember: RwSignal::new([Thread(0); 2]),
        file_filter: RwSignal::new(String::new()),
        search: RwSignal::new(String::new()),
        notice: RwSignal::new(String::new()),
        files: RwSignal::new(false),
        fresh: RwSignal::new(false),
    };
    let cb = Closure::wrap(Box::new(move |s: String| u.receive(s)) as Box<dyn FnMut(String)>);
    u.space.bind(u);
    connect(&cb);
    cb.forget();
    let _copy = window_event_listener(ev::click, move |e| {
        let Some(el) = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        else {
            return;
        };
        if el.get_attribute("class").as_deref() != Some("block-copy") {
            return;
        }
        if let Some(code) = el
            .parent_element()
            .and_then(|e| e.next_element_sibling())
            .and_then(|e| e.text_content())
        {
            let result = window().navigator().clipboard().write_text(&code);
            wasm_bindgen_futures::spawn_local(async move {
                if wasm_bindgen_futures::JsFuture::from(result).await.is_ok() {
                    el.set_text_content(Some("✓ Copied"));
                    set_timeout(
                        move || el.set_text_content(Some("Copy code")),
                        std::time::Duration::from_millis(1400),
                    )
                } else {
                    u.notice.set("Clipboard unavailable.".into())
                }
            });
        }
    });
    let _keys = window_event_listener(ev::keydown, move |e| {
        if document().active_element().is_some_and(|x| {
            x.get_attribute("class")
                .is_some_and(|s| s.contains("xterm-helper-textarea"))
        }) {
            return;
        }
        if e.key() == "Escape" && u.space.menu.get_untracked().is_some() {
            u.space.menu.set(None);
            return;
        }
        if e.key() == "Escape"
            && u.modal.get_untracked().is_empty()
            && u.space.editing.get_untracked()
        {
            return;
        }
        if e.key() == "Escape" {
            u.modal.set("");
            focus()
        }
        if e.ctrl_key() || e.meta_key() {
            if !u.modal.get_untracked().is_empty() {
                return;
            }
            match e.key().to_ascii_lowercase().as_str() {
                "b" => {
                    e.prevent_default();
                    u.collapsed.update(|v| *v = !*v)
                }
                "," => {
                    e.prevent_default();
                    u.modal.set("appearance")
                }
                "e" | "g" if e.shift_key() && u.mode() == 1 => {
                    e.prevent_default();
                    explorer::view_panel(
                        u,
                        if e.key().eq_ignore_ascii_case("e") {
                            "Explorer"
                        } else {
                            "Git"
                        },
                    )
                }
                "o" if e.shift_key() && u.mode() == 1 => {
                    e.prevent_default();
                    explorer::browse(u)
                }
                "w" if u.mode() == 1 && u.state.with_untracked(|s| s.file.is_some()) => {
                    e.prevent_default();
                    u.space.close(u, false)
                }
                _ if e.code() == "Backquote" && u.mode() == 1 => {
                    e.prevent_default();
                    if e.shift_key() {
                        u.space.start(u, String::new(), false)
                    } else {
                        u.space.toggle_terminal(u)
                    }
                }
                "p" if e.shift_key() => {
                    e.prevent_default();
                    navigator::open(u, true)
                }
                "p" | "o" if u.mode() == 1 && u.state.with_untracked(|s| s.project.is_some()) => {
                    e.prevent_default();
                    navigator::open(u, e.shift_key());
                }
                "f" if u.mode() == 1
                    && e.shift_key()
                    && u.state.with_untracked(|s| s.project.is_some()) =>
                {
                    e.prevent_default();
                    navigator::select(u, ">Search project");
                }
                "s" if u.mode() == 1 && u.space.editing.get_untracked() => {
                    e.prevent_default();
                    let side = document()
                        .active_element()
                        .is_some_and(|el| el.closest("#cm-side").ok().flatten().is_some());
                    u.space.save(u, e.shift_key(), side)
                }
                "tab" => {
                    e.prevent_default();
                    u.switch(1 - u.mode())
                }
                "k" => {
                    e.prevent_default();
                    u.collapsed.set(false);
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
                "n" => {
                    e.prevent_default();
                    send(Cmd::New(u.mode()))
                }
                _ => (),
            }
        }
    });
    let code = Memo::new(move |_| u.state.with(|s| s.mode == 1));
    let empty = Memo::new(move |_| u.state.with(|s| s.messages.is_empty()));
    view! {
              <div class="app" style=move||appearance.css() class:compact=move||appearance.compact.get() class:still=move||appearance.still.get() class:dark=move||u.dark.get() class:fold=move||u.collapsed.get() class:code=move||code.get() class:empty=move||empty.get() class:gitmode=move||code.get()&&u.git_visible.get()
        class:gitdiff=move||code.get()&&u.git_visible.get()&&u.state.with(|s|s.repo.as_ref().is_some_and(|r|!r.title.is_empty()))
        class:onlyagent=move||u.space.only_agent.get() class:focusfile=move||code.get()&&u.space.full.get() class:withfile=move||code.get()&&!u.git_visible.get()&&u.state.with(|s|s.file.is_some())>
              {sidebar(u)}
              <div class="divider side-divider" data-divider="sidebar"></div>
              <main>
              <header>
              <button class="plain" title="Toggle sidebar" on:click=move |_|u.collapsed.update(|v|*v = !*v)>{icon!("panel-left")}</button>
              {move||u.state.with(|s|s.origin.is_some()).then(||view!{<button class="plain" title="Back to source" on:click=move |_|send(Cmd::Back)>{icon!("arrow-left")}</button>})}
              <div class="title" hidden=move||code.get()&&u.state.with(|s|s.project.is_some())>{move||u.state.with(|s|if s.title=="Untitled"{if s.mode==1{"New task".into()}else{"New chat".into()}}else{s.title.clone()})}</div>
              <div class="projectbar" hidden=move||!code.get()||u.state.with(|s|s.project.is_none())>
              <button title="Project switcher" on:click=move |_|u.modal.set("projects")>{icon!("folder-open")}<strong>{move||u.state.with(|s|s.project.clone())}</strong>{icon!("chevron-down")}</button>
              <span class="branch-name">{move||u.state.with(|s|s.repo.as_ref().map(|r|if r.branch.is_empty(){"Detached HEAD".to_string()}else{r.branch.clone()}))}</span></div>
              <button class="plain" title="Session options" on:click=move |_|u.modal.set("session")>{icon!("ellipsis")}</button>
              <div class="grow"></div>
              <button class="tag" hidden=move||u.state.with(|s|s.connected) on:click=move |_|u.modal.set("models")>"Check connection"</button>
              <div class="header-tools" hidden=move||!code.get()||u.state.with(|s|s.project.is_none())>
              <button class="plain return-agent" hidden=move||!u.state.with(|s|s.file.is_some()||s.repo.as_ref().is_some_and(|r|u.git_visible.get()&&!r.title.is_empty())) on:click=move |_|{u.space.full.set(false);u.space.only_agent.update(|v|*v = !*v)}>{move||if u.space.only_agent.get(){"Editor"}else{"Agent"}}</button>
              <button class="quick-open plain" title="Quick open (Ctrl+P)" on:click=move |_|navigator::open(u,false)>{icon!("files")}</button>
              <button class="terminal-open plain" title="Terminal" class:chosen=move||u.space.console.get() on:click=move |_|u.space.toggle_terminal(u)>{icon!("square-terminal")}</button>
              <button class="plain commands" title="Commands (Ctrl+Shift+P)" on:click=move |_|navigator::open(u,true)>{icon!("list-checks")}</button>
              </div>
              <button title="Toggle theme" class="plain" on:click=move |_|u.theme()>{move||if u.dark.get(){icon!("sun").into_any()}else{icon!("moon").into_any()}}</button>
              </header>
              <div class="workspace">
              {workspace::editor(u)}{git::pane(u)}<div class="divider dock-divider" data-divider="dock"></div>
              <section class="chat">
              <div id="scroll" on:scroll=move |_|{
                if let Some(e)=document().get_element_by_id("scroll"){u.scrolled.set(e.scroll_height()-e.client_height()-e.scroll_top()>95)}
              }>
              <div class="timeline">
              {move||u.state.with(|s|s.messages.iter().map(|m|turn(u,m)).collect_view())}
              </div>
              </div>
              {move||u.state.with(|s|s.mode==1&&!s.activity.is_empty()).then(||view!{
              <details class="activity"><summary>{move||u.state.with(|s|format!("{} actions · {}",s.activity.len(),s.activity.last().cloned().unwrap_or_default()))}</summary>
              {move||u.state.with(|s|s.activity.iter().map(|line|{let label=line.clone();if let Some(path)=label.strip_prefix("Read ").and_then(|s|s.split(" · ").next()).filter(|p|s.files.iter().any(|v|v==p)){
              let path=path.to_owned();view!{<button on:click=move |_|send(Cmd::Read(path.clone()))>{label}</button>}.into_any()
              }else{view!{<div>{label}</div>}.into_any()}}).collect_view())}
              </details>})}
              <div class="compose-wrap">
              <button class="to-end" title="Jump to latest response" hidden=move||!u.scrolled.get() on:click=move |_|{
                if let Some(e)=document().get_element_by_id("scroll"){e.set_scroll_top(e.scroll_height())}
              }>{icon!("chevron-down")}</button>
              <div class="intro">
              <div class="mark" inner_html=include_str!("../mark.svg")></div>
              <h1>{move||if code.get(){"What are we building?"}else{"How can I help?"}}</h1>
              </div>
              <div class="tasktools" hidden=move||!code.get()>
              {move||u.state.with(|s|s.preview.is_some()).then(||view!{<button class="primary reviewbtn" on:click=move |_|u.modal.set("review")>{move||u.state.with(|s|format!("Review proposed edits ({})",s.changes.len()))}</button>})}
              {move||u.state.with(|s|s.output.is_some()).then(||view!{<button class="output-toggle" on:click=move |_|u.drawer.update(|x|*x = !*x)>{icon!("square-terminal")}"Test output"</button>})}
              {move||u.state.with(|s|s.undo).then(||view!{<button class="undo-agent" on:click=move |_|u.modal.set("undo")>"Undo"</button>})}
              </div>
              {composer_view(u)}
              </div>
              </section>
              </div>
    {workspace::console(u)}

              {move||u.state.with(|s|s.mode==1&&s.output.is_some()&&u.drawer.get()).then(||view!{
              <section class="output">
              <div class="filebar">{move||u.state.with(|s|s.checking).then(||view!{<span class="dots running"><i></i><i></i><i></i></span>})}<strong>"Test output"</strong><span>{move||u.state.with(|s|s.output.as_ref().map(|o|o.1.clone()))}</span>
              {move||u.state.with(|s|s.checking).then(||view!{<button on:click=move |_|send(Cmd::Stop)>"Cancel"</button>})}
              <button title="Close output" on:click=move |_|u.drawer.set(false)>{icon!("x")}</button></div>
              {move||u.state.with(|s|s.output.as_ref().map(|(_,_,text)|navigator::links(u,text)))}
              <pre>{move||u.state.with(|s|s.output.as_ref().map(|(cmd,_,log)|format!("{cmd}\n\n{log}")))}</pre></section>
              })}
              </main>
              {dialogs(u)}
              </div>
              }
}
fn sidebar(u: Ui) -> impl IntoView {
    let code = move || u.state.with(|s| s.mode == 1);
    view! {
    <aside>
    <div class="modes">
    <button class:active=move||!code() on:click=move |_|u.switch(0)>{icon!("message-circle")}"Chat"</button>
    <button class:active=code on:click=move |_|u.switch(1)>{icon!("square-terminal")}"Code"{move||u.state.with(|s|s.running.is_some()||s.preview.is_some()||s.checking).then(||view!{<i class="on"></i>})}</button>
    </div>
    <div class="views" hidden=move||!code()||u.state.with(|s|s.project.is_none())>
    <button class="sessions-open" title="Sessions" class:chosen=move||u.right_hidden.get() on:click=move |_|explorer::view_panel(u,"Sessions")>{icon!("message-square")}</button>
    <button class="explorer-open" title="Explorer (Ctrl+Shift+E)" class:chosen=move||!u.right_hidden.get()&&!u.git_visible.get()&&!u.find.get() on:click=move |_|explorer::view_panel(u,"Explorer")>{icon!("files")}</button>
    <button title="Search project text" class:chosen=move||u.find.get()&&!u.right_hidden.get()&&!u.git_visible.get() on:click=move |_|explorer::view_panel(u,"Search")>{icon!("search")}</button>
    <button class="git-open" title="Source control" class:chosen=move||u.git_visible.get() on:click=move |_|git::open(u)>{icon!("git-branch")}</button>
    </div>
    {rail(u)}
    <div class="sessions" hidden=move||code()&&u.state.with(|s|s.project.is_some())&&!u.right_hidden.get()>
    <button class="new" on:click=move |_|send(Cmd::New(u.mode()))>{icon!("square-pen")}{move||if code(){"New task"}else{"New chat"}}<span class="grow"></span><kbd>"Ctrl N"</kbd></button>
    <label class="search">{icon!("search")}<input id="search" placeholder="Search" prop:value=move||u.search.get() on:input=move|e|{let s=event_target_value(&e);u.search.set(s.clone());send(Cmd::Search(s))}/><kbd>"Ctrl K"</kbd></label>
    <div class="projects" hidden=move||u.state.with(|s|s.project.is_some())>
    <button class="new" on:click=move |_|{u.files.set(true);if u.space.dirty.with_untracked(|paths|paths.is_empty()){send(Cmd::Folder)}else{u.notice.set("Save or discard open edits before changing projects.".into())}}>{icon!("folder-open")}"Open folder"</button>
    {move||u.state.with(|s|s.project.clone()).map(|name|view!{<button class="project" on:click=move |_|{u.right_hidden.set(false);u.git_visible.set(false);u.find.set(false);u.files.set(true)}>{icon!("folder")}{name}</button>})}
    <details class="recent-folders" hidden=move||u.state.with(|s|s.recent.is_empty())>
    <summary>"Recent folders"</summary>
    {move||u.state.with(|s|s.recent.iter().map(|(t,path,n)|{
       let id=*t;
       let name=path.rsplit(['\\','/']).next().unwrap_or(path).to_owned();
       view!{<button class="project resume" title=path.clone() on:click=move |_|{
           if u.space.dirty.with_untracked(|paths|paths.is_empty()){send(Cmd::Resume(id))}else{u.notice.set("Save or discard open edits before changing projects.".into())}
       }>{icon!("folder")}<span>{name}</span><small>{n.to_string()}</small></button>}
    }).collect_view())}
    </details>
    </div>
    <div class="section session-head"><button class:selected=move||!u.state.with(|s|s.archive_view) on:click=move |_|send(Cmd::ArchiveView(false))>{move||if code(){"Tasks"}else{"Recent"}}</button>
    <button class="archived-view" class:chosen=move||u.state.with(|s|s.archive_view) aria-pressed=move||u.state.with(|s|s.archive_view).to_string() on:click=move |_|send(Cmd::ArchiveView(!u.state.with_untracked(|s|s.archive_view)))>"Archived"</button></div>
    <nav>
    {move||u.state.with(|s|{let mode=s.mode;let current=s.thread;
    view!{<div>{s.list.iter().map(|row|{let t=row.thread;let title=&row.title;let text=if title=="Untitled"{if mode==0{"New chat"}else{"New task"}}else{title};
    let state=if s.running==Some(t){"Running"}else if t==current && s.preview.is_some(){"Review"}else{match row.state.as_str(){"Interrupted"|"Stopped"|"Needs attention"=>&row.state,_=>""}};
    view!{<button class="row" title=text.to_string() class:selected=t==current on:click=move |_|send(Cmd::Open(mode,t))>
    {if row.pinned{view!{<span class="pinned" title="Pinned">"★"</span>}.into_any()}else{icon!("message-square").into_any()}}
    <span class="session-name">{text.to_owned()}</span>{(!state.is_empty()).then(||view!{<span class="session-state">{state.to_owned()}</span>})}</button>}
    }).collect_view()}{s.list.is_empty().then(||view!{<small>"No results"</small>})}</div>}.into_any()})
    }
    </nav>
    </div>
    <div class="side-footer"><button class="settings" title="Settings" on:click=move |_|u.modal.set("appearance")>{icon!("settings-2")}"Settings"</button>
    <button class="plain" title="Manage models" on:click=move |_|u.modal.set("library")>{icon!("braces")}</button></div>
    </aside>
    }
}
fn turn(u: Ui, m: &Message) -> impl IntoView + use<> {
    let prompt = m.prompt.clone();
    let (question, items) = split_prompt(prompt.strip_suffix(navigator::PLAN).unwrap_or(&prompt));
    let id = m.id.parse::<i64>().unwrap_or(0);
    let plan = u.mode() == 1
        && m.state == "Complete"
        && (m.prompt.ends_with(navigator::PLAN) || !m.checklist.is_empty());
    let latest = u
        .state
        .with_untracked(|s| s.messages.last().is_some_and(|v| v.id == m.id));
    let answer = m.answer.clone();
    let model_change = u.state.with_untracked(|s| {
        s.messages
            .iter()
            .take_while(|v| v.id != m.id)
            .last()
            .is_some_and(|v| v.model != m.model)
    });
    let transfer = answer.clone();
    let rendered = markdown(&answer);
    let pending = m.state == "Running";
    let waiting = pending && m.answer.is_empty();
    view! {
          <article>
          {m.clean.then(||view!{<small>"New context"</small>})}
          <div class="prompt">{if let Some((task,source))=question.split_once("\n\nFile: "){view!{<span>{task.to_owned()}</span><details><summary>"File and edit instructions"</summary><pre>{source.to_owned()}</pre></details>}.into_any()}else{question.into_any()}}{chips(u,items,false)}</div>
          <div class="actions right"><button title="Edit as new draft" on:click=move |_|u.set_draft(prompt.clone())>{icon!("pencil")}</button></div>
          {compare::answers(u,m)}
       <div hidden=!m.candidates.is_empty()>
       {waiting.then(||view!{<div class="waiting" role="status"><span class="dots"><i></i><i></i><i></i></span>"Waiting for response"</div>})}
       <div class="byline" hidden=pending><span hidden=move||!model_change title=m.model.clone()>{u.label(&m.model)}</span><small>{if m.state=="Complete"{String::new()}else{m.state.clone()}}</small></div>
          {if plan {view!{<details class="stats"><summary>"Original plan"</summary><div class="answer" inner_html=rendered></div></details>}.into_any()}else{view!{<div class="answer" inner_html=rendered></div>}.into_any()}}
          {plan.then(||navigator::plan(u,m))}
          {(!plan && !pending && u.mode()==1).then(||navigator::links(u,&m.answer))}
    {(!m.details.is_empty()).then(||view!{<details class="stats"><summary>"Request details"</summary><pre>{m.details.clone()}</pre></details>})}
          <div class="actions" hidden=pending>
          {latest.then(||view!{<button class="retry-answer" title="Retry with the selected model" disabled=move||u.state.with(|s|s.busy||s.checking) on:click=move |_|u.retry()>{icon!("rotate-ccw")}"Retry"</button>})}
          {(m.state=="Complete").then(||view!{<button title="Branch from this answer" class="fork-answer" on:click=move |_|send(Cmd::Fork(u.thread(),id))>{icon!("git-branch")}"Branch"</button>})}
          <button title="Copy answer" on:click=move |_|{let _=window().navigator().clipboard().write_text(&answer);}>{icon!("copy")}</button>
          <button title="Transfer answer to a new draft" on:click=move |_|{
          let selection=window().get_selection().ok().flatten().and_then(|s|s.to_string().as_string()).unwrap_or_default();
          send(Cmd::Handoff(u.thread(),if selection.trim().is_empty(){transfer.clone()}else{selection}))}>{icon!("arrow-right")}{if u.mode()==0{"To Code"}else{"To Chat"}}</button>
          </div>
          </div>
          </article>
          }
}

fn receive_files(u: Ui, files: web_sys::FileList) {
    let owner = u.thread();
    let values = (0..files.length())
        .filter_map(|i| files.item(i))
        .collect::<Vec<_>>();
    if values.is_empty() {
        return;
    }
    if values.len() > 12 || values.iter().map(|f| f.size()).sum::<f64>() > 524288. {
        u.notice
            .set("Attach up to 12 text files totaling 512 KiB at a time.".into());
        return;
    }
    wasm_bindgen_futures::spawn_local(async move {
        let mut ready = vec![];
        for file in values {
            let name = file.name();
            if file.size() > 131072.
                || name.contains(['\r', '\n'])
                || file.type_().starts_with("image/")
            {
                u.notice.set(format!("Cannot attach {name}. This composer accepts UTF-8 text files up to 128 KiB each."));
                return;
            }
            let buffer = wasm_bindgen_futures::JsFuture::from(file.array_buffer()).await;
            if u.thread() != owner {
                return;
            }
            let Some(text) = buffer
                .ok()
                .and_then(|v| String::from_utf8(web_sys::js_sys::Uint8Array::new(&v).to_vec()).ok())
                .filter(|s| !s.contains('\0') && !s.contains(ATTACH))
            else {
                u.notice.set(format!("Cannot read {name} as a text attachment. Choose a UTF-8 file without embedded attachment markers."));
                return;
            };
            ready.push(format!("{name} ---\n{text}"));
        }
        u.attachments.update(|items| {
            for item in ready {
                if !items.contains(&item) {
                    items.push(item)
                }
            }
        });
        u.save_draft();
        focus()
    })
}
fn composer_view(u: Ui) -> impl IntoView {
    let over = RwSignal::new(false);
    let busy = move || u.state.with(|s| s.busy || s.checking);
    let code = move || u.state.with(|s| s.mode == 1);

    view! {
              {move||(!u.notice.with(|s|s.is_empty())).then(||view!{<div class="notice">{move||u.notice.get()}<button title="Dismiss" on:click=move |_|u.notice.set(String::new())>{icon!("x")}</button></div>})}
              <div class="composer" class:dropping=move||over.get()
              on:dragover=move|e|{e.prevent_default();over.set(true)}
              on:dragleave=move|_|over.set(false)
              on:drop=move|e|{
                  e.prevent_default();over.set(false);
                  let tree=u.space.dragging.get_untracked();
                  if !tree.is_empty(){
                      u.space.selection.set(tree.clone());u.space.selected.set(tree[0].clone());
                      u.modal.set("folder-context");
                  }else if let Some(files)=e.data_transfer().and_then(|d|d.files()){receive_files(u,files)}
              }>
           {compare::picker(u)}
              {move||chips(u,u.attachments.get(),true)}
              <textarea id="draft" rows="1" on:paste=move|e|{
                  if let Some(files)=e.clipboard_data().and_then(|d|d.files()).filter(|f|f.length()>0){
                      e.prevent_default();receive_files(u,files)
                  }
              } placeholder=move||if code(){match u.intent.get(){"Edit"=>"Describe the outcome you want…","Plan"=>"What should we plan?",_=>"Ask about your code…"}}else{"Message Mata…"}
              prop:value=move||u.draft.get() on:input=move|e|{
              u.draft.set(event_target_value(&e));u.save_draft();
              } on:keydown=move|e|{if e.key()=="Enter"&&!e.shift_key()&&!e.is_composing(){e.prevent_default();if !busy(){u.submit()}}}></textarea>
              <div class="tools">
              <select class="intent" aria-label="Agent mode" hidden=move||!code() title="Ask and Plan are read-only. Agent proposes changes for review." prop:value=move||u.intent.get() on:change=move |e|{
                if let Some(s)=storage(){let _=s.set_item(&format!("mode-{}",u.thread().0),&event_target_value(&e));}
                u.intent.set(match event_target_value(&e).as_str(){"Edit"=>"Edit","Plan"=>"Plan",_=>"Ask"});focus()
              }><option value="Ask">"Ask"</option><option value="Plan">"Plan"</option><option value="Edit">"Agent"</option></select>
              <button title="Attach text file" on:click=move |_|send(Cmd::Attach)>{icon!("plus")}</button>
              <button class="model" title="Model and connection" on:click=move |_|u.modal.set("models")>{icon!("braces")}<span>{move||u.label(&u.model.get())}</span>{icon!("chevron-down")}</button>
              <div class="grow"></div>
              <button title="Generation settings" disabled=busy hidden=move||code()&&u.intent.get()=="Edit" on:click=move |_|u.modal.set("generation")>{icon!("sliders-horizontal")}</button>
        <button class="compare-toggle" title="Compare local models" hidden=code disabled=busy class:chosen=move||u.comparing.get() on:click=move |_|{u.comparing.update(|v|*v = !*v);u.picks.set(vec![])}>{icon!("columns-2")}<span>"Compare"</span></button>
           <button class="history" title="Exclude earlier messages from this send and follow-ups" class:chosen=move||u.fresh.get() on:click=move |_|u.fresh.update(|v|*v = !*v)>{icon!("history")}{move||if u.fresh.get(){"Fresh"}else{"History"}}</button>
              <button class="submit" disabled=move||!busy()&&u.comparing.get()&&u.picks.with(|p|p.len()<2) title=move||if busy(){"Stop"}else{"Send"} on:click=move |_|u.submit()>{move||if busy(){icon!("square").into_any()}else{icon!("arrow-up").into_any()}}</button>
              </div>
              </div>
    }
}
fn dialogs(u: Ui) -> impl IntoView {
    let close = move || {
        u.modal.set("");
        focus()
    };
    view! {
                <div class="overlay" class:reviewing=move||matches!(u.modal.get(),"review"|"disk") hidden=move||u.modal.get().is_empty() on:click=move |_|close()>
                <section role="dialog" aria-modal="true" on:click=|e|e.stop_propagation()>
                <button class="close" title="Close" on:click=move |_|close()>{icon!("x")}</button>
                {move||match u.modal.get(){
                "disk"=>workspace::compare_disk(u).into_any(),
                "appearance"=>appearance::panel(u).into_any(),
                "about"=>appearance::about(u).into_any(),
                "licenses"=>appearance::licenses(u).into_any(),
                "navigate"=>navigator::palette(u).into_any(),
                "plan"=>navigator::edit_plan(u).into_any(),
                "generation"=>generation::panel(u).into_any(),
          "projects"=>explorer::projects(u).into_any(),
          "trash"|"folder-context"=>explorer::confirm(u).into_any(),
          "kill"=>workspace::kill(u).into_any(),
          "terminal"=>workspace::approval(u).into_any(),
    "library"=>library::panel(u).into_any(),
    "catalog"=>library::catalog(u).into_any(),
       "models"=>models::panel(u).into_any(),
                "checks"=>view!{
                <h2>"Run project tests"</h2><p>{if u.state.with_untracked(|s|s.changes.is_empty()){"Test the working tree."}else{"Test an isolated copy with the selected changes. On failure Mata can send up to 2,700 bytes of diagnostics to your local model for revision. New runs require approval."}}</p>
                <label for="filter">"Test name or module (optional)"</label>
                <input class="box" id="filter" placeholder="All tests"/>
                <footer><button on:click=move |_|close()>"Cancel"</button><button class="primary" on:click=move |_|{let filter=field("filter");close();send(Cmd::RequestCheck(filter))}>"Review command"</button></footer>
                }.into_any(),
                "approve"=>{
                let (id,desc)=u.state.with_untracked(|s|s.approval.clone().unwrap_or_default());
                view!{<h2>"Trust and run once?"</h2>
                <pre>{desc}</pre><p>"Build scripts and tests run with your Windows account permissions. They can change files and use the network. The test directory is not a process sandbox."</p>
                <footer><button on:click=move |_|{send(Cmd::AnswerCheck(id,false));close()}>"Deny"</button><button class="primary" on:click=move |_|{send(Cmd::AnswerCheck(id,true));close()}>"Run once"</button></footer>}.into_any()
                },
                "propose"=>view!{
                <h2>"Propose an edit"</h2>
                <p>{move||format!("Send this task with relevant files from {} to {} at 127.0.0.1:{}?",u.state.with(|s|s.project.clone().unwrap_or_default()),u.model.get(),u.port.get())}</p>
                <small>{move||if u.state.with(|s|s.service_agent){"The local coding service can search and edit an isolated copy of indexed text files. It cannot run project commands. Review changes before applying them."}else{"Mata can read more project files as needed. Review changes before applying them."}}</small>
                <footer><button on:click=move |_|close()>"Cancel"</button><button class="primary" on:click=move |_|{send(Cmd::Edit(u.thread(),u.port.get_untracked(),u.model.get_untracked(),u.message()));close()}>"Request proposal"</button></footer>
                }.into_any(),
                "session"=>view!{
                <h2>"Session details"</h2><label for="title">"Name"</label>
                <input id="title" class="box" value=u.state.with_untracked(|s|s.title.clone())/>
                <div class="session-tools">
                <button class="pin" class:chosen=move||u.state.with(|s|s.pinned) on:click=move |_|{send(u.state.with_untracked(|s|Cmd::Mark(s.thread,!s.pinned,s.archived)));close()}>{move||if u.state.with(|s|s.pinned){"Unpin"}else{"Pin to top"}}</button>
                <button class="archive" on:click=move |_|{send(u.state.with_untracked(|s|Cmd::Mark(s.thread,s.pinned,!s.archived)));close()}>{move||if u.state.with(|s|s.archived){"Restore"}else{"Archive"}}</button>
                </div>
                <footer><button class="danger" on:click=move |_|u.modal.set("delete")>"Delete…"</button><button class="primary" on:click=move |_|{send(Cmd::Rename(u.thread(),field("title")));close()}>"Save"</button></footer>
                }.into_any(),
                "review"|"delete"|"undo"|"import"=>{
                let kind=u.modal.get_untracked();
                let decide=move|yes|{
                    if yes && matches!(kind,"review"|"undo") && !u.space.dirty.with_untracked(Vec::is_empty){
                        close();u.notice.set("Save or discard open editor changes before applying or undoing an edit.".into());return
                    }
                    match kind{"review"=>send(Cmd::Decide(u.thread(),yes)),"import"=>send(Cmd::ConfirmImport(yes)),"delete" if yes=>send(Cmd::Delete(u.thread())),"undo" if yes=>send(Cmd::Undo(u.thread())),_=>()}close()};
                view!{<h2>{match kind{"review"=>"Review change","import"=>"Import preview","delete"=>"Delete this session?",_=>"Undo the last edit?"}}</h2>
                {if kind=="review"{diff(u).into_any()}else{view!{<pre>{u.state.with_untracked(|s|match kind{"review"=>s.preview.clone().unwrap_or_default(),"import"=>s.import_notice.clone().unwrap_or_default(),"delete"=>"This will remove all messages and the draft.".into(),_=>"The file must still match the applied edit.".into()})}</pre>}.into_any()}}
                <footer><button on:click=move |_|decide(false)>{if kind=="review"{"Reject all"}else{"Cancel"}}</button>
                <button class="primary" on:click=move |_|decide(true)>{match kind{"review"=>"Apply selected","import"=>"Import","delete"=>"Delete",_=>"Undo"}}</button></footer>}.into_any()
                },
                _=>().into_any()
                }}
                </section>
                </div>
                }
}

fn rail(u: Ui) -> impl IntoView {
    let mounted = Memo::new(move |_| u.state.with(|s| s.mode == 1 && s.project.is_some()));
    view! {<Show when=move||mounted.get()>
          <section class="rail" hidden=move||u.right_hidden.get()>
          <div hidden=move||!u.git_visible.get()>{git::panel(u)}</div>
    <div hidden=move||u.git_visible.get()||!u.find.get()>
          {search::panel(u)}
          </div>
          <div class="explorer" hidden=move||u.git_visible.get()||u.find.get()>
          {explorer::tree(u)}
          </div>
          </section>
          </Show>}
}
fn diff(u: Ui) -> impl IntoView {
    view! {<div class="diff">
    {move||u.state.with(|s|s.changes.iter().map(|file|{
    let name=file.path.clone();let path=name.clone();
    view!{<section>
    <label><input type="checkbox" prop:checked=file.parts.iter().any(|p|p.enabled) on:change=move |e|send(Cmd::Toggle(path.clone(),None,event_target_checked(&e)))/>{format!("{} · {}",file.kind,file.path)}</label>
    {file.parts.iter().enumerate().map(|(i,p)|{
    let n=name.clone();
    view!{<div class="hunk" class:off=!p.enabled>
    <label><input type="checkbox" prop:checked=p.enabled on:change=move |e|send(Cmd::Toggle(n.clone(),Some(i),event_target_checked(&e)))/>{format!("Line {}  ·  −{}  +{}",p.start+1,p.old.lines().count(),p.new.lines().count())}</label>
    {(!p.old.is_empty()).then(||view!{<pre class="removed">{p.old.clone()}</pre>})}
    {(!p.new.is_empty()).then(||view!{<pre class="added">{p.new.clone()}</pre>})}
    </div>}
    }).collect_view()}
    </section>}
    }).collect_view())}
    </div>}
}
