use super::*;
use mata_shared::SearchSpec;

pub fn panel(u: Ui) -> impl IntoView {
    let last = u.state.with_untracked(|s| s.search_spec.clone());
    let case = RwSignal::new(last.case_sensitive);
    let word = RwSignal::new(last.word);
    let regex = RwSignal::new(last.regex);
    let include = RwSignal::new(last.include);
    let exclude = RwSignal::new(last.exclude);
    let folder = u.space.folder;
    let all = RwSignal::new(last.workspace);
    let workspace = Memo::new(move |_| {
        all.get() && folder.get().is_empty() && u.state.with(|s| s.roots.len() > 1)
    });
    let search = move |cancel: bool| {
        let spec = (!cancel).then(|| SearchSpec {
            workspace: workspace.get_untracked(),
            query: field("grep"),
            case_sensitive: case.get_untracked(),
            word: word.get_untracked(),
            regex: regex.get_untracked(),
            include: include.get_untracked(),
            exclude: exclude.get_untracked(),
            folder: folder.get_untracked(),
        });
        send(Cmd::Find(u.state.with_untracked(|s| s.epoch), spec));
    };
    view! {<div class="workspace-search" on:keydown=move|e|if e.key()=="Enter"&&e.target().and_then(|v|v.dyn_into::<HtmlInputElement>().ok()).is_some_and(|i|i.id()!="replacement"){e.prevent_default();search(false)}>
    <label class="search">{icon!("search")}<input placeholder="Find text · Enter" aria-label="Find project text" id="grep" prop:value=last.query/></label>
    <div class="match-tools">
    {[(case,"Aa","Match case"),(word,"ab","Whole word"),(regex,".*","Regular expression")].map(|(toggle,label,title)|view!{
        <button title=title aria-label=title aria-pressed=move||toggle.get().to_string() on:click=move |_|toggle.update(|v|*v = !*v)>{label}</button>
    })}
    <button class="search-go" on:click=move |_|search(u.state.with_untracked(|s|s.searching))>{move||if u.state.with(|s|s.searching){"Cancel"}else{"Find"}}</button>
    </div>
    <button class="scope" hidden=move||folder.get().is_empty() title="Remove folder filter" on:click=move |_|folder.set(String::new())>{move||folder.get()}{icon!("x")}</button>
    <label class="all-roots" hidden=move||u.state.with(|s|s.roots.len()<2)||!folder.get().is_empty()><input type="checkbox" prop:checked=move||all.get() on:change=move|e|all.set(event_target_checked(&e))/>"All workspace folders"</label>
    <details class="filters" open=!include.get_untracked().is_empty()||!exclude.get_untracked().is_empty()>
    <summary>"File filters"</summary>
    <input class="box" id="include" aria-label="Include paths" placeholder="Include · *.rs, *.toml" prop:value=move||include.get() on:input=move|e|include.set(event_target_value(&e))/>
    <input class="box" id="exclude" aria-label="Exclude paths" placeholder="Exclude · tests/**" prop:value=move||exclude.get() on:input=move|e|exclude.set(event_target_value(&e))/>
    </details>
    <details class="local-replace">
    <summary>"Replace in project"</summary>
    <label class="search"><input id="replacement" placeholder="Replace with" aria-label="Replace with"/></label>
    <small>"Replacement uses exact text and case across the indexed project. Use one folder and clear regex, word and path filters first."</small>
    <button class="reviewbtn primary" disabled=move||u.state.with(|s|s.busy||s.checking||s.preview.is_some())||!u.space.dirty.get().is_empty()||workspace.get()||regex.get()||word.get()||!include.get().is_empty()||!exclude.get().is_empty()||!folder.get().is_empty() on:click=move |_|send(Cmd::Replace(u.thread(),field("grep"),field("replacement")))>"Preview replacements"</button>
    {move||(!u.space.dirty.get().is_empty()).then_some("Save open edits first.")}
    </details>
    <small role="status" class="search-summary">{move||u.state.with(|s|s.search_result.clone())}</small>
    {move||u.state.with(|s|s.matches.chunk_by(|a,b|a.path==b.path&&a.root==b.root).map(|hits|{
        let name=if hits[0].root.is_empty(){hits[0].path.clone()}else{format!("{}/{}", sessions::folder_label(&hits[0].root,&s.roots),hits[0].path)};
        view!{<details class="hit-group" open><summary title=name.clone()>{name.clone()}</summary>
        {hits.iter().map(|hit|{
            let root=hit.root.clone();let path=hit.path.clone();
            let line=hit.line;
            let snippet=format!("{}:{} ---\n{}",name,line,hit.text);
            view!{<div class="hit-line"><button class="hit" title=hit.text.clone() on:click=move |_|{u.space.only_agent.set(false);if root.is_empty()||u.state.with_untracked(|s|s.root==root){send(Cmd::Jump(path.clone(),line))}else{sessions::workspace(u,mata_shared::WorkspaceAction::Jump(root.clone(),path.clone(),line))}}><strong>{line}</strong><span>{hit.text.clone()}</span></button>
                <button title="Attach match excerpt" on:click=move |_|u.attach(snippet.clone())>{icon!("plus")}</button></div>}
        }).collect_view()}</details>}
    }).collect_view())}</div>}
}
