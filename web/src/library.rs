use super::*;
use mata_shared::LibraryAction as Op;
fn act(op: Op) {
    send(Cmd::Library(op))
}
pub(super) fn panel(u: Ui) -> impl IntoView {
    view! {<h2>"Manage models"</h2>
    <div class="library">
    <div class="gitbuttons">
    <button class="primary" on:click=move |_|act(Op::Browse)>{icon!("plus")}"Import GGUF"</button>
    <button on:click=move |_|act(Op::Scan)>"Scan folder"</button>
    <button class="cache" on:click=move |_|act(Op::Cache)>"Find cached models"</button>
    </div>
    <small>"Files stay in place. Removing a registration leaves the original file intact."</small>
    {move||u.state.with(|s|{
    let lib=&s.library;
    let local=lib.port!=0&&lib.port.to_string()==s.port;
    view!{<p class="library-status" role="status">{lib.status.clone()}</p>
    <div class="discoveries">
    {lib.found.iter().enumerate().map(|(i,path)|{
    let name=path.rsplit(['/',char::from(92)]).next().unwrap_or_default().to_owned();
    view!{<button class="register" title=path.clone() on:click=move |_|act(Op::Register(i))>{icon!("plus")}<span>{name}</span></button>}
    }).collect_view()}
    </div>
    <h3>"Registered models"</h3>
    {lib.entries.is_empty().then(||view!{<p>"Import a model or look for one in your local caches."</p>})}
    {lib.entries.iter().map(|entry|{
    let id=entry.id;let running=lib.running==Some(id);
    let size=format!("{:.2} GiB · {} · {} trained context",entry.bytes as f64/1073741824.,entry.architecture,entry.context);
    view!{<section class="entry">
    <strong>{entry.name.clone()}</strong><small>{size}</small>
    <details><summary>"Location"</summary><p class="destination">{entry.path.clone()}</p></details>
    <small>{entry.problem.clone()}</small>
    <div class="gitbuttons">
    {if running{view!{
    <button class="primary managed-use" disabled=!lib.ready||local||s.busy on:click=move |_|act(Op::Use)>{if local{"In use"}else{"Use model"}}</button>
    <button class="managed-unload" disabled=s.busy on:click=move |_|act(Op::Unload)>{if lib.ready{"Unload"}else{"Cancel startup"}}</button>
    }.into_any()}else{view!{
    <button class="primary managed-load" disabled=lib.server.is_empty()||lib.running.is_some()||s.busy||!entry.problem.is_empty() on:click=move |_|{
    act(Op::Load(id,field("model-context").parse().unwrap_or_default(),field("gpu-layers").parse().unwrap_or(129)))
    }>"Load"</button>
    <button class="forget" on:click=move |_|act(Op::Forget(id))>"Remove registration"</button>
    }.into_any()}}
    </div>
    </section>}
    }).collect_view()}
    <h3>"Managed llama.cpp"</h3>
    {if lib.server.is_empty(){view!{<p>"Install llama.cpp with WinGet to enable local loading."</p>}.into_any()}else{view!{
    <details><summary>"Runtime and diagnostics"</summary><p class="destination">{lib.server.clone()}</p><pre>{lib.logs.clone()}</pre></details>
    }.into_any()}}
    {lib.running.is_some().then(||view!{<p>{format!("127.0.0.1:{} · {} context · {} GPU layers requested · {} active requests",lib.port,lib.context,lib.layers,usize::from(s.busy&&local))}</p>})}
    <button class="external" disabled=!local||s.busy on:click=move |_|act(Op::External)>{format!("{} 127.0.0.1:{}",if local{"Switch to"}else{"External server"},lib.external)}</button>
    }
    })}
    <div hidden=move||u.state.with(|s|s.library.running.is_some())>
    <div class="sampling"><label>"Context"<input class="box" id="model-context" type="number" value="4096" min="2048" max="32768"/></label>
    <label>"GPU layers"<input class="box" id="gpu-layers" type="number" value="0" min="0" max="128"/></label></div>
    <small>"Use 2048, 4096, 8192, 16384 or 32768 context. Zero GPU layers uses CPU. Allow extra RAM for context. Auto-unload after 15 idle minutes."</small>
    </div>
    </div>
    <footer><button on:click=move |_|u.modal.set("models")>"Server settings"</button><button class="primary done-library" on:click=move |_|u.modal.set("")>"Done"</button></footer>}
}
