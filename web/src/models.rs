use super::*;

fn saved(kind: &str, port: &str) -> Vec<String> {
    storage()
        .and_then(|s| s.get_item(&format!("{kind}-{port}")).ok().flatten())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}
fn store_list(kind: &str, port: &str, items: &[String]) {
    if let (Some(store), Ok(json)) = (storage(), serde_json::to_string(items)) {
        let _ = store.set_item(&format!("{kind}-{port}"), &json);
    }
}
fn choose(u: Ui, request: String) {
    let p = field("port");
    let p = p.trim().to_string();
    if request.trim().is_empty() {
        return;
    }
    if !request.starts_with("mata-managed-") {
        if let Some(store) = storage() {
            let _ = store.set_item(&format!("model-{p}-{}", u.mode()), &request);
        }
        let mut recent = saved("recent", &p);
        recent.retain(|s| s != &request);
        recent.insert(0, request.clone());
        recent.truncate(6);
        store_list("recent", &p, &recent);
    }
    u.model.set(request);
    if p != u.port.get_untracked() {
        u.port.set(p.clone());
        send(Cmd::Test(p))
    }
    u.modal.set("");
    focus()
}
pub fn panel(u: Ui) -> impl IntoView {
    let query = RwSignal::new(String::new());
    let refresh = RwSignal::new(0usize);
    let selected = RwSignal::new(0usize);
    let results = Memo::new(move |_| {
        refresh.track();
        let q = query.get().to_lowercase();
        u.state.with(|s| {
            let fav = saved("favorites", &s.port);
            let recent = saved("recent", &s.port);
            let mut choices = s
                .available
                .iter()
                .filter(|m| {
                    format!("{} {} {} {}", m.id, m.request, m.provider, m.label())
                        .to_lowercase()
                        .contains(&q)
                })
                .map(|m| {
                    let group = if fav.contains(&m.request) {
                        0
                    } else if recent.contains(&m.request) {
                        1
                    } else if m.status == "loaded" {
                        2
                    } else {
                        3
                    };
                    let label = if m.request.starts_with("mata-managed-") {
                        u.label(&m.request)
                    } else {
                        m.label()
                    };
                    (
                        group,
                        m.request.clone(),
                        label,
                        m.quant().to_owned(),
                        m.status.clone(),
                        format!(
                            "{} · {}{}",
                            m.provider,
                            m.id,
                            m.context
                                .map_or(String::new(), |n| format!(" · {n} context"))
                        ),
                    )
                })
                .collect::<Vec<_>>();
            choices
                .sort_by_key(|(g, id, ..)| (*g, recent.iter().position(|x| x == id).unwrap_or(9)));
            choices
        })
    });
    request_animation_frame(|| {
        if let Some(el) = document()
            .get_element_by_id("filter-models")
            .and_then(|el| el.dyn_into::<HtmlInputElement>().ok())
        {
            let _ = el.focus();
        }
    });
    view! {
    <h2>"Local inference"</h2>
    <p>"Connect to llama.cpp or another OpenAI-compatible service on this computer."</p>
    <label for="port">"Endpoint"</label><div class="endpoint"><span>"http://127.0.0.1:"</span><input id="port" aria-label="Port" value=u.port.get_untracked()/>
    <span>"/v1"</span>
    <button on:click=move |_|{let p=field("port");u.port.set(p.clone());send(Cmd::Test(p))}>"Test"</button></div>
    <div class="picker-head"><strong>{if u.mode()==1{"Code model"}else{"Chat model"}}</strong>
    <button class="manage" on:click=move |_|u.modal.set("library")>{icon!("sliders-horizontal")}"Manage models"</button></div>
    <input class="box" id="filter-models" placeholder="Search models or providers" aria-label="Search models" on:input=move|e|{query.set(event_target_value(&e));selected.set(0)}
    on:keydown=move |e|{
        let n=results.with_untracked(Vec::len);
        if n==0||e.is_composing(){return}
        let i=selected.get_untracked().min(n-1);
        match e.key().as_str(){
            "ArrowDown"=>selected.set((i+1)%n),
            "ArrowUp"=>selected.set((i+n-1)%n),
            "Enter"=>{e.prevent_default();if field("port")==u.state.with_untracked(|s|s.port.clone()){choose(u,results.get_untracked()[i].1.clone())}return}
            _=>return
        }
        e.prevent_default();
        request_animation_frame(||if let Some(el)=document().get_element_by_id("current-model"){el.scroll_into_view_with_bool(false)});
    }/>
    <div class="models-list">{move||{
        let mut previous=10;
        results.get().into_iter().enumerate().map(|(index,(group,id,label,quant,status,details))|{
            let heading=if group!=previous{Some(["Favorites","Recent","Loaded","Discovered"][group])}else{None};
            previous=group;
            let current=id.clone();
            let mark=id.clone();
            let fixed=id.starts_with("mata-managed-");
            let title=if group==0{"Remove favorite"}else{"Add favorite"};
            view!{
            {heading.map(|s|view!{<div class="section">{s}</div>})}
            <div class="model-item" id=move||if selected.get()==index{"current-model"}else{""}>
            <button class="provider-model" title=id.clone() class:chosen=move||u.model.get()==current on:click=move |_|{
                if field("port")!=u.state.with_untracked(|s|s.port.clone()){send(Cmd::Test(field("port")))}else{choose(u,id.clone())}
            }>
            <strong>{label}</strong><b>{quant}</b><span>{status}</span>
            <small>{details}</small>
            </button>
            <button class="star" hidden=fixed title=title aria-label=title on:click=move |_|{
                let port=u.state.with_untracked(|s|s.port.clone());
                let mut fav=saved("favorites",&port);
                if fav.contains(&mark){fav.retain(|s|s!=&mark)}else{fav.push(mark.clone())}
                store_list("favorites",&port,&fav);
                refresh.update(|n|*n+=1);
            }>{if group==0{"★"}else{"☆"}}</button>
            </div>}
        }).collect_view()
    }}</div>
    {move||results.with(Vec::is_empty).then(||view!{<p>"No matching models. Check your connection or enter a request ID."</p>})}
    <details class="manual-model"><summary>"Request ID"</summary><input class="box" id="model" aria-label="Request ID" prop:value=move||u.model.get()/></details>
    <p>{move||u.state.with(|s|s.status.clone())}</p>
    <small>"Mata sends completed history unless you choose Fresh. Your local service controls any onward connections."</small>
    <footer><button on:click=move |_|send(Cmd::Import)>"Import chats"</button><button class="primary" on:click=move |_|choose(u,field("model"))>"Done"</button></footer>
    }
}
