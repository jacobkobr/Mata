#![forbid(unsafe_code)]
use serde::{Serialize,Deserialize};
#[derive(Clone,Copy,PartialEq,Eq,Default,Debug,Serialize,Deserialize)]
pub struct Thread(pub i64);
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct Message{pub id:String,pub prompt:String,pub answer:String,pub model:String,pub state:String,pub clean:bool}
#[derive(Clone,Debug,Serialize,Deserialize)]
pub enum Command{
 Open(i32,Thread), New(i32), Search(String), Draft(Thread,String), Rename(Thread,String), Delete(Thread),
 Send(Thread,String,String,String,bool), Retry(Thread,String,String), Test(String),Stop,Back,Handoff(Thread,String),
 Folder,Read(String),Attach,Propose(Thread,String,String,String),Decide(Thread,bool),Undo(Thread),Import,ConfirmImport(bool),
}

#[derive(Default, Clone,Serialize,Deserialize)]
pub struct View {
    pub import_notice: Option<String>,
    pub preview: Option<String>,
    pub undo: bool,
    pub accepted: Option<String>,
    pub origin: Option<Thread>,
    pub mode: i32,
    pub thread: Thread,
    pub list: Vec<(Thread, String)>,
    pub draft: String,
    pub messages:Vec<Message>,pub title:String,pub attachment:Option<String>,pub project:Option<String>,pub files:Vec<String>,pub file:Option<(String,String)>,pub running:Option<Thread>,pub connected:bool,
    pub status: String,
    pub models: Vec<String>,
    pub port: String,
    pub busy: bool,
    pub restore: bool,
}
