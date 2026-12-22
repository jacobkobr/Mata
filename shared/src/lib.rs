#![forbid(unsafe_code)]
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Serialize, Deserialize)]
pub struct Thread(pub i64);
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub last_sent: Option<i64>,
    pub last_turn: Option<i64>,
    pub section: String,
    pub unread: bool,
    pub project: String,
    pub thread: Thread,
    pub title: String,
    pub pinned: bool,
    pub state: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Message {
    pub sent_at: Option<i64>,
    pub checklist: String,
    pub details: String,
    pub candidates: Vec<Candidate>,
    pub choice: i32,
    pub id: String,
    pub prompt: String,
    pub answer: String,
    pub model: String,
    pub state: String,
    pub clean: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SessionAction {
    TaskFolders(Vec<String>, bool),
    Unread(bool),
    Section(String),
    Move(String),
    Export(String),
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Command {
    Session(Thread, SessionAction),
    Appearance(DisplaySettings),
    Save(Thread, Vec<(String, String, String)>),
    Side(u32, Option<String>),
    Files(u32, FileAction),
    CloseProject(u32),
    Workspace(u32, WorkspaceAction),
    Terminal(TermInput),
    Catalog(CatalogAction),
    Library(LibraryAction),
    Generation(Thread, Generation),
    Compare(Thread, String, Vec<String>, String, bool),
    Candidate(Thread, i64, usize, Selection),
    Git(Thread, GitAction),
    Replace(Thread, String, String),
    Checklist(Thread, i64, String),
    Fork(Thread, i64),
    Resume(Thread),
    ArchiveView(bool),
    Mark(Thread, bool, bool),
    Find(u32, Option<SearchSpec>),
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
    RequestCheck(String, usize),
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
    pub appearance: Option<DisplaySettings>,
    pub epoch: u32,
    pub root: String,
    pub folders: Vec<String>,
    pub fs_warning: String,
    pub fs_result: Option<Result<Vec<(String, String)>, String>>,
    pub shells: Vec<String>,
    pub terminals: Vec<ShellTab>,
    pub chunks: Vec<(u32, Vec<u8>)>,
    pub saved: Vec<(String, String)>,
    pub conflict: Option<(String, String)>,
    pub side: Option<(String, String)>,
    pub catalog: Catalog,
    pub library: Library,
    pub generation: Generation,
    pub git_result: Option<String>,
    pub repo: Option<Repository>,
    pub service_agent: bool,
    pub searching: bool,
    pub search_result: String,
    pub search_spec: SearchSpec,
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
    pub section: String,
    pub unread: bool,
    pub origin: Option<Thread>,
    pub mode: i32,
    pub thread: Thread,
    pub list: Vec<Session>,
    pub roots: Vec<String>,
    pub task_folders: Vec<String>,
    pub recent: Vec<(Thread, String, usize)>,
    pub archived: bool,
    pub pinned: bool,
    pub archive_view: bool,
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
    pub available: Vec<Model>,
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

#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct SearchSpec {
    #[serde(default)]
    pub workspace: bool,
    pub query: String,
    pub case_sensitive: bool,
    pub word: bool,
    pub regex: bool,
    pub include: String,
    pub exclude: String,
    pub folder: String,
}
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Hit {
    pub root: String,
    pub path: String,
    pub line: usize,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum GitAction {
    Initialize,
    Group(Vec<String>, bool),
    ApplyGroup,
    Worktree(String),
    Refresh,
    Inspect(String, bool),
    Index(Option<usize>),
    Review,
    Commit(String),
    Log(String),
    Show(String),
    Branch(String),
    Switch(String),
    Fetch,
    Pull,
    Push,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Repository {
    pub group: Vec<String>,
    pub branch: String,
    pub head: String,
    pub upstream: String,
    pub remote: String,
    pub destination: String,
    pub branches: Vec<String>,
    pub worktrees: Vec<String>,
    pub entries: Vec<(String, String)>,
    pub conflicts: bool,
    pub title: String,
    pub patch: String,
    pub hunks: Vec<String>,
    pub path: String,
    pub staged: bool,
    pub review: bool,
    pub log: Vec<(String, String)>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Model {
    pub id: String,
    pub request: String,
    pub status: String,
    pub context: Option<u64>,
    pub provider: String,
}
impl Model {
    pub fn label(&self) -> String {
        let name = self
            .id
            .rsplit('/')
            .next()
            .unwrap_or(&self.id)
            .split(':')
            .next()
            .unwrap_or("");
        name.trim_end_matches("-GGUF")
            .trim_end_matches(".gguf")
            .replace('-', " · ")
    }
    pub fn quant(&self) -> &str {
        self.id.rsplit_once(':').map_or("", |(_, suffix)| suffix)
    }
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Candidate {
    pub model: String,
    pub answer: String,
    pub status: String,
    pub elapsed: u64,
}
#[derive(Serialize, Deserialize, Clone, Copy, Debug)]
pub enum Selection {
    Stop,
    Retry,
    Choose,
}

#[derive(Clone, Serialize, Deserialize, Debug, Default)]
pub struct Generation {
    pub system: String,
    pub max_tokens: Option<u32>,
    pub temperature: Option<f64>,
    pub top_p: Option<f64>,
    pub top_k: Option<u32>,
    pub seed: Option<u32>,
    pub repeat_penalty: Option<f64>,
    pub history: Option<usize>,
}
impl Generation {
    pub fn valid(&self) -> bool {
        self.system.len() <= 8192
            && !self.system.contains('\0')
            && self.max_tokens.is_none_or(|x| (1..=131072).contains(&x))
            && self.temperature.is_none_or(|v| (0.0..=2.0).contains(&v))
            && self.top_p.is_none_or(|v| v > 0.0 && v <= 1.0)
            && self.top_k.is_none_or(|v| v <= 10000)
            && self.repeat_penalty.is_none_or(|v| (0.1..=3.0).contains(&v))
            && self.history.is_none_or(|v| v <= 1000)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum LibraryAction {
    Browse,
    Scan,
    Cache,
    Register(usize),
    Forget(i64),
    Load(i64, u32, u32),
    Unload,
    External,
    Use,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Entry {
    pub id: i64,
    pub name: String,
    pub path: String,
    pub bytes: u64,
    pub architecture: String,
    pub context: u64,
    pub problem: String,
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Library {
    pub entries: Vec<Entry>,
    pub found: Vec<String>,
    pub running: Option<i64>,
    pub ready: bool,
    pub port: u16,
    pub external: String,
    pub server: String,
    pub status: String,
    pub logs: String,
    pub context: u32,
    pub layers: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum TermInput {
    Start(Thread, String, String),
    Text(u32, String),
    Resize(u32, u16, u16),
    Close(u32),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum CatalogAction {
    Search(String),
    Inspect(String),
    Download(String),
    Stop,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Catalog {
    pub busy: bool,
    pub status: String,
    pub repos: Vec<String>,
    pub repo: String,
    pub revision: String,
    pub license: String,
    pub context: Option<u64>,
    pub files: Vec<Variant>,
    pub bytes: u64,
    pub total: u64,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Variant {
    pub name: String,
    pub size: u64,
    pub digest: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum FileAction {
    Refresh,
    Reveal(String),
    Create(String, bool),
    Move(String, String),
    Copy(String, String),
    Transfer(Vec<String>, String, bool),
    AttachMany(Vec<String>),
    Trash(Vec<String>),
    Context(String),
}
#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq)]
pub struct ShellTab {
    pub id: u32,
    pub root: String,
    pub dir: String,
    pub profile: String,
    pub exit: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DisplaySettings {
    pub mode: String,
    pub color: String,
    pub size: i32,
    pub compact: bool,
    pub still: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum WorkspaceAction {
    AddFolders,
    NewTask(String),
    Select(String),
    Remove(String),
    Jump(String, String, usize),
}
