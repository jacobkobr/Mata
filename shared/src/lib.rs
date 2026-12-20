#![forbid(unsafe_code)]
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
pub struct Thread(pub i64);
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub prompt: String,
    pub answer: String,
    pub model: String,
    pub state: String,
    pub clean: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Command {
    Find(String),
    Jump(String, usize),
    Open(i32, Thread),
    New(i32),
    Search(String),
    Draft(Thread, String),
    Rename(Thread, String),
    Delete(Thread),
    Send(Thread, String, String, String, bool),
    Retry(Thread, String, String),
    Test(String),
    Stop,
    Back,
    Handoff(Thread, String),
    RequestCheck(String),
    AnswerCheck(u64, bool),
    CloseFile,
    Edit(Thread, String, String, String),
    Folder,
    Read(String),
    Attach,
    Toggle(String, Option<usize>, bool),
    Decide(Thread, bool),
    Undo(Thread),
    Import,
    ConfirmImport(bool),
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct View {
    pub matches: Vec<Hit>,
    pub line: Option<usize>,
    pub approval: Option<(u64, String)>,
    pub output: Option<(String, String, String)>,
    pub checking: bool,
    pub import_notice: Option<String>,
    pub changes: Vec<DiffFile>,
    pub activity: Vec<String>,
    pub preview: Option<String>,
    pub undo: bool,
    pub accepted: Option<String>,
    pub origin: Option<Thread>,
    pub mode: i32,
    pub thread: Thread,
    pub list: Vec<(Thread, String)>,
    pub draft: String,
    pub messages: Vec<Message>,
    pub title: String,
    pub attachment: Option<String>,
    pub project: Option<String>,
    pub files: Vec<String>,
    pub file: Option<(String, String)>,
    pub running: Option<Thread>,
    pub connected: bool,
    pub status: String,
    pub models: Vec<String>,
    pub port: String,
    pub busy: bool,
    pub restore: bool,
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct DiffPart {
    pub start: usize,
    pub end: usize,
    pub old: String,
    pub new: String,
    pub enabled: bool,
}
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct DiffFile {
    pub path: String,
    pub kind: String,
    pub parts: Vec<DiffPart>,
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Hit {
    pub path: String,
    pub line: usize,
    pub text: String,
}
