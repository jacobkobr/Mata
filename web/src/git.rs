use super::*;
use mata_shared::{GitAction as Git, Repository};

pub(super) fn open(u: Ui) {
    if u.git_visible.get_untracked() {
        u.git_visible.set(false);
        u.right_hidden.set(true);
        return;
    }
    u.collapsed.set(false);
    u.right_hidden.set(false);
    u.git_visible.set(true);
    u.git_decision.set(None);
    if u.state
        .with_untracked(|s| s.repo.as_ref().is_some_and(|r| r.title.is_empty()))
        && !u.git_busy.get_untracked()
    {
        run(u, Git::Refresh)
    }
}
fn run(u: Ui, action: Git) {
    u.space.only_agent.set(false);
    if matches!(
        action,
        Git::Worktree(_) | Git::Switch(_) | Git::Pull | Git::Branch(_)
    ) && !u.space.dirty.with_untracked(|p| p.is_empty())
    {
        u.git_status
            .set("Save or discard edits before switching.".into());
        u.git_decision.set(None);
        return;
    }

    if u.git_busy.get_untracked() {
        return;
    }
    u.git_busy.set(true);
    u.git_decision.set(None);
    u.git_status.set("Waiting for Git…".into());
    send(Cmd::Git(u.thread(), action))
}
fn confirm(u: Ui, description: String, action: Git) {
    u.git_decision.set(Some((description, action)));
    request_animation_frame(|| {
        if let Some(el) = document().get_element_by_id("git-confirm") {
            el.scroll_into_view()
        }
    });
}
fn decision(u: Ui) -> impl IntoView {
    view! {{move||u.git_decision.get().map(|(description,action)|view!{
    <div class="decision" id="git-confirm"><strong>"Confirm Git operation"</strong><p class="destination">{description}</p>
    <div class="gitbuttons"><button class="git-cancel" on:click=move |_|u.git_decision.set(None)>"Cancel"</button>
    <button class="primary git-confirm" on:click=move |_|run(u,action.clone())>"Continue"</button></div></div>})}}
}
fn trust(u: Ui) -> impl IntoView {
    view! {<div class="trust">
    <p>{move||format!("Git can run configured hooks, filters and credential helpers. Only enable it if you trust {}.",u.state.with(|s|s.project.clone().unwrap_or_default()))}</p>
    {move||u.git_status.get().contains("root of a Git repository").then(||view!{<button class="primary git-init" on:click=move |_|{
        let root=u.state.with_untracked(|s|s.root.clone());
        confirm(u,format!("Initialize a new Git repository in {root}? This creates .git without staging any files."),Git::Initialize)
    }>"Initialize repository"</button>})}
    <button class="primary git-connect" on:click=move |_|run(u,Git::Refresh)>"Trust and open"</button></div>}
}
fn list(u: Ui, r: &Repository) -> impl IntoView + use<> {
    [("Staged",0),("Working tree",1),("Untracked",2)].into_iter().map(|(label,col)|{
 let entries=r.entries.iter().filter(|(flags,_)|if col==2{flags=="??"}else{flags!="??"&&flags.as_bytes()[col]!=b' '}).collect::<Vec<_>>();
 let count=entries.len();
 let paths=entries.iter().map(|(_,p)|p.clone()).collect::<Vec<_>>();
 let chosen=RwSignal::new(Vec::<String>::new());
 view!{<details class="gitgroup" open><summary>{format!("{label} · {count}")}</summary>
 {(count>0).then(||view!{<button class="review-group" on:click=move |_|{
    let selected=chosen.get_untracked();
    run(u,Git::Group(if selected.is_empty(){paths.clone()}else{selected},col==0))
 }>{move||if chosen.with(Vec::is_empty){"Review group".to_owned()}else{format!("Review {} selected",chosen.with(Vec::len))}}</button>})}
 {entries.into_iter().map(|(flags,path)|{
 let path=path.clone();let target=path.clone();let name=path.clone();
 view!{<div class="git-item"><input type="checkbox" aria-label=format!("Select {name}") on:change=move|e|{
    chosen.update(|v|{v.retain(|p|p!=&name);if event_target_checked(&e){v.push(name.clone())}})
 }/><button class="gitrow" class:selected=r.path==path&&r.staged==(col==0) title=path.clone() on:click=move |_|run(u,Git::Inspect(target.clone(),col==0))>
 <b>{if col==2{'?'}else{flags.as_bytes()[col] as char}}</b><span>{path.clone()}</span></button></div>}
 }).collect_view()}</details>}
 }).collect_view()
}
fn patch(text: &str) -> impl IntoView + use<> {
    view! {<pre class="gitpatch">{text.lines().map(|s|view!{<div class:added=s.starts_with('+') class:removed=s.starts_with('-')>{s.to_string()}"\n"</div>}).collect_view()}</pre>}
}
fn detail(u: Ui, r: &Repository) -> impl IntoView + use<> {
    let staged = r.staged;
    let path = r.path.clone();
    let branch = r.branch.clone();
    let label = if staged { "Unstage" } else { "Stage" };
    let multiple = r.hunks.len() > 1
        && !r
            .patch
            .lines()
            .take_while(|l| !l.starts_with("@@ "))
            .any(|l| l.contains(" mode "));
    let key = format!("commit-{}", u.thread().0);
    let suggested = r
        .entries
        .iter()
        .find(|(s, _)| !s.starts_with([' ', '?']))
        .map(|(_, p)| format!("Update {p}"))
        .unwrap_or_default();
    view! {
       <div class="gitdetail">
       <div class="filebar"><strong>{r.title.clone()}</strong><div class="grow"></div>
    <button title="Close Git details" on:click=move |_|run(u,Git::Refresh)>{icon!("x")}</button></div>
       {if multiple{r.hunks.iter().enumerate().map(|(i,s)|view!{<button class="stage-hunk" on:click=move |_|run(u,Git::Index(Some(i)))>{format!("{label} hunk {}",i+1)}</button>{patch(s)}}).collect_view().into_any()}else{patch(&r.patch).into_any()}}
       {(!r.group.is_empty()).then(||view!{<button class="primary apply-group" on:click=move |_|run(u,Git::ApplyGroup)>{format!("{label} {} reviewed files",r.group.len())}</button>})}
       {(!r.path.is_empty()).then(||view!{<div class="gitbuttons"><button class="stage-file primary" on:click=move |_|run(u,Git::Index(None))>{format!("{label} file")}</button><button on:click=move |_|run(u,Git::Log(path.clone()))>"File history"</button></div>})}
       {r.review.then(||view!{<label for="commit-msg">"Commit message"</label><input class="box" id="commit-msg" value=storage().and_then(|s|s.get_item(&key).ok().flatten()).unwrap_or(suggested) on:input=move|e|{
        if let Some(s)=storage(){let _=s.set_item(&format!("commit-{}",u.thread().0),&event_target_value(&e));}
       }/>
       <button class="git-commit primary" on:click=move |_|{let msg=field("commit-msg");confirm(u,format!("Commit all reviewed staged changes on {branch} with the message “{msg}”. Unstaged edits stay on disk."),Git::Commit(msg))}>"Commit staged changes"</button>})}
       {r.log.iter().map(|(id,title)|{let sha=id.clone();view!{<button class="gitrow history-row" on:click=move |_|run(u,Git::Show(sha.clone()))><b>{id.chars().take(8).collect::<String>()}</b><span>{title.clone()}</span></button>}}).collect_view()}
       </div>}
}
fn branches(u: Ui, r: &Repository) -> impl IntoView + use<> {
    let branch = r.branch.clone();
    let remote = r.remote.clone();
    let push = r.destination.clone();
    let fetch = remote.clone();
    let filter = RwSignal::new(String::new());
    let source = branch.clone();
    let local = branch.clone();
    let upstream = if r.upstream.is_empty() {
        "No upstream".to_string()
    } else {
        r.upstream.clone()
    };
    let no_origin = r.remote.is_empty() || branch.is_empty();
    view! {
    <div class="gitbranches">
    <strong>{upstream}</strong>
    <p class="destination">{if remote.is_empty(){"No usable origin. Configure Git outside Mata.".into()}else{format!("origin · {remote}")}}</p>
    <div class="gitbuttons">
    <button class="git-fetch" disabled=no_origin on:click=move |_|confirm(u,format!("Fetch from {fetch} and update origin tracking references."),Git::Fetch)>"Fetch"</button>
    <button class="git-pull" disabled=no_origin on:click=move |_|confirm(u,format!("Fast-forward {local} from {remote}. This updates the working files and requires a clean tree."),Git::Pull) title="Fast-forward only">"Pull"</button>
    <button class="git-push" disabled=no_origin||push.is_empty() on:click=move |_|confirm(u,format!("Publish {source} to {push}, branch {source}, and set the upstream. This sends committed history."),Git::Push)>"Push"</button></div>
    <h4>"Local branches"</h4>
    <input class="box" aria-label="Find branch" placeholder="Find branch" on:input=move |e|filter.set(event_target_value(&e).to_lowercase())/>
    {r.branches.iter().map(|s|{let target=s.clone();let name=s.to_lowercase();view!{<button hidden=move||!name.contains(&filter.get()) disabled=s==&r.branch class="gitrow git-switch" on:click=move |_|confirm(u,format!("Switch to {target}. Git updates tracked files and stops if changes would be overwritten."),Git::Switch(target.clone()))>{s.clone()}</button>}}).collect_view()}
    <input class="box" id="branch-name" aria-label="Branch name" placeholder="New branch name"/>
    <button class="git-create" on:click=move |_|{let name=field("branch-name");confirm(u,format!("Create and switch to {name} at the current commit, keeping local edits."),Git::Branch(name))}>"Create branch"</button>
    <h4>"Worktrees"</h4>
    {r.worktrees.iter().map(|w|{let root=w.clone();view!{<button class="worktree destination" on:click=move |_|confirm(u,format!("Open the worktree at {root} in Code?"),Git::Worktree(root.clone()))>{w.clone()}</button>}}).collect_view()}
    </div>}
}

pub(super) fn pane(u: Ui) -> impl IntoView {
    view! { {move||if u.git_visible.get()&&u.state.with(|s|s.mode==1)&&!u.right_hidden.get(){
    u.state.with(|s|s.repo.as_ref().filter(|r|!r.title.is_empty()).map(|r|detail(u,r)))
    }else{None}} }
}
pub(super) fn panel(u: Ui) -> impl IntoView {
    view! {<section class="source" aria-label="Source control">
    <div class="source-head"><strong>"Source control"</strong><div class="grow"></div>
    <button title="Collapse source control" class="plain" on:click=move |_|open(u)>{icon!("chevron-right")}</button>
    </div>
    <div class="gitnotice" role="status" class:quiet=move||u.git_status.get()=="Git updated">{move||u.git_status.get()}</div>
    {decision(u)}
    <div class="gitbody" inert=move||u.git_busy.get()||u.git_decision.with(|d|d.is_some())>
    {move||if let Some(r)=u.state.with(|s|s.repo.clone()){
    let staged=r.entries.iter().any(|(f,_)|!f.starts_with([' ','?']));
    view!{
    <div class="gitbuttons">
    <strong class="branch">{icon!("git-branch")}{if r.branch.is_empty(){"Detached HEAD".into()}else{r.branch.clone()}}</strong>
    <button class="git-refresh plain" title="Refresh Git" on:click=move |_|run(u,Git::Refresh)>{icon!("rotate-ccw")}</button>
    <button class="git-log plain" title="Commit history" on:click=move |_|run(u,Git::Log(String::new()))>{icon!("history")}</button>
    </div>
    <button class="primary git-review" disabled=!staged||r.conflicts on:click=move |_|run(u,Git::Review)>"Review staged changes"</button>
    {r.conflicts.then(||view!{<p>"Resolve the merge conflicts in Git, then refresh. Staging and commits are paused."</p>})}
    <div class="gitlist">{list(u,&r)}{r.entries.is_empty().then(||view!{<p>{if u.state.with_untracked(|s|s.preview.is_some()){"Proposed edits are ready for review. Your working tree is clean."}else{"Working tree clean"}}</p>})}</div>
    <details class="gitmore"><summary>"Branches and remotes"</summary>{branches(u,&r)}</details>
    }.into_any()
    }else{trust(u).into_any()}}
    </div>
    </section>}
}
