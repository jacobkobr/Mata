use leptos::{prelude::*,ev};
use mata_shared::{Command as Cmd,Thread,View as Snapshot,Message};
use wasm_bindgen::{prelude::*,JsCast};
use web_sys::{HtmlTextAreaElement,HtmlInputElement};
use pulldown_cmark::{Parser,Event,Tag,TagEnd,Options,html};

#[wasm_bindgen]
extern "C"{
 #[wasm_bindgen(js_name=mataConnect)] fn connect(cb:&Closure<dyn FnMut(String)>);
 #[wasm_bindgen(js_name=mataDispatch)] fn dispatch(value:&str);
}
fn send(cmd:Cmd){if let Ok(value)=serde_json::to_string(&cmd){dispatch(&value)}}
macro_rules! icon{($n:literal)=>{view!{<span aria-hidden="true" class="icon" inner_html=include_str!(concat!("../icons/",$n,".svg"))></span>}}}
fn storage()->Option<web_sys::Storage>{window().local_storage().ok().flatten()}
fn field(id:&str)->String{document().get_element_by_id(id).and_then(|x|x.dyn_into::<HtmlInputElement>().ok()).map(|x|x.value()).unwrap_or_default()}
fn composer()->Option<HtmlTextAreaElement>{document().get_element_by_id("draft")?.dyn_into().ok()}
fn focus(){if let Some(el)=composer(){let _=el.focus();}}
fn markdown(content:&str)->String{
 let mut out=String::new();
 // No raw HTML, clickable model URLs, external image loads or generated attributes.
 let events=Parser::new_ext(content,Options::ENABLE_TABLES|Options::ENABLE_STRIKETHROUGH).filter_map(|ev|match ev{
 Event::Html(t)|Event::InlineHtml(t)=>Some(Event::Text(t)),
 Event::Start(Tag::Link{..}|Tag::Image{..})|Event::End(TagEnd::Link|TagEnd::Image)=>None,
 e=>Some(e)
 });
 html::push_html(&mut out,events);out
}
#[derive(Copy,Clone)]
struct Ui{
 state:RwSignal<Snapshot>,draft:RwSignal<String>,model:RwSignal<String>,port:RwSignal<String>,modal:RwSignal<&'static str>,dark:RwSignal<bool>,collapsed:RwSignal<bool>,remember:RwSignal<[Thread;2]>,file_filter:RwSignal<String>,search:RwSignal<String>,notice:RwSignal<String>,files:RwSignal<bool>,fresh:RwSignal<bool>
}
impl Ui{
 fn thread(self)->Thread{self.state.with_untracked(|s|s.thread)}
 fn mode(self)->i32{self.state.with_untracked(|s|s.mode)}
 fn set_draft(self,s:String){
 self.draft.set(s.clone());send(Cmd::Draft(self.thread(),s));
 request_animation_frame(focus);
 }
 fn switch(self,m:i32){self.modal.set("");self.files.set(false);send(Cmd::Open(m,self.remember.get_untracked()[m as usize]))}
 fn submit(self){
 if self.state.with_untracked(|s|s.busy){send(Cmd::Stop);return}
 let s=self.draft.get_untracked();if s.trim().is_empty(){focus();return}
 send(Cmd::Send(self.thread(),self.port.get_untracked(),self.model.get_untracked(),s,self.fresh.get_untracked()))
 }
 fn retry(self){send(Cmd::Retry(self.thread(),self.port.get_untracked(),self.model.get_untracked()))}
 fn theme(self){self.dark.update(|v|*v=!*v);if let Some(s)=storage(){let _=s.set_item("theme",if self.dark.get_untracked(){"dark"}else{"light"});}}
 fn receive(self,line:String){
 let mut next=match serde_json::from_str::<Result<Snapshot,String>>(&line){
 Ok(Ok(s))=>s,Ok(Err(e))=>{self.notice.set(e);return},_=>{self.notice.set("Invalid desktop event".into());return}
 };
 let first=self.thread().0==0;
 let last=self.state.with_untracked(|s|s.busy);
 if first{self.port.set(next.port.clone());self.model.set(next.models.first().cloned().unwrap_or_default());}
 if next.connected&&last&&!next.busy&&!next.models.contains(&self.model.get_untracked())&&let Some(name)=next.models.first(){self.model.set(name.clone())}
 if next.restore{
 self.remember.update(|v|v[next.mode as usize]=next.thread);
 self.search.set(String::new());self.draft.set(next.draft.clone());self.fresh.set(false);
 self.modal.set("");request_animation_frame(focus);
 }
 if next.accepted.as_ref().is_some_and(|s|*s==self.draft.get_untracked()){self.draft.set(String::new());self.fresh.set(false);request_animation_frame(focus);}
 if let Some(text)=next.attachment.take(){self.set_draft(format!("{}\n\n{}",self.draft.get_untracked(),text).trim_start().to_owned());}
 if next.import_notice.is_some(){self.modal.set("import")}
 if next.preview.is_some()&&self.state.with_untracked(|s|s.preview.is_none())&&next.mode==1{self.modal.set("review")}
 if self.state.with_untracked(|s|s.status!=next.status){
 self.notice.set(if matches!(next.status.as_str(),"Local only"|"Complete"|"Stopped"|"Connected to local server"|"Read only")||next.busy{String::new()}else{next.status.clone()});
 }
 let autoscroll=next.restore||document().get_element_by_id("scroll").is_some_and(|e|e.scroll_height()-e.client_height()-e.scroll_top()<100);
 self.state.set(next);
 if autoscroll{request_animation_frame(||if let Some(e)=document().get_element_by_id("scroll"){e.set_scroll_top(e.scroll_height())});}
 if first{send(Cmd::Test(self.port.get_untracked()))}
 }
}
fn main(){
 console_error_panic_hook::set_once();
 mount_to_body(app);
}
fn app()->impl IntoView{
 let u=Ui{state:RwSignal::new(Snapshot::default()),draft:RwSignal::new(String::new()),model:RwSignal::new(String::new()),port:RwSignal::new(String::new()),modal:RwSignal::new(""),dark:RwSignal::new(storage().and_then(|s|s.get_item("theme").ok().flatten()).as_deref()==Some("dark")),collapsed:RwSignal::new(false),remember:RwSignal::new([Thread(0);2]),file_filter:RwSignal::new(String::new()),search:RwSignal::new(String::new()),notice:RwSignal::new(String::new()),files:RwSignal::new(false),fresh:RwSignal::new(false)};
 let cb=Closure::wrap(Box::new(move|s:String|u.receive(s)) as Box<dyn FnMut(String)>);connect(&cb);cb.forget();
 let _keys=window_event_listener(ev::keydown,move|e|{
 if e.key()=="Escape"{u.modal.set("");focus()}
 if e.ctrl_key()||e.meta_key(){match e.key().as_str(){
 "Tab"=>{e.prevent_default();u.switch(1-u.mode())},
 "k"=>{e.prevent_default();u.collapsed.set(false);request_animation_frame(||if let Some(s)=document().get_element_by_id("search").and_then(|e|e.dyn_into::<HtmlInputElement>().ok()){let _=s.focus();s.select();})},
 "n"=>{e.prevent_default();send(Cmd::New(u.mode()))},_=>()
 }}
 });
 let code=Memo::new(move|_|u.state.with(|s|s.mode==1));
 let empty=Memo::new(move|_|u.state.with(|s|s.messages.is_empty()));
 view!{
 <div class="app" class:dark=move||u.dark.get() class:fold=move||u.collapsed.get() class:code=move||code.get() class:empty=move||empty.get() class:withfile=move||code.get()&&u.state.with(|s|s.file.is_some())>
 {sidebar(u)}
 <main>
 <header>
 <button class="plain" title="Toggle sidebar" on:click=move |_|u.collapsed.update(|v|*v=!*v)>{icon!("panel-left")}</button>
 {move||u.state.with(|s|s.origin.is_some()).then(||view!{<button class="plain" title="Back to source" on:click=move |_|send(Cmd::Back)>{icon!("arrow-left")}</button>})}
 <div class="title">{move||u.state.with(|s|if s.title=="Untitled"{if s.mode==1{"New task".into()}else{"New chat".into()}}else{s.title.clone()})}</div>
 <button class="plain" title="Session options" on:click=move |_|u.modal.set("session")>{icon!("ellipsis")}</button>
 <div class="grow"></div>
 <button class="tag" on:click=move |_|u.modal.set("models")><i class:on=move||u.state.with(|s|s.connected)></i>{move||if u.state.with(|s|s.connected){"Local"}else{"Check connection"}}</button>
 <button title="Toggle theme" class="plain" on:click=move |_|u.theme()>{move||if u.dark.get(){icon!("sun").into_any()}else{icon!("moon").into_any()}}</button>
 </header>
 <div class="workspace">
 {editor(u)}
 <section class="chat">
 <div id="scroll">
 <div class="timeline">
 {move||u.state.with(|s|s.messages.iter().map(|m|turn(u,m)).collect_view())}
 </div>
 </div>
 <div class="compose-wrap">
 <div class="intro">
 <div class="mark" inner_html=include_str!("../mark.svg")></div>
 <h1>{move||if code.get(){"What are we building?"}else{"How can I help?"}}</h1>
 </div>
 {composer_view(u)}
 </div>
 </section>
 </div>
 </main>
 {dialogs(u)}
 </div>
 }
}
fn sidebar(u:Ui)->impl IntoView{
 let code=move||u.state.with(|s|s.mode==1);
 view!{
 <aside>
 <div class="modes">
 <button class:active=move||!code() on:click=move |_|u.switch(0)>{icon!("message-circle")}"Chat"</button>
 <button class:active=code on:click=move |_|u.switch(1)>{icon!("square-terminal")}"Code"{move||u.state.with(|s|s.running.is_some()||s.preview.is_some()).then(||view!{<i class="on"></i>})}</button>
 </div>
 <button class="new" on:click=move |_|send(Cmd::New(u.mode()))>{icon!("square-pen")}{move||if code(){"New task"}else{"New chat"}}<span class="grow"></span><kbd>"Ctrl N"</kbd></button>
 <label class="search">{icon!("search")}<input id="search" placeholder="Search" prop:value=move||u.search.get() on:input=move|e|{let s=event_target_value(&e);u.search.set(s.clone());send(Cmd::Search(s))}/><kbd>"Ctrl K"</kbd></label>
 <div class="projects">
 <button class="new" on:click=move |_|{u.files.set(true);send(Cmd::Folder)}>{icon!("folder-open")}"Open folder"</button>
 {move||u.state.with(|s|s.project.clone()).map(|name|view!{<button class="project" on:click=move |_|u.files.update(|v|*v=!*v)>{icon!("folder")}{name}</button>})}
 </div>
 <div class="section">{move||if u.files.get()&&code(){"Project files"}else if code(){"Tasks"}else{"Recent"}}</div>
 <nav>
 {move||if u.files.get()&&code()&&u.state.with(|s|s.project.is_some()){view!{
 <input class="box" placeholder="Filter files" prop:value=move||u.file_filter.get() on:input=move|e|u.file_filter.set(event_target_value(&e))/>
 <small>"Read only · up to 2,000 files"</small>
 {move||{let q=u.file_filter.get().to_lowercase();u.state.with(|s|s.files.iter().filter(|p|p.to_lowercase().contains(&q)).map(|p|{let path=p.clone();view!{<button class="row" title=p.clone() on:click=move |_|send(Cmd::Read(path.clone()))>{icon!("file-code")}<span>{p.clone()}</span></button>}}).collect_view())}}
 }.into_any()}else{
 u.state.with(|s|{let mode=s.mode;let current=s.thread;
 view!{<div>{s.list.iter().map(|(id,title)|{let t=*id;let text=if title=="Untitled"{if mode==0{"New chat"}else{"New task"}}else{title};
 view!{<button class="row" class:selected=t==current on:click=move |_|send(Cmd::Open(mode,t))>{icon!("message-square")}<span>{text.to_owned()}</span></button>}
 }).collect_view()}{s.list.is_empty().then(||view!{<small>"No results"</small>})}</div>}.into_any()})
 }}
 </nav>
 <button class="settings" on:click=move |_|u.modal.set("models")><div class="brand">"M"</div><div><strong>"Mata"</strong><small>{move||u.model.get()}</small></div><div class="grow"></div>{icon!("settings-2")}</button>
 </aside>
 }
}
fn editor(u:Ui)->impl IntoView{
 view!{
 <section class="editor">
 <div class="filebar">{icon!("file-code")}<span>{move||u.state.with(|s|s.file.as_ref().map(|f|f.0.clone()))}</span>
 <button title="Include file in task" on:click=move |_|if let Some((path,text))=u.state.with_untracked(|s|s.file.clone()){u.set_draft(format!("{}\n\n--- {path} ---\n{text}",u.draft.get_untracked()))}>{icon!("plus")}"Include"</button>
 <button title="Close file" on:click=move |_|u.state.update(|s|s.file=None)>{icon!("x")}</button></div>
 <pre>{move||u.state.with(|s|s.file.as_ref().map(|(_,text)|text.lines().enumerate().map(|(i,line)|view!{<div><span>{i+1}</span>{line.to_owned()}</div>}).collect_view()))}</pre>
 </section>
 }
}
fn turn(u:Ui,m:&Message)->impl IntoView + use<>{
 let prompt=m.prompt.clone();let answer=m.answer.clone();let transfer=answer.clone();
 let rendered=markdown(&answer);let pending=m.state=="Running";
 view!{
 <article>
 {m.clean.then(||view!{<small>"New context"</small>})}
 <div class="prompt">{prompt.clone()}</div>
 <div class="actions right"><button title="Edit as new draft" on:click=move |_|u.set_draft(prompt.clone())>{icon!("pencil")}</button></div>
 <div class="byline"><div class="brand">"M"</div>{m.model.clone()}<small>{if m.state=="Complete"{String::new()}else{m.state.clone()}}</small></div>
 <div class="answer" inner_html=rendered></div>
 <div class="actions" hidden=pending>
 <button title="Copy answer" on:click=move |_|{let _=window().navigator().clipboard().write_text(&answer);}>{icon!("copy")}</button>
 <button title="Transfer answer to a new draft" on:click=move |_|{
 let selection=window().get_selection().ok().flatten().and_then(|s|s.to_string().as_string()).unwrap_or_default();
 send(Cmd::Handoff(u.thread(),if selection.trim().is_empty(){transfer.clone()}else{selection}))}>{icon!("arrow-right")}{if u.mode()==0{"To Code"}else{"To Chat"}}</button>
 </div>
 </article>
 }
}

fn composer_view(u:Ui)->impl IntoView{
 let busy=move||u.state.with(|s|s.busy);
 let code=move||u.state.with(|s|s.mode==1);
 let propose=move |_|send(Cmd::Propose(u.thread(),u.port.get_untracked(),u.model.get_untracked(),u.draft.get_untracked()));
 view!{
 {move||(!u.notice.with(|s|s.is_empty())).then(||view!{<div class="notice">{move||u.notice.get()}<button title="Dismiss" on:click=move |_|u.notice.set(String::new())>{icon!("x")}</button></div>})}
 <div class="composer">
 <textarea id="draft" rows="2" placeholder=move||if code(){"Describe a task or ask about your code…"}else{"Message Mata…"}
 prop:value=move||u.draft.get() on:input=move|e|{
 let s=event_target_value(&e);u.draft.set(s.clone());send(Cmd::Draft(u.thread(),s));
 } on:keydown=move|e|{if e.key()=="Enter"&&!e.shift_key()&&!e.is_composing(){e.prevent_default();if !busy(){u.submit()}}}></textarea>
 <div class="tools">
 <button title="Attach text file" on:click=move |_|send(Cmd::Attach)>{icon!("plus")}</button>
 <button class="model" title="Model and connection" on:click=move |_|u.modal.set("models")>{icon!("braces")}<span>{move||u.model.get()}</span>{icon!("chevron-down")}</button>
 <div class="grow"></div>
 <button class="history" title="Exclude earlier messages from this send and follow-ups" class:chosen=move||u.fresh.get() on:click=move |_|u.fresh.update(|v|*v=!*v)>{icon!("history")}{move||if u.fresh.get(){"Fresh"}else{"History"}}</button>
 <button class="submit" title=move||if busy(){"Stop"}else{"Send"} on:click=move |_|u.submit()>{move||if busy(){icon!("square").into_any()}else{icon!("arrow-up").into_any()}}</button>
 </div>
 </div>
 <div class="suggestions">
 <button on:click=move |_|u.set_draft("Help me write ".into())>{icon!("feather")}"Write"</button>
 <button on:click=move |_|u.set_draft("Explain in simple terms: ".into())>{icon!("book-open")}"Explain"</button>
 <button on:click=move |_|u.set_draft("Brainstorm ideas for ".into())>{icon!("lightbulb")}"Brainstorm"</button>
 </div>
 <div class="tasktools">
 <button title="Choose a file and request one change" disabled=busy on:click=propose>{icon!("pencil")}"Propose edit"</button>
 {move||u.state.with(|s|s.preview.is_some()).then(||view!{<button on:click=move |_|u.modal.set("review")>"Review"</button>})}
 {move||u.state.with(|s|s.undo).then(||view!{<button on:click=move |_|u.modal.set("undo")>"Undo"</button>})}
 </div>
 <div class="foot"><small>{move||if u.fresh.get(){"Earlier messages excluded from this turn and follow-ups"}else{"Enter to send · Shift + Enter for a new line"}}</small>
 <button disabled=busy on:click=move |_|u.retry()>{icon!("rotate-ccw")}"Retry last"</button></div>
 }
}
fn dialogs(u:Ui)->impl IntoView{
 let close=move||{u.modal.set("");focus()};
 view!{
 <div class="overlay" hidden=move||u.modal.get().is_empty() on:click=move |_|close()>
 <section role="dialog" aria-modal="true" on:click=|e|e.stop_propagation()>
 <button class="close" title="Close" on:click=move |_|close()>{icon!("x")}</button>
 {move||match u.modal.get(){
 "models"=>view!{
 <h2>"Local inference"</h2><p>"Connect to llama.cpp or another OpenAI-compatible service on this computer."</p>
 <label>"Endpoint"</label><div class="endpoint"><span>"http://127.0.0.1:"</span><input id="port" aria-label="Port" value=u.port.get_untracked()/><span>"/v1"</span>
 <button on:click=move |_|{let p=field("port");u.port.set(p.clone());send(Cmd::Test(p))}>"Test"</button></div>
 <label for="model">"Model"</label>
 <input class="box" id="model" list="models" prop:value=move||u.model.get()/>
 <datalist id="models">{move||u.state.with(|s|s.models.iter().map(|v|view!{<option value=v.clone()></option>}).collect_view())}</datalist>
 <p>{move||u.state.with(|s|s.status.clone())}</p>
 <small>"Mata sends completed history unless you choose Fresh. Your local service controls any onward connections."</small>
 <footer><button on:click=move |_|send(Cmd::Import)>"Import chats"</button><button class="primary" on:click=move |_|{
 let p=field("port");let m=field("model");if m.trim().is_empty(){return}
 u.model.set(m);if p!=u.port.get_untracked(){u.port.set(p.clone());send(Cmd::Test(p))}close();
 }>"Done"</button></footer>
 }.into_any(),
 "session"=>view!{
 <h2>"Session details"</h2><label for="title">"Name"</label>
 <input id="title" class="box" value=u.state.with_untracked(|s|s.title.clone())/>
 <footer><button class="danger" on:click=move |_|u.modal.set("delete")>"Delete…"</button><button class="primary" on:click=move |_|{send(Cmd::Rename(u.thread(),field("title")));close()}>"Save"</button></footer>
 }.into_any(),
 "review"|"delete"|"undo"|"import"=>{
 let kind=u.modal.get_untracked();
 let decide=move|yes|{match kind{"review"=>send(Cmd::Decide(u.thread(),yes)),"import"=>send(Cmd::ConfirmImport(yes)),"delete" if yes=>send(Cmd::Delete(u.thread())),"undo" if yes=>send(Cmd::Undo(u.thread())),_=>()}close()};
 view!{<h2>{match kind{"review"=>"Review change","import"=>"Import preview","delete"=>"Delete this session?",_=>"Undo the last edit?"}}</h2>
 <pre>{u.state.with_untracked(|s|match kind{"review"=>s.preview.clone().unwrap_or_default(),"import"=>s.import_notice.clone().unwrap_or_default(),"delete"=>"This will remove all messages and the draft.".into(),_=>"The file must still match the applied edit.".into()})}</pre>
 <footer><button on:click=move |_|decide(false)>{if kind=="review"{"Reject"}else{"Cancel"}}</button>
 <button class="primary" on:click=move |_|decide(true)>{match kind{"review"=>"Apply edit","import"=>"Import","delete"=>"Delete",_=>"Undo"}}</button></footer>}.into_any()
 },
 _=>().into_any()
 }}
 </section>
 </div>
 }
}
