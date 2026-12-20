use super::*;
use mata_shared::Generation;
fn number<T: std::str::FromStr>(key: &str) -> Result<Option<T>, String> {
    let raw = field(key);
    if raw.is_empty() {
        return Ok(None);
    }
    raw.parse().map(Some).map_err(|_| format!("Check {key}"))
}
fn apply(u: Ui) -> Result<(), String> {
    let g = Generation {
        system: document()
            .get_element_by_id("system")
            .and_then(|x| x.dyn_into::<HtmlTextAreaElement>().ok())
            .map(|x| x.value())
            .unwrap_or_default(),
        temperature: number("temperature")?,
        max_tokens: number("max_tokens")?,
        top_p: number("top_p")?,
        top_k: number("top_k")?,
        seed: number("seed")?,
        repeat_penalty: number("repeat_penalty")?,
        history: number("context")?,
    };
    if !g.valid() {
        return Err("Check the numeric ranges and keep instructions under 8 KiB.".into());
    }
    send(Cmd::Generation(u.thread(), g));
    u.modal.set("");
    Ok(())
}
fn row<T: ToString>(
    id: &'static str,
    label: &'static str,
    value: Option<T>,
    placeholder: &'static str,
) -> impl IntoView + use<T> {
    view! {<label>{label}<input class="box" id=id inputmode="decimal" value=value.map(|v|v.to_string()).unwrap_or_default() placeholder=placeholder/></label>}
}
fn preset(temp: &str, p: &str) {
    for (name, value) in [
        ("temperature", temp),
        ("top_p", p),
        ("top_k", ""),
        ("seed", ""),
        ("repeat_penalty", ""),
    ] {
        if let Some(el) = document()
            .get_element_by_id(name)
            .and_then(|e| e.dyn_into::<HtmlInputElement>().ok())
        {
            el.set_value(value)
        }
    }
}
pub(super) fn panel(u: Ui) -> impl IntoView {
    let g = u.state.with_untracked(|s| s.generation.clone());
    let error = RwSignal::new(String::new());
    let llama = u.state.with_untracked(|s| {
        s.available
            .iter()
            .any(|m| m.request == u.model.get_untracked() && m.provider == "llamacpp")
    });
    view! {<h2>"Generation settings"</h2>
    <p>{if u.mode()==0{"Chat defaults"}else{"Code defaults for Ask and Plan"}} " · Leave values blank for server defaults."</p>
    <label for="system">"System instructions"</label><textarea id="system" class="box" rows="2" prop:value=g.system></textarea>
    <div class="gitbuttons">
    <button on:click=move |_|preset("0.2","0.9")>"Precise"</button>
    <button on:click=move |_|preset("0.9","0.98")>"Creative"</button>
    <button on:click=move |_|preset("","")>"Reset sampling"</button></div>
    <div class="sampling">
    {row("context","Prior turns",g.history,"All · 0–1000")}
    {row("max_tokens","Max output tokens",g.max_tokens,"1–131072")}
    {row("temperature","Temperature",g.temperature,"0–2")}
    {row("top_p","Top P",g.top_p,"0 < P ≤ 1")}
    {row("seed","Seed",g.seed,"Random")}
    {llama.then(||row("top_k","Top K",g.top_k,"0–10000"))}
    {llama.then(||row("repeat_penalty","Repetition penalty",g.repeat_penalty,"0.1–3"))}
    </div>
    <small>"Reasoning presets unavailable. No verified effort levels for this connection. Output limits include any reasoning tokens."</small>
    <p role="alert">{move||error.get()}</p>
    <footer><button on:click=move |_|u.modal.set("")>"Cancel"</button><button class="primary" on:click=move |_|if let Err(message)=apply(u){error.set(message)}>"Save settings"</button></footer>}
}
