use super::*;
use mata_shared::LibraryAction as Op;
fn act(op: Op) {
    send(Cmd::Library(op))
}
pub(super) fn panel(u: Ui) -> impl IntoView {
    view! {<h2>"Manage models"</h2>
    <div class="library">
    <div class="gitbuttons">
    <button class="browse-hub" on:click=move |_|u.modal.set("catalog")>{icon!("search")}{move||if u.state.with(|s|s.catalog.busy){"Catalog · active"}else{"Browse catalog"}}</button>
    <button class="primary" on:click=move |_|act(Op::Browse)>{icon!("plus")}"Import GGUF"</button>
    <button on:click=move |_|act(Op::Scan)>"Scan folder"</button>
    <button class="cache" on:click=move |_|act(Op::Cache)>"Find cached models"</button>
    </div>
    <small>"Files stay in place. Removing a registration leaves the original file intact."</small>
    {move||u.state.with(|s|{
    let lib=&s.library;
    let local=lib.port!=0&&lib.port.to_string()==s.port;
    view!{<p class="library-status" role="status">{(lib.running.is_some()&&!lib.ready).then(||view!{<span class="dots loading"><i></i><i></i><i></i></span>})}{lib.status.clone()}</p>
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
    let size=format!("{} · {} · {} trained context",units(entry.bytes),entry.architecture,entry.context);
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

fn units(size: u64) -> String {
    if size < 1024 * 1024 * 1024 {
        format!("{:.2} MiB", size as f64 / 1048576.)
    } else {
        format!("{:.2} GiB", size as f64 / 1073741824.)
    }
}
fn fit(size: u64) -> String {
    let weights = size as f64 / 1073741824.;
    let note = if weights <= 5.5 {
        "Likely fits 8 GB VRAM at short context"
    } else if weights <= 24. {
        "Try fewer GPU layers or CPU with 32 GB RAM"
    } else {
        "May exceed 32 GB RAM"
    };
    format!("{} · {note}", units(size))
}
pub(super) fn catalog(u: Ui) -> impl IntoView {
    use mata_shared::CatalogAction as A;
    let search = move || send(Cmd::Catalog(A::Search(field("hub-query"))));
    let busy = move || u.state.with(|s| s.catalog.busy);
    let selected = RwSignal::new(String::new());
    view! {
        <h2>"Browse GGUF models"</h2>
        <div class="library hub">
        <p>"Search sends your query to Hugging Face. Downloads use its file servers. No chats or project files are sent."</p>
        <div class="endpoint"><input id="hub-query" placeholder="Model, owner/repo or file URL" aria-label="Hugging Face search" disabled=busy
        on:keydown=move|e|if e.key()=="Enter"&&!e.is_composing(){selected.set(String::new());search()}/>
        <button class="hub-search" disabled=busy on:click=move |_|{selected.set(String::new());search()}>"Search"</button></div>
        <div class="hub-status"><span role="status">{move||u.state.with(|s|s.catalog.status.clone())}</span>
        <button class="hub-cancel" hidden=move||!busy() on:click=move |_|send(Cmd::Catalog(A::Stop))>"Cancel"</button></div>
        {move||u.state.with(|s|{
            let c=&s.catalog;
            (c.total>0).then(||view!{<progress aria-label="Download" max=c.total value=c.bytes></progress><small>{format!("{:.2} / {:.2} MiB",c.bytes as f64/1048576.,c.total as f64/1048576.)}</small>})
        })}
        {move||u.state.with(|s|{
            let c=&s.catalog;
            if c.busy{return ().into_any()}
            let choice=selected.get();
            if let Some(file)=c.files.iter().find(|f|f.digest==choice){
                let hash=choice.clone();
                return view!{<div class="entry"><strong>{file.name.clone()}</strong><p>{c.repo.clone()}</p>
                <small>{format!("{} bytes · license {}",file.size,c.license)}</small>
                <p class="digest">{format!("SHA-256 {}",file.digest)}</p>
                <p>"Save under this Mata profile and register after verification. A partial file may be retained for resume. Review the publisher and license before use."</p>
                <div class="gitbuttons"><button on:click=move |_|selected.set(String::new())>"Back"</button>
                <button class="primary confirm-download" on:click=move |_|{selected.set(String::new());send(Cmd::Catalog(A::Download(hash.clone())))}>"Download or resume"</button></div></div>}.into_any()
            }
            if !c.repo.is_empty(){
                return view!{<h3>{c.repo.clone()}</h3>
                <small>{format!("License {} · context {}",c.license,c.context.map_or_else(||"unknown".into(),|n|n.to_string()))}</small>
                <p>"Estimates allow 2.5 GiB extra on a 3060 Ti for the display, compute and KV cache. Actual use grows with context."</p>
                <div class="hub-results">{c.files.iter().map(|file|{
                    let hash=file.digest.clone();
                    view!{<button class="variant" title=file.name.clone() data-bytes=file.size.to_string() on:click=move |_|selected.set(hash.clone())>
                    <strong>{file.name.clone()}</strong><small>{fit(file.size)}</small></button>}
                }).collect_view()}</div>}.into_any()
            }
            view!{<div class="hub-results">{c.repos.iter().map(|repo|{
                let id=repo.clone();
                view!{<button class="repo-result" on:click=move |_|send(Cmd::Catalog(A::Inspect(id.clone())))>{repo.clone()}</button>}
            }).collect_view()}</div>}.into_any()
        })}
        </div>
        <footer><button class="back-library" on:click=move |_|u.modal.set("library")>{icon!("arrow-left")}"Model library"</button></footer>
    }
}
