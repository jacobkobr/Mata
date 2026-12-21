use super::*;

pub const PLAN: &str =
    "\n\nReturn only an actionable Markdown checklist. Do not change files or run commands.";

fn targets(text: &str, files: &[String]) -> Vec<(String, usize)> {
    let mut result = Vec::new();
    for word in text
        .split(|c: char| c.is_whitespace() || "()[]{}<>*,;\"'".contains(c) || c == char::from(96))
    {
        let token = word.trim_end_matches(['.', ':']).trim_start_matches("./");
        let (name, line) = token.split_once([':', '#']).unwrap_or((token, ""));
        let Ok(i) = files.binary_search_by(|s| s.as_str().cmp(name)) else {
            continue;
        };
        let line = line
            .trim_start_matches('L')
            .split([':', '-'])
            .next()
            .and_then(|x| x.parse::<usize>().ok())
            .unwrap_or(1)
            .clamp(1, 131072);
        let reference = (files[i].clone(), line);
        if !result.contains(&reference) {
            result.push(reference)
        }
        if result.len() == 12 {
            break;
        }
    }
    result
}
pub fn links(u: Ui, text: &str) -> impl IntoView + use<> {
    let names = u.state.with_untracked(|s| {
        if s.mode == 1 {
            targets(text, &s.files)
        } else {
            vec![]
        }
    });
    view! {<div class="references">{names.into_iter().map(|(path,line)|{
        let label=format!("{path}:{line}");
        view!{<button title=label.clone() on:click=move |_|{u.git_visible.set(false); send(Cmd::Jump(path.clone(),line))}>{icon!("file-code")}<span>{label.clone()}</span></button>}
    }).collect_view()}</div>}
}
fn steps(text: &str) -> Vec<(bool, String)> {
    text.lines()
        .filter_map(|s| {
            let s = s.trim().trim_start_matches(['-', '*', '+']).trim();
            let done = s.starts_with("[x]") || s.starts_with("[X]");
            (done || s.starts_with("[ ]")).then(|| (done, s[3..].trim().to_string()))
        })
        .take(200)
        .collect()
}
fn encode(items: &[(bool, String)]) -> String {
    items
        .iter()
        .map(|(done, s)| format!("- [{}] {s}", if *done { "x" } else { " " }))
        .collect::<Vec<_>>()
        .join("\n")
}
pub fn plan(u: Ui, m: &Message) -> impl IntoView + use<> {
    let visible = u.mode() == 1
        && m.state == "Complete"
        && (m.prompt.ends_with(PLAN) || !m.checklist.is_empty());
    let turn = m.id.parse::<i64>().unwrap_or(0);
    let thread = u.thread();
    let initial = if m.checklist.is_empty() {
        &m.answer
    } else {
        &m.checklist
    };
    let mut list = steps(initial);
    if list.is_empty() && visible {
        list = initial
            .lines()
            .filter(|s| !s.trim().is_empty())
            .take(200)
            .map(|s| (false, s.to_owned()))
            .collect()
    }
    let left = list
        .iter()
        .filter(|(done, _)| !*done)
        .cloned()
        .collect::<Vec<_>>();
    let progress = format!("{} of {} done", list.len() - left.len(), list.len());
    let saved = encode(&list);
    let list = std::rc::Rc::new(list);
    let pending = encode(&left);
    let goal = m.prompt.strip_suffix(PLAN).unwrap_or(&m.prompt).to_owned();
    view! {<section class="checklist" hidden=!visible>
        <div><strong>"Plan"</strong><small>{progress}</small><span class="grow"></span>
        <button class="edit-plan" on:click=move |_|{u.space.plan.set((turn,saved.clone()));u.modal.set("plan")}>{icon!("pencil")}"Edit plan"</button></div>
        {list.iter().enumerate().map(|(i,(done,s))|{
            let items=list.clone();
            let shown=s.replace(char::from(96),"");
            view!{<div class="step"><label><input type="checkbox" disabled=move||u.state.with(|s|s.busy||s.checking) prop:checked=*done on:change=move |_|{
                let mut changed=items.as_ref().clone();
                changed[i].0 = !changed[i].0;
                send(Cmd::Checklist(thread,turn,encode(&changed)))
            }/><span>{shown}</span></label>{links(u,s)}</div>}
        }).collect_view()}
        <button class="use-plan" disabled=left.is_empty() on:click=move |_|{
            if !u.message().trim().is_empty(){u.notice.set("Clear or send the current draft first.".into());return}
            u.intent.set("Edit");u.set_draft(format!("Implement the remaining steps for this request.\n{}\n\n{}",goal,pending));
        }>{icon!("arrow-right")}"Draft remaining steps"</button>
    </section>}
}
pub fn edit_plan(u: Ui) -> impl IntoView {
    let (turn, text) = u.space.plan.get_untracked();
    view! {<h2>"Edit plan"</h2><p>"One step per line. Use [x] for completed steps. The original answer stays in the conversation."</p>
    <textarea id="plan-text" aria-label="Plan steps" prop:value=text></textarea>
    <footer><button on:click=move |_|u.modal.set("")>"Cancel"</button><button class="primary save-plan" on:click=move |_|{
        if let Some(el)=document().get_element_by_id("plan-text").and_then(|el|el.dyn_into::<HtmlTextAreaElement>().ok()){
            let value=el.value();
            let list=value.lines().filter(|l|!l.trim().is_empty()).map(|s|{
                steps(s).pop().unwrap_or_else(||(false,s.trim().to_owned()))
            }).collect::<Vec<_>>();
            if list.is_empty()||list.len()>200||encode(&list).len()>32768{el.set_custom_validity("Enter 1–200 steps, up to 32 KiB.");el.report_validity();return}
            send(Cmd::Checklist(u.thread(),turn,encode(&list)));u.modal.set("");
        }
    }>"Save plan"</button></footer>}
}

const COMMANDS: &[&str] = &[
    "Open file",
    "Search project",
    "Source control",
    "Run tests",
    "Toggle terminal",
    "New task",
    "Generation settings",
    "Manage models",
    "Toggle theme",
    "Switch to Chat",
    "Switch to Code",
    "Open folder",
    "Explorer",
    "Appearance",
    "Compare models",
    "Toggle history",
    "New chat",
];
fn choices(u: Ui) -> Vec<String> {
    let q = u.space.query.get().to_lowercase();
    if let Some(query) = q.strip_prefix('>') {
        return COMMANDS
            .iter()
            .filter(|name| {
                let code = u.state.with(|s| s.mode == 1);
                let enabled = match **name {
                    "New chat" | "Compare models" | "Switch to Code" => !code,
                    "Switch to Chat" | "New task" | "Open folder" => code,
                    "Generation settings"
                    | "Manage models"
                    | "Toggle theme"
                    | "Appearance"
                    | "Toggle history" => true,
                    _ => code && u.state.with(|s| s.project.is_some()),
                };
                enabled && name.to_lowercase().contains(query.trim())
            })
            .map(|name| format!(">{name}"))
            .collect();
    }
    u.state.with(|s| {
        let mut files = s
            .files
            .iter()
            .filter(|p| {
                let text = p.to_lowercase();
                let mut chars = text.chars();
                q.chars().all(|c| chars.any(|ch| ch == c))
            })
            .collect::<Vec<_>>();
        files.sort_by_key(|p| {
            (
                !p.rsplit('/')
                    .next()
                    .unwrap_or_default()
                    .to_lowercase()
                    .starts_with(&q),
                p.len(),
            )
        });
        files.into_iter().take(50).cloned().collect()
    })
}
pub fn open(u: Ui, commands: bool) {
    u.space
        .query
        .set(if commands { ">".into() } else { String::new() });
    u.space.index.set(0);
    u.modal.set("navigate");
    request_animation_frame(|| {
        if let Some(el) = document()
            .get_element_by_id("quick")
            .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
        {
            let _ = el.focus();
        }
    });
}
pub fn select(u: Ui, item: &str) {
    u.modal.set("");
    match item {
        ">Switch to Code" => u.switch(1),
        ">Open folder" => explorer::browse(u),
        ">Explorer" => explorer::view_panel(u, "Explorer"),
        ">Appearance" => u.modal.set("appearance"),
        ">Compare models" => {
            u.comparing.update(|v| *v = !*v);
            u.picks.set(vec![]);
            focus()
        }
        ">Toggle history" => u.fresh.update(|v| *v = !*v),
        ">New chat" => send(Cmd::New(0)),
        ">Open file" => open(u, false),
        ">Search project" => {
            u.git_visible.set(false);
            u.right_hidden.set(false);
            u.find.set(true);
            request_animation_frame(|| {
                if let Some(el) = document()
                    .get_element_by_id("grep")
                    .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
                {
                    let _ = el.focus();
                    el.select()
                }
            })
        }
        ">Source control" => {
            if !u.git_visible.get_untracked() {
                git::open(u)
            }
        }
        ">Run tests" => u.modal.set("checks"),
        ">Toggle terminal" => u.space.toggle_terminal(u),
        ">New task" => send(Cmd::New(1)),
        ">Generation settings" => u.modal.set("generation"),
        ">Manage models" => u.modal.set("library"),
        ">Toggle theme" => u.theme(),
        ">Switch to Chat" => u.switch(0),
        path => {
            u.git_visible.set(false);
            send(Cmd::Read(path.to_owned()))
        }
    }
}
pub fn palette(u: Ui) -> impl IntoView {
    let w = u.space;
    let options = Memo::new(move |_| choices(u));
    view! {<h2>{move||if w.query.with(|s|s.starts_with('>')){"Commands"}else{"Quick open"}}</h2><input class="box" id="quick" placeholder="Search files or type > for commands" aria-label="Search files or commands" aria-controls="quick-results" prop:value=w.query.get_untracked()
    on:input=move|e|{w.query.set(event_target_value(&e));w.index.set(0)}
    on:keydown=move |e|{
        let n=options.with_untracked(Vec::len);
        if n==0{return}
        let i=w.index.get_untracked().min(n-1);
        match e.key().as_str(){
            "ArrowDown"=>w.index.set((i+1)%n),
            "ArrowUp"=>w.index.set((i+n-1)%n),
            "Enter"=>{e.prevent_default();select(u,&options.get_untracked()[i]);return}
            _=>return
        }
        e.prevent_default();
        request_animation_frame(||if let Some(el)=document().get_element_by_id("quick-current"){el.scroll_into_view_with_bool(false)});
    }/>
    <div id="quick-results">{move||options.get().into_iter().enumerate().map(|(i,p)|{
        let label=p.trim_start_matches('>').to_owned();
        view!{<button class="row" id=move||if w.index.get()==i{"quick-current"}else{""} on:click=move |_|select(u,&p)><span>{label.clone()}</span></button>}
    }).collect_view()}</div>
    <small aria-live="polite">{move||if options.with(Vec::is_empty){"No matches"}else{"↑ ↓ to navigate · Enter to open · Esc to close"}}</small>}
}
