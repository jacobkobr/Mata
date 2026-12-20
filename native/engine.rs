#![forbid(unsafe_code)]
use crate::{db::{Db,Result,q},provider::{Event,Request}};
use serde_json::json;
use std::sync::mpsc::{TryRecvError,Receiver,SyncSender};
use std::time::{Duration,Instant};
#[derive(Clone,Copy,PartialEq,Eq,Default,Debug)]
pub struct Thread(pub i64);
struct Turn(i64);
pub enum Action{
 Open(i32,Thread), Search(String),Draft(Thread,String),New(i32),Delete(Thread),Rename(Thread,String),
 Test(String),Send(Thread,String,String,String),Retry(Thread,String,String),Stop,Quit
}
#[derive(Default,Clone)]
pub struct View{
 pub accepted:Option<String>,pub mode:i32,pub thread:Thread,pub list:Vec<(Thread,String)>,pub draft:String,pub text:String,pub status:String,pub models:Vec<String>,pub port:String,pub busy:bool,pub restore:bool
}
struct Active{request:Request,turn:Option<Turn>,answer:String,last:Instant}
struct Engine{db:Db,view:View,query:String,active:Option<Active>}
fn id(s:&str)->Result<i64>{s.parse().map_err(|_|"Invalid record".into())}
impl Engine{
 fn new(db:Db)->Result<Self>{
 let mut view=View::default();
 let settings=db.sql("SELECT port,model FROM settings")?;
 view.port=settings[0][0].clone();
 view.models.push(settings[0][1].clone());
 view.status="Local only   ·   Test the port to list models. Ollama uses 11434.".into();
 let mut e=Self{db,view,query:String::new(),active:None};
 e.open(0,Thread(0))?;
 Ok(e)
 }
 fn refresh(&mut self)->Result<()>{
 let v=&mut self.view;
 v.busy=self.active.is_some();
 v.list=self.db.history(v.mode,&self.query)?.into_iter().map(|r|Ok((Thread(id(&r[0])?),r[1].clone()))).collect::<Result<_>>()?;
 let rows=self.db.sql(&format!("SELECT prompt,answer,model,state,id FROM turns WHERE thread={} ORDER BY id",v.thread.0))?;
 v.text.clear();
 for mut r in rows{
 if let Some(a)=&self.active && a.turn.as_ref().is_some_and(|t|t.0.to_string()==r[4]){r[1].clone_from(&a.answer)}
 v.text.push_str(&format!("You\r\n{}\r\n\r\n{}   ·   {}\r\n{}\r\n\r\n",r[0],r[2],r[3],r[1]));
 }
 if v.text.is_empty(){v.text=if v.mode==0{"What would you like to explore?\r\n\r\nMessages stay in this profile. Choose a local model above."}else{"Start with a file\r\n\r\nSelect a file to include its text in your next local request."}.into()}
 v.text=v.text.replace("\r\n","\n").replace('\n',"\r\n");
 Ok(())
 }
 fn open(&mut self,mode:i32,t:Thread)->Result<()>{
 self.query.clear();
 let mut rows=self.db.sql(&format!("SELECT id,draft FROM threads WHERE mode={mode} AND ({}=0 OR id={}) ORDER BY id DESC LIMIT 1",t.0,t.0))?;
 if rows.is_empty(){return self.create(mode)}
 let row=rows.remove(0);
 self.view.thread=Thread(id(&row[0])?);self.view.mode=mode;self.view.draft=row[1].clone();self.view.restore=true;
 self.refresh()
 }
 fn create(&mut self,mode:i32)->Result<()>{
 let rows=self.db.sql(&format!("INSERT INTO threads(mode,title) VALUES({mode},'Untitled');SELECT last_insert_rowid()"))?;
 self.open(mode,Thread(id(&rows[0][0])?))
 }
 fn finish(&mut self,state:&str)->Result<()>{
 if let Some(a)=self.active.take()&&let Some(t)=a.turn{
 self.db.sql(&format!("UPDATE turns SET answer={},state={} WHERE id={}",q(&a.answer),q(state),t.0))?;
 }
 self.view.status=state.into();
 self.refresh()
 }
 fn poll(&mut self)->Result<bool>{
 let Some(a)=self.active.as_mut() else{return Ok(false)};
 let mut dirty=false;
 for _ in 0..64{
 match a.request.events.try_recv(){
 Ok(Event::Text(s))=>{
 if a.answer.len()+s.len()>512*1024{return self.finish("Answer size limit reached").map(|_|true)}
 a.answer.push_str(&s);dirty=true
 },
 Ok(Event::Models(names))=>{self.view.models=names;return self.finish("Connected to local server").map(|_|true)},
 Ok(Event::Done)=>{let state=if a.answer.is_empty(){"No text received"}else{"Complete"};return self.finish(state).map(|_|true)},
 Ok(Event::Failed(e))=>return self.finish(&e).map(|_|true),
 Err(TryRecvError::Empty)=>break,
 Err(TryRecvError::Disconnected)=>return self.finish("Disconnected").map(|_|true)
 }
 }
 if dirty&&let Some(t)=&a.turn{
 if a.last.elapsed()>=Duration::from_millis(150){
 self.db.sql(&format!("UPDATE turns SET answer={} WHERE id={}",q(&a.answer),t.0))?;
 a.last=Instant::now();
 self.refresh()?;
 }else{
 self.refresh()?;
 }
 }
 Ok(dirty)
 }
 fn owner(&self)->Result<Thread>{
 let Some(t)=self.active.as_ref().and_then(|a|a.turn.as_ref()) else{return Ok(Thread(0))};
 Ok(Thread(id(&self.db.sql(&format!("SELECT thread FROM turns WHERE id={}",t.0))?[0][0])?))
 }
 fn act(&mut self,action:Action)->Result<bool>{
 let current=self.view.thread;
 match action{
 Action::Open(m,t)=>self.open(m,t)?,
 Action::New(m)=>self.create(m)?,
 Action::Search(s)=>{self.query=s;self.refresh()?},
 Action::Draft(t,s)=>{self.db.sql(&format!("UPDATE threads SET draft={} WHERE id={}",q(&s),t.0))?;return Ok(false)},
 Action::Rename(t,title)=>{if !title.trim().is_empty(){self.db.sql(&format!("UPDATE threads SET title={} WHERE id={}",q(&title),t.0))?;self.refresh()?}},
 Action::Delete(t)=>{if self.owner()?==t{return Err("Stop generation before deleting".into())}
 self.db.sql(&format!("DELETE FROM threads WHERE id={}",t.0))?;self.open(self.view.mode,Thread(0))?},
 Action::Stop|Action::Quit=>{if self.active.is_some(){self.finish("Stopped")?}},
 _ if self.active.is_some()=>return Err("Another request is running".into()),
 Action::Test(p)=>{let port=port(&p)?;self.active=Some(Active{request:Request::start(port,None)?,turn:None,answer:String::new(),last:Instant::now()});self.view.status="Checking local server…".into();self.refresh()?},
 Action::Retry(t,p,m) if t==current=>{
 let rows=self.db.sql(&format!("SELECT prompt FROM turns WHERE thread={} ORDER BY id DESC LIMIT 1",t.0))?;
 self.send(p,m,rows.first().ok_or("No message to retry")?[0].clone(),true)?
 },
 Action::Send(t,p,m,text) if t==current=>self.send(p,m,text,false)?,
 _=>return Err("Thread changed. Check your draft.".into())
 }
 Ok(true)
 }
 fn send(&mut self,p:String,model:String,text:String,retry:bool)->Result<()>{
 let port=port(&p)?;
 if model.trim().is_empty(){return Err("Test the port or enter a model ID".into())}
 if text.trim().is_empty(){return Err("Write a message first".into())}
 let t=self.view.thread.0;
 let mut msgs=Vec::new();
 let rows=self.db.sql(&format!("SELECT prompt,answer,state FROM turns WHERE thread={t} ORDER BY id"))?;
 for r in rows.iter().take(rows.len()-usize::from(retry)){
 if r[2]=="Complete"{
 msgs.push(json!({"role":"user","content":r[0]}));
 msgs.push(json!({"role":"assistant","content":r[1]}));
 }}
 msgs.push(json!({"role":"user","content":text}));
 let body=json!({"model":model,"messages":msgs,"stream":true});
 if body.to_string().len()>1024*1024{return Err("Context exceeds 1 MiB. Start a new session.".into())}
 let title:String=text.lines().next().unwrap_or_default().chars().take(36).collect();
 let clear=if retry{""}else{"draft='',"};
 let sql=format!("BEGIN;UPDATE settings SET port={port},model={};UPDATE threads SET {clear}title=CASE WHEN title='Untitled' THEN {} ELSE title END WHERE id={t};INSERT INTO turns(thread,prompt,model,state) VALUES({t},{},{},'Running');SELECT last_insert_rowid();COMMIT",q(&model),q(&title),q(&text),q(&model));
 let rows=self.db.sql(&sql).inspect_err(|_|{let _=self.db.sql("ROLLBACK");})?;
 let turn=Turn(id(&rows[0][0])?);
 let request=Request::start(port,Some(body)).inspect_err(|_|{let _=self.db.sql(&format!("UPDATE turns SET state='Failed to start' WHERE id={}",turn.0));})?;
 if !retry{self.view.accepted=Some(text);}
 self.active=Some(Active{request,turn:Some(turn),answer:String::new(),last:Instant::now()});
 self.view.status=format!("Streaming   ·   127.0.0.1:{port}   ·   {model}");
 self.refresh()
 }
}
fn port(p:&str)->Result<u16>{p.trim().parse().ok().filter(|v|*v>0).ok_or("Enter a port from 1 to 65535".into())}
pub fn run(path:String,rx:Receiver<Action>,tx:SyncSender<Result<View>>){
 let mut e=match Db::open(&path).and_then(Engine::new){Ok(e)=>e,Err(s)=>{let _=tx.send(Err(s));return}};
 let mut changed=true;
 loop{
 if changed{
 if tx.send(Ok(e.view.clone())).is_err(){let _=e.act(Action::Quit);break}
 e.view.restore=false;e.view.accepted=None;
 }
 let result=match rx.recv_timeout(if e.active.is_some(){Duration::from_millis(22)}else{Duration::from_secs(60)}){
 Ok(Action::Quit)|Err(std::sync::mpsc::RecvTimeoutError::Disconnected)=>{let _=e.act(Action::Quit);break},
 Ok(a)=>e.act(a),
 Err(_)=>e.poll()
 };
 changed=result.unwrap_or_else(|s|{e.view.status=s;true});
 }
}
