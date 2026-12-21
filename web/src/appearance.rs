use super::*;
fn pref(key: &str) -> String {
    storage()
        .and_then(|s| s.get_item(key).ok().flatten())
        .unwrap_or_default()
}
fn save(key: &str, value: &str) {
    if let Some(s) = storage() {
        let _ = s.set_item(key, value);
    }
}
fn system() -> bool {
    window()
        .match_media("(prefers-color-scheme: dark)")
        .ok()
        .flatten()
        .is_some_and(|m| m.matches())
}
fn valid(c: &str) -> bool {
    c.starts_with('#') && c.len() == 7 && c[1..].bytes().all(|b| b.is_ascii_hexdigit())
}
#[derive(Copy, Clone)]
pub struct Appearance {
    pub mode: RwSignal<String>,
    pub dark: RwSignal<bool>,
    pub compact: RwSignal<bool>,
    pub still: RwSignal<bool>,
    size: RwSignal<i32>,
    color: RwSignal<String>,
}
impl Appearance {
    pub fn new() -> Self {
        let mode = match pref("theme").as_str() {
            "light" => "light",
            "dark" => "dark",
            _ => "system",
        };
        let c = pref("highlight");
        let a = Self {
            mode: RwSignal::new(mode.into()),
            dark: RwSignal::new(mode == "dark" || mode == "system" && system()),
            compact: RwSignal::new(pref("compact") == "yes"),
            still: RwSignal::new(pref("still") == "yes"),
            size: RwSignal::new(pref("size").parse::<i32>().unwrap_or(16).clamp(14, 22)),
            color: RwSignal::new(if valid(&c) { c } else { String::new() }),
        };
        if let Ok(Some(media)) = window().match_media("(prefers-color-scheme: dark)") {
            let update = Closure::wrap(Box::new(move || {
                if a.mode.get_untracked() == "system" {
                    a.set_theme("system")
                }
            }) as Box<dyn FnMut()>);
            media.set_onchange(Some(update.as_ref().unchecked_ref()));
            update.forget();
        }
        Effect::new(move || {
            save("highlight", &a.color.get());
            save("size", &a.size.get().to_string());
            save("compact", if a.compact.get() { "yes" } else { "no" });
            save("still", if a.still.get() { "yes" } else { "no" });
        });
        a
    }
    pub fn connect(self, previous: Option<mata_shared::DisplaySettings>) {
        if let Some(p) = previous {
            self.set_theme(&p.mode);
            self.compact.set(p.compact);
            self.still.set(p.still);
            self.size.set(p.size.clamp(14, 22));
            self.color.set(if valid(&p.color) {
                p.color
            } else {
                String::new()
            });
        }
        Effect::new(move || {
            send(Cmd::Appearance(mata_shared::DisplaySettings {
                mode: self.mode.get(),
                compact: self.compact.get(),
                still: self.still.get(),
                size: self.size.get(),
                color: self.color.get(),
            }))
        });
    }
    pub fn set_theme(self, mode: &str) {
        self.mode.set(mode.to_string());
        self.dark
            .set(mode == "dark" || mode == "system" && system());
        save("theme", mode);
        request_animation_frame(|| workspace::tool("theme"));
    }
    pub fn css(self) -> String {
        let color = self.color.get();
        let mut rules = format!("--chat-size:{}px;", self.size.get());
        if valid(&color) {
            let n = u32::from_str_radix(&color[1..], 16).unwrap_or_default();
            let linear = |c: u32| {
                let v = f64::from(c & 255) / 255.;
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            let light = 0.2126 * linear(n >> 16) + 0.7152 * linear(n >> 8) + 0.0722 * linear(n);
            let ink = if light > 0.179 { "#000" } else { "#fff" };
            let mix = if self.dark.get() && light < 0.38 || !self.dark.get() && light > 0.15 {
                36
            } else {
                90
            };
            rules.push_str(&format!("--highlight:{color};--accent:color-mix(in srgb,{color} {mix}%,var(--ink));--contrast:{ink};--soft:color-mix(in srgb,{color} 12%,var(--paper));--active:color-mix(in srgb,{color} 18%,var(--side));"));
        }
        rules
    }
}
const COLORS: [(&str, &str); 8] = [
    ("Neutral", ""),
    ("Blue", "#287af8"),
    ("Indigo", "#6366f1"),
    ("Violet", "#9345e9"),
    ("Rose", "#e64c79"),
    ("Orange", "#ec7a24"),
    ("Mint", "#54c79f"),
    ("Teal", "#13958b"),
];
pub fn panel(u: Ui) -> impl IntoView {
    let a = u.appearance;
    view! {<h2>"Appearance"</h2>
    <div class="appearance">
    <label>"Theme"</label><div class="modes">
    {["System","Light","Dark"].map(|name|view!{<button class:active=move||a.mode.get()==name.to_lowercase() on:click=move |_|a.set_theme(&name.to_lowercase())>{name}</button>})}</div>
    <label for="size">{move||format!("Conversation text · {} px",a.size.get())}</label>
    <input type="range" id="size" min="14" max="22" prop:value=move||a.size.get().to_string() on:input=move|e|a.size.set(event_target_value(&e).parse().unwrap_or(16))/>
    <label><input type="checkbox" id="compact" prop:checked=move||a.compact.get() on:change=move|e|a.compact.set(event_target_checked(&e))/>" Compact interface"</label>
    <label><input type="checkbox" id="still" prop:checked=move||a.still.get() on:change=move|e|a.still.set(event_target_checked(&e))/>" Reduce motion"</label>
    <label>"Highlight color"</label>
    <div class="swatches">
    {COLORS.map(|(name,color)|view!{<button title=name aria-label=name aria-pressed=move||(a.color.get()==color).to_string() style:background=if color.is_empty(){"var(--ink)"}else{color} on:click=move |_|a.color.set(color.into())></button>})}
    <input aria-label="Custom highlight" type="color" prop:value=move||if a.color.get().is_empty(){"#707070".to_string()}else{a.color.get()} on:input=move|e|a.color.set(event_target_value(&e))/>
    </div>
    <input class="box" id="hex" aria-label="Custom hex color" maxlength="7" placeholder="#RRGGBB" prop:value=move||a.color.get() on:input=move|e|{let c=event_target_value(&e);if valid(&c){a.color.set(c)}}/>
    </div>
    <footer><button on:click=move |_|{a.set_theme("system");a.color.set(String::new());a.size.set(16);a.compact.set(false);a.still.set(false)}>"Reset"</button>
    <button class="about" on:click=move |_|u.modal.set("about")>"About"</button>
    <button on:click=move |_|u.modal.set("models")>"Models"</button>
    <button class="primary" on:click=move |_|u.modal.set("")>"Done"</button></footer>}
}

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch,js_name=mataNotices)]
    async fn read_notices() -> Result<JsValue, JsValue>;
}
pub fn about(u: Ui) -> impl IntoView {
    view! {<h2>"About Mata"</h2><p>{concat!("Version ",env!("CARGO_PKG_VERSION"))}</p>
    <p>"Chat and Code share your local inference runtime. Projects, conversations and preferences are stored on this device."</p>
    <button class="licenses" on:click=move |_|u.modal.set("licenses")>{icon!("list-checks")}"Open-source licenses"</button>
    <footer><button on:click=move |_|u.modal.set("appearance")>"Back to settings"</button>
    <button class="primary" on:click=move |_|u.modal.set("")>"Done"</button></footer>}
}
pub fn licenses(u: Ui) -> impl IntoView {
    let body = RwSignal::new("Loading bundled notices…".to_string());
    wasm_bindgen_futures::spawn_local(async move {
        let text = read_notices()
            .await
            .ok()
            .and_then(|s| s.as_string())
            .unwrap_or_else(|| {
                "Mata couldn't load the local notices. Check the application installation.".into()
            });
        let _ = body.try_set(text);
    });
    view! {<h2>"Open-source licenses"</h2>
    <textarea readonly class="license-text" aria-label="Third-party notices" prop:value=move||body.get()></textarea>
    <footer><button on:click=move |_|u.modal.set("about")>"Back to About"</button>
    <button class="primary" on:click=move |_|u.modal.set("")>"Done"</button></footer>}
}
