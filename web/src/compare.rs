use super::*;
use mata_shared::Selection;
pub(super) fn picker(u: Ui) -> impl IntoView {
    view! {<div class="pick-list" hidden=move||!u.comparing.get()>
    <strong>"Compare local models"</strong>
    <small>{move||u.state.with(|s|if s.available.len()<2{"Connect at least two distinct models. Aliases count once."}else{"Select 2–4 models. Requests run one at a time with the same context."})}</small>
    <div>{move||u.state.with(|s|s.available.iter().map(|item|{
    let id=item.request.clone();let k=id.clone();let selected=id.clone();
    let ready=matches!(item.status.as_str(),"loaded"|"available");
    view!{<label title=item.id.clone()><input type="checkbox" disabled=move||!ready||u.picks.with(|p|p.len()>=4&&!p.contains(&k))
    prop:checked=move||u.picks.with(|v|v.contains(&selected))
    on:change=move |ev|u.picks.update(|p|{p.retain(|v|v!=&id);if event_target_checked(&ev){p.push(id.clone())}})/>{item.label()}<small>{item.quant().to_owned()}</small></label>}
    }).collect_view())}</div>
    </div>}
}
pub(super) fn answers(u: Ui, m: &Message) -> impl IntoView + use<> {
    let id = m.id.parse::<i64>().unwrap_or_default();
    let thread = u.thread();
    let latest = u
        .state
        .with_untracked(|s| s.messages.last().is_some_and(|v| v.id == m.id));
    let busy = u.state.with_untracked(|s| s.busy);
    let resolved = m.choice >= 0;
    view! {<div class="compare-grid" hidden=m.candidates.is_empty()>
    {m.candidates.iter().enumerate().map(|(index,c)|{
    let answer=c.answer.clone();
    let rendered=markdown(&answer);
    let running=matches!(c.status.as_str(),"Running"|"Queued");
    let action=move |choice|send(Cmd::Candidate(thread,id,index,choice));
    let chosen=m.choice==index as i32;
    view!{<section class="candidate" class:selected=chosen>
    <strong title=c.model.clone()>{u.label(&c.model)}</strong>
    <small>{if chosen{"In context".to_owned()}else if c.elapsed>0{format!("{} · {:.1}s",c.status,c.elapsed as f64/1000.)}else{c.status.clone()}}</small>
    <div class="answer" inner_html=rendered></div>
    <div class="choices">
    <button class="plain" title="Copy candidate" disabled=answer.is_empty() on:click=move |_|{let _=window().navigator().clipboard().write_text(&answer);}>{icon!("copy")}</button>
    {(latest&&!resolved).then(||view!{
    <button class="variant-retry" disabled=busy&&!running on:click=move |_|action(if running{Selection::Stop}else{Selection::Retry})>{if running{"Stop"}else{"Retry"}}</button>
    <button class="variant-choose" disabled=busy||c.status!="Complete" on:click=move |_|action(Selection::Choose)>"Continue with this answer"</button>
    })}
    </div></section>}
    }).collect_view()}
    </div>}
}
