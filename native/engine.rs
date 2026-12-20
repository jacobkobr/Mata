#![forbid(unsafe_code)]
use crate::review::{Change, FileVersion};
use crate::{
    db::{Db, Result, q},
    provider::{Event, Request},
};
use serde_json::json;
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError};
use std::time::{Duration, Instant};
use mata_shared::{Thread,Message,View};
struct Turn(i64);
enum Intent {
    Continue,
    Retry,
    Fresh,
}
pub enum Action { Folder, Read(String), Attach, PickEdit(Thread,String,String,String),PickImport,
    Fresh(Thread, String, String, String),
    Open(i32, Thread),
    Search(String),
    Draft(Thread, String),
    New(i32),
    Handoff(Thread, String),
    Back,
    Delete(Thread),
    Rename(Thread, String),
    Propose(Thread, String, String, String, std::path::PathBuf),
    Decide(Thread, bool),
    Undo(Thread),
    Import(std::path::PathBuf),
    ConfirmImport(bool),
    Test(String),
    Send(Thread, String, String, String),
    Retry(Thread, String, String),
    Stop,
    Quit,
}
struct Active {
    request: Request,
    turn: Option<Turn>,
    answer: String,
    last: Instant,
}
#[derive(Default)]
struct Reviews {
    pending: Option<(Thread, FileVersion)>,
    ready: Option<(Thread, Change)>,
    undo: Option<(Thread, Change)>,
}
struct Engine { project:Option<crate::project::Project>,
    archive: Option<crate::import::Archive>,
    reviews: Reviews,
    db: Db,
    view: View,
    query: String,
    active: Option<Active>,
}
fn id(s: &str) -> Result<i64> {
    s.parse().map_err(|_| "Invalid record".into())
}
impl Engine {
    fn new(db: Db) -> Result<Self> {
        let mut view = View::default();
        let settings = db.sql("SELECT port,model FROM settings")?;
        view.port = settings[0][0].clone();
        view.models.push(settings[0][1].clone());
        view.status = "Local only".into();
        let mut e = Self {project:None,
            archive: None,
            reviews: Reviews::default(),
            db,
            view,
            query: String::new(),
            active: None,
        };
        e.open(0, Thread(0))?;
        Ok(e)
    }
    fn refresh(&mut self) -> Result<()> {
        let running=self.owner()?;let v=&mut self.view;v.running=(running.0>0).then_some(running);v.busy = self.active.is_some();
        v.preview = self
            .reviews
            .ready
            .as_ref()
            .filter(|(t, _)| *t == v.thread)
            .map(|(_, c)| c.preview.clone());
        v.undo = self
            .reviews
            .undo
            .as_ref()
            .is_some_and(|(t, _)| *t == v.thread);
        v.list = self
            .db
            .history(v.mode, &self.query)?
            .into_iter()
            .map(|r| Ok((Thread(id(&r[0])?), r[1].clone())))
            .collect::<Result<_>>()?;
        let rows = self.db.sql(&format!(
            "SELECT prompt,answer,model,state,id,clean FROM turns WHERE thread={} ORDER BY id",
            v.thread.0
        ))?;
        v.title=self.db.sql(&format!("SELECT title FROM threads WHERE id={}",v.thread.0))?.first().ok_or("Missing session")?[0].clone();
 v.messages.clear();
 for row in rows{
 let [prompt,mut answer,model,state,id,clean]:[String;6]=row.try_into().map_err(|_|"Unexpected turn record")?;
 if let Some(a)=&self.active && a.turn.as_ref().is_some_and(|t|t.0.to_string()==id){answer.clone_from(&a.answer)}
 v.messages.push(Message{id,prompt,answer,model,state,clean:clean=="1"});
 }
        Ok(())
    }
    fn open(&mut self, mode: i32, t: Thread) -> Result<()> {
        self.query.clear();
        let mut rows=self.db.sql(&format!("SELECT id,draft,origin FROM threads WHERE mode={mode} AND ({}=0 OR id={}) ORDER BY id DESC LIMIT 1",t.0,t.0))?;
        if rows.is_empty() {
            return self.create(mode);
        }
        let row = rows.remove(0);
        self.view.thread = Thread(id(&row[0])?);
        self.view.mode = mode;
        self.view.draft = row[1].clone();
        self.view.origin = if row[2].is_empty() {
            None
        } else {
            Some(Thread(id(&row[2])?))
        };
        self.view.restore = true;
        self.refresh()
    }
    fn create(&mut self, mode: i32) -> Result<()> {
        let rows = self.db.sql(&format!(
            "INSERT INTO threads(mode,title) VALUES({mode},'Untitled');SELECT last_insert_rowid()"
        ))?;
        self.open(mode, Thread(id(&rows[0][0])?))
    }
    fn finish(&mut self, state: &str) -> Result<()> {
        let mut notice = state.to_string();
        if let Some(a) = self.active.take()
            && let Some(t) = a.turn
        {
            self.db.sql(&format!(
                "UPDATE turns SET answer={},state={} WHERE id={}",
                q(&a.answer),
                q(state),
                t.0
            ))?;
            if let Some((thread, file)) = self.reviews.pending.take()
                && state == "Complete"
            {
                match file.review(&a.answer) {
                    Ok(change) => {
                        self.reviews.ready = Some((thread, change));
                        notice = "Edit ready for review in Code".into()
                    }
                    Err(e) => notice = e,
                }
            }
        }
        self.view.status = notice;
        self.refresh()
    }
    fn poll(&mut self) -> Result<bool> {
        let Some(a) = self.active.as_mut() else {
            return Ok(false);
        };
        let mut dirty = false;
        for _ in 0..64 {
            match a.request.events.try_recv() {
                Ok(Event::Text(s)) => {
                    if a.answer.len() + s.len() > 512 * 1024 {
                        return self.finish("Answer size limit reached").map(|_| true);
                    }
                    a.answer.push_str(&s);
                    dirty = true
                }
                Ok(Event::Models(names)) => {
                    self.view.connected=true;self.view.models = names;
                    return self.finish("Connected to local server").map(|_| true);
                }
                Ok(Event::Done) => {
                    let state = if a.answer.is_empty() {
                        "No text received"
                    } else {
                        "Complete"
                    };
                    return self.finish(state).map(|_| true);
                }
                Ok(Event::Failed(e)) => return self.finish(&e).map(|_| true),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    return self.finish("Disconnected").map(|_| true);
                }
            }
        }
        if dirty && let Some(t) = &a.turn {
            if a.last.elapsed() >= Duration::from_millis(150) {
                self.db.sql(&format!(
                    "UPDATE turns SET answer={} WHERE id={}",
                    q(&a.answer),
                    t.0
                ))?;
                a.last = Instant::now();
            }
            self.refresh()?;
        }
        Ok(dirty)
    }
    fn owner(&self) -> Result<Thread> {
        let Some(t) = self.active.as_ref().and_then(|a| a.turn.as_ref()) else {
            return Ok(Thread(0));
        };
        Ok(Thread(id(&self.db.sql(&format!(
            "SELECT thread FROM turns WHERE id={}",
            t.0
        ))?[0][0])?))
    }
    fn act(&mut self, action: Action) -> Result<bool> {
        let current = self.view.thread;
        match action {
            Action::Handoff(t, selection) if t == current => {
                if selection.trim().is_empty() || selection.len() > 16384 {
                    return Err("Select up to 16 KiB in the transcript".into());
                }
                let mode = 1 - self.view.mode;
                let rows=self.db.sql(&format!("INSERT INTO threads(mode,title,draft,origin) VALUES({mode},'Untitled',{},{});SELECT last_insert_rowid()",q(&selection),current.0))?;
                self.view.status =
                    "Review this draft before sending. No files or permissions transferred.".into();
                self.open(mode, Thread(id(&rows[0][0])?))?;
            }
            Action::Back => {
                if let Some(t) = self.view.origin {
                    self.open(1 - self.view.mode, t)?;
                }
            }

            Action::Folder if self.view.mode==1=>{
 if let Some(dir)=rfd::FileDialog::new().set_title("Open read-only workspace").pick_folder(){
 let project=crate::project::Project::open(dir)?;
 self.view.project=Some(project.name.clone());self.view.files=project.paths.clone();self.view.file=None;self.project=Some(project);
 self.view.status="Read only".into();
 }else{return Ok(false)}
 },
 Action::Read(path) if self.view.mode==1=>{
 let project=self.project.as_ref().ok_or("Open a project first")?;
 self.view.file=Some((path.clone(),project.read(&path)?));
 },
 Action::Attach=>{if let Some(path)=rfd::FileDialog::new().set_title("Attach text to draft").pick_file(){
 self.view.attachment=Some(format!("--- {} ---
{}",path.file_name().unwrap_or_default().to_string_lossy(),crate::source::read(&path)?));
 }else{return Ok(false)}},
 Action::PickImport=>{if let Some(path)=rfd::FileDialog::new().set_title("Choose legacy chats.json to preview chats and adjacent messages.json").pick_file(){return self.act(Action::Import(path))}return Ok(false)},
 Action::PickEdit(t,p,m,task) if t==current&&self.view.mode==1&&self.active.is_none()=>{
 let Some(path)=rfd::FileDialog::new().set_title("Choose a file to send for a one-line edit").pick_file() else{return Ok(false)};
 let approved=rfd::MessageDialog::new().set_title("Propose change").set_description(format!("Send all of {} with this task and completed history to {} at 127.0.0.1:{}? You will review before applying.",path.display(),m,p)).set_buttons(rfd::MessageButtons::YesNo).show();
 if approved==rfd::MessageDialogResult::Yes{return self.act(Action::Propose(t,p,m,task,path))}return Ok(false)
 },
 Action::Open(m, t) => self.open(m, t)?,
            Action::New(m) => self.create(m)?,
            Action::Search(s) => {
                self.query = s;
                self.refresh()?
            }
            Action::Draft(t, s) => {
                self.db.sql(&format!(
                    "UPDATE threads SET draft={} WHERE id={}",
                    q(&s),
                    t.0
                ))?;
                return Ok(false);
            }
            Action::Rename(t, title) => {
                if !title.trim().is_empty() {
                    self.db.sql(&format!(
                        "UPDATE threads SET title={} WHERE id={}",
                        q(&title),
                        t.0
                    ))?;
                    self.refresh()?
                }
            }
            Action::Delete(t) => {
                if self.view.preview.is_some() {
                    return Err("Decide on your edit first".into());
                }
                if self.owner()? == t {
                    return Err("Stop generation before deleting".into());
                }
                self.db
                    .sql(&format!("DELETE FROM threads WHERE id={}", t.0))?;
                self.open(self.view.mode, Thread(0))?
            }
            Action::Stop | Action::Quit => {
                if self.active.is_some() {
                    self.finish("Stopped")?
                }
            }
            _ if self.active.is_some() => return Err("Another request is running".into()),
            Action::Propose(t, p, m, task, path) if t == current && self.view.mode == 1 => {
                if self.reviews.ready.is_some() {
                    return Err("Review the pending edit first".into());
                }
                if task.trim().is_empty() {
                    return Err("Describe the edit first".into());
                }
                let file = FileVersion::open(path)?;
                self.send(p, m, file.prompt(&task), Intent::Continue)?;
                self.view.accepted = Some(task);
                self.reviews.pending = Some((t, file));
            }
            Action::Decide(t, apply) if t == current => {
                if !self
                    .reviews
                    .ready
                    .as_ref()
                    .is_some_and(|(owner, _)| *owner == t)
                {
                    return Err("No edit for this task".into());
                }
                if let Some((_, mut change)) = self.reviews.ready.take() {
                    if apply {
                        match change.apply() {
                            Ok(()) => {
                                self.reviews.undo = Some((t, change));
                                self.view.status = "Applied one line. Tests have not run.".into()
                            }
                            Err(e) => self.view.status = e,
                        }
                    } else {
                        self.view.status = "Rejected. No file changed.".into()
                    }
                }
                self.refresh()?
            }
            Action::Undo(t) if t == current && self.view.undo => {
                if let Some((_, mut change)) = self.reviews.undo.take() {
                    self.view.status = match change.apply() {
                        Ok(()) => "Reverted one edit".into(),
                        Err(e) => e,
                    };
                }
                self.refresh()?
            }
            Action::Import(path) => {
                let archive = crate::import::Archive::preview(&path, &self.db)?;
                self.view.import_notice = Some(archive.summary());
                self.archive = Some(archive);
            }
            Action::ConfirmImport(yes) => {
                if let Some(archive) = self.archive.take()
                    && yes
                {
                    self.view.status = archive.apply(&self.db)?;
                    self.open(0, Thread(0))?;
                }
            }
            Action::Test(p) => {
                let port = port(&p)?;self.view.connected=false;self.view.port=p;
                self.active = Some(Active {
                    request: Request::start(port, None)?,
                    turn: None,
                    answer: String::new(),
                    last: Instant::now(),
                });
                self.view.status = "Checking local server…".into();
                self.refresh()?
            }
            Action::Retry(t, p, m) if t == current => {
                let rows = self.db.sql(&format!(
                    "SELECT prompt FROM turns WHERE thread={} AND state!='Archive' ORDER BY id DESC LIMIT 1",
                    t.0
                ))?;
                self.send(
                    p,
                    m,
                    rows.first().ok_or("No message to retry")?[0].clone(),
                    Intent::Retry,
                )?
            }
            Action::Send(t, p, m, text) if t == current => {
                self.send(p, m, text, Intent::Continue)?
            }
            Action::Fresh(t, p, m, text) if t == current => self.send(p, m, text, Intent::Fresh)?,
            _ => return Err("Thread changed. Check your draft.".into()),
        }
        Ok(true)
    }
    fn send(&mut self, p: String, model: String, text: String, intent: Intent) -> Result<()> {
        let retry = matches!(intent, Intent::Retry);
        let port = port(&p)?;
        if model.trim().is_empty() {
            return Err("Test the port or enter a model ID".into());
        }
        if text.trim().is_empty() {
            return Err("Write a message first".into());
        }
        let t = self.view.thread.0;
        let mut msgs = Vec::new();
        let rows = self.db.sql(&format!(
            "SELECT prompt,answer,state,clean FROM turns WHERE thread={t} AND id>=coalesce((SELECT max(id) FROM turns WHERE thread={t} AND clean=1),0) ORDER BY id"
        ))?;
        let clean =
            matches!(intent, Intent::Fresh) || retry && rows.last().is_some_and(|r| r[3] == "1");
        for r in rows.iter().take(if clean {
            0
        } else {
            rows.len().saturating_sub(usize::from(retry))
        }) {
            if r[2] == "Complete" {
                msgs.push(json!({"role":"user","content":r[0]}));
                msgs.push(json!({"role":"assistant","content":r[1]}));
            }
        }
        msgs.push(json!({"role":"user","content":text}));
        let mut body=json!({"model":model,"messages":msgs,"stream":true});
 if model=="mata-local"{ body["chat_template_kwargs"]=json!({"enable_thinking":false}); }
 self.view.port=p;
        if body.to_string().len() > 1024 * 1024 {
            return Err("Context exceeds 1 MiB. Start a new session.".into());
        }
        let title: String = text
            .lines()
            .next()
            .unwrap_or_default()
            .chars()
            .take(36)
            .collect();
        let clean = i32::from(clean);
        let clear = if retry { "" } else { "draft=''," };
        let sql = format!(
            "BEGIN;UPDATE settings SET port={port},model={};UPDATE threads SET {clear}title=CASE WHEN title='Untitled' THEN {} ELSE title END WHERE id={t};INSERT INTO turns(thread,prompt,model,state,clean) VALUES({t},{},{},'Running',{clean});SELECT last_insert_rowid();COMMIT",
            q(&model),
            q(&title),
            q(&text),
            q(&model)
        );
        let rows = self.db.sql(&sql).inspect_err(|_| {
            let _ = self.db.sql("ROLLBACK");
        })?;
        let turn = Turn(id(&rows[0][0])?);
        let request = Request::start(port, Some(body)).inspect_err(|_| {
            let _ = self.db.sql(&format!(
                "UPDATE turns SET state='Failed to start' WHERE id={}",
                turn.0
            ));
        })?;
        if !retry {
            self.view.accepted = Some(text);
        }
        self.active = Some(Active {
            request,
            turn: Some(turn),
            answer: String::new(),
            last: Instant::now(),
        });
        self.view.status = format!("Streaming   ·   127.0.0.1:{port}   ·   {model}");
        self.refresh()
    }
}
fn port(p: &str) -> Result<u16> {
    p.trim()
        .parse()
        .ok()
        .filter(|v| *v > 0)
        .ok_or("Enter a port from 1 to 65535".into())
}
pub fn run(path: String, rx: Receiver<Action>, tx: SyncSender<Result<View>>) {
    let mut e = match Db::open(&path).and_then(Engine::new) {
        Ok(e) => e,
        Err(s) => {
            let _ = tx.send(Err(s));
            return;
        }
    };
    let mut changed = true;
    loop {
        if changed {
            if tx.send(Ok(e.view.clone())).is_err() {
                let _ = e.act(Action::Quit);
                break;
            }
            e.view.restore = false;
            e.view.import_notice = None;
            e.view.accepted = None;e.view.attachment=None;
        }
        let result = match rx.recv_timeout(if e.active.is_some() {
            Duration::from_millis(22)
        } else {
            Duration::from_secs(60)
        }) {
            Ok(Action::Quit) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                let _ = e.act(Action::Quit);
                break;
            }
            Ok(a) => e.act(a),
            Err(_) => e.poll(),
        };
        changed = result.unwrap_or_else(|s| {
            e.view.status = s;
            true
        });
    }
}
#[cfg(test)]
#[path = "code_test.rs"]
mod code_test;
