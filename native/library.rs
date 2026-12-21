//! Local registrations reference user-owned files. Only this child job may be stopped.
#![forbid(unsafe_code)]
use crate::{
    db::{Db, Result, q},
    gguf,
    provider::{Event, Request},
};
use command_group::{CommandGroup, GroupChild};
use mata_shared::{Entry, Library};
use std::{
    fs,
    io::Read,
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
pub fn discover() -> String {
    let Some(base) = std::env::var_os("LOCALAPPDATA") else {
        return String::new();
    };
    let pkg=PathBuf::from(base).join("Microsoft/WinGet/Packages/ggml.llamacpp_Microsoft.Winget.Source_8wekyb3d8bbwe/llama-server.exe");
    [
        pkg,
        PathBuf::from("C:/Program Files/llama.cpp/llama-server.exe"),
    ]
    .into_iter()
    .find(|p| p.is_file())
    .map(|p| p.to_string_lossy().into_owned())
    .unwrap_or_default()
}
pub fn open(db: &Db, port: &str) -> Result<Library> {
    let mut view = Library {
        server: discover(),
        external: port.into(),
        ..Default::default()
    };
    refresh(db, &mut view)?;
    Ok(view)
}
fn refresh(db: &Db, view: &mut Library) -> Result<()> {
    view.entries.clear();
    for row in db.sql("SELECT id,record FROM library ORDER BY id DESC")? {
        let mut entry: Entry =
            serde_json::from_str(&row[1]).map_err(|_| "Unreadable library entry")?;
        entry.id = row[0].parse().map_err(|_| "Invalid library record")?;
        if !Path::new(&entry.path).is_file() {
            entry.problem = "Missing file".into()
        }
        view.entries.push(entry)
    }
    Ok(())
}
pub fn register(db: &Db, view: &mut Library, path: &Path) -> Result<()> {
    let entry = gguf::inspect(path)?;
    let canonical = fs::canonicalize(path).map_err(|_| "Cannot resolve this model")?;
    if view.entries.iter().any(|e| {
        e.path.eq_ignore_ascii_case(&entry.path)
            || fs::canonicalize(&e.path).is_ok_and(|p| p == canonical)
    }) {
        return Err("Already registered. No file was copied.".into());
    }
    let data = serde_json::to_string(&entry).map_err(|_| "Cannot store metadata")?;
    db.sql(&format!("INSERT INTO library(record) VALUES({})", q(&data)))?;
    refresh(db, view)?;
    view.status = "Registered in place".into();
    Ok(())
}
pub fn forget(db: &Db, view: &mut Library, id: i64) -> Result<()> {
    if Some(id) == view.running {
        return Err("Unload this model first.".into());
    }
    db.sql(&format!("DELETE FROM library WHERE id={id}"))?;
    refresh(db, view)?;
    view.status = "Removed from library. Original file retained.".into();
    Ok(())
}
pub fn scan(view: &mut Library, folder: Option<PathBuf>) -> Result<()> {
    let folders = if let Some(dir) = folder {
        vec![dir]
    } else {
        let home = PathBuf::from(std::env::var_os("USERPROFILE").ok_or("Missing user profile")?);
        vec![
            home.join(".cache/huggingface/hub"),
            home.join(".cache/llama.cpp"),
            home.join("AppData/Local/llama.cpp"),
        ]
    };
    view.found.clear();
    for root in folders {
        if !root.is_dir() {
            continue;
        }
        for item in ignore::WalkBuilder::new(root)
            .standard_filters(false)
            .follow_links(false)
            .max_depth(Some(10))
            .build()
            .take(15000)
            .flatten()
        {
            let file = item.path();
            if file
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("gguf"))
                && file.is_file()
                && view.found.len() < 100
            {
                view.found.push(file.to_string_lossy().into_owned());
            }
        }
    }
    view.status = format!("Found {} GGUF files · first 100", view.found.len());
    Ok(())
}
pub struct Runtime {
    child: GroupChild,
    started: Instant,
    next: Instant,
    last: Instant,
    probe: Option<Request>,
    log: Arc<Mutex<Vec<u8>>>,
    alias: String,
}
impl Runtime {
    pub fn launch(view: &mut Library, id: i64, context: u32, layers: u32) -> Result<Self> {
        let entry = view
            .entries
            .iter()
            .find(|e| e.id == id)
            .ok_or("Select a registered model")?;
        if entry.context > 0 && u64::from(context) > entry.context {
            return Err(format!(
                "Context exceeds this model’s {} tokens. Choose a smaller value below.",
                entry.context
            ));
        }
        if !matches!(context, 2048 | 4096 | 8192 | 16384 | 32768) || layers > 128 {
            return Err("Choose a supported context and 0–128 GPU layers".into());
        }
        if view.server.is_empty() {
            return Err("Install llama.cpp or select llama-server.exe".into());
        }
        let path = Path::new(&entry.path);
        let actual = gguf::inspect(path)?;
        if actual.bytes != entry.bytes || actual.architecture != entry.architecture {
            return Err("Model changed. Register it again before loading.".into());
        }
        let listener = TcpListener::bind("127.0.0.1:0").map_err(|_| "No local port available")?;
        let port = listener
            .local_addr()
            .map_err(|_| "Cannot reserve port")?
            .port();
        let alias = format!("mata-managed-{}-{port}", std::process::id());
        let mut cmd = Command::new(&view.server);
        for (key, _) in std::env::vars_os() {
            if key
                .to_string_lossy()
                .to_ascii_uppercase()
                .starts_with("LLAMA_")
            {
                cmd.env_remove(key);
            }
        }
        cmd.current_dir(
            Path::new(&view.server)
                .parent()
                .ok_or("Missing runtime folder")?,
        )
        .args([
            "--offline",
            "--no-webui",
            "--no-slots",
            "--host",
            "127.0.0.1",
            "--port",
            &port.to_string(),
            "--alias",
            &alias,
            "--parallel",
            "1",
            "--ctx-size",
            &context.to_string(),
            "--gpu-layers",
            &layers.to_string(),
            "--model",
        ])
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
        drop(listener);
        let mut child = cmd
            .group()
            .kill_on_drop(true)
            .creation_flags(0x08000000)
            .spawn()
            .map_err(|e| format!("Could not launch llama-server ({e})"))?;
        let log = Arc::new(Mutex::new(Vec::new()));
        let cache = log.clone();
        let mut stderr = child
            .inner()
            .stderr
            .take()
            .ok_or("Missing server diagnostics")?;
        thread::spawn(move || {
            let mut bytes = [0; 4096];
            while let Ok(n) = stderr.read(&mut bytes) {
                if n == 0 {
                    break;
                }
                if let Ok(mut data) = cache.lock() {
                    data.extend_from_slice(&bytes[..n]);
                    let remove = data.len().saturating_sub(16384);
                    data.drain(..remove);
                }
            }
        });
        let started = Instant::now();
        view.running = Some(id);
        view.port = port;
        view.context = context;
        view.layers = layers;
        view.logs.clear();
        view.ready = false;
        view.status = "Starting llama.cpp…".into();
        Ok(Self {
            child,
            log,
            alias,
            next: started + Duration::from_millis(400),
            started,
            last: started,
            probe: None,
        })
    }
    pub fn poll(&mut self, view: &mut Library, busy: bool) -> Result<bool> {
        if busy {
            self.last = Instant::now()
        }
        if Instant::now() < self.next {
            return Ok(false);
        }
        self.next = Instant::now() + Duration::from_millis(if view.ready { 1500 } else { 480 });
        let old = view.logs.len();
        if let Ok(buf) = self.log.lock() {
            view.logs = String::from_utf8_lossy(&buf).replace('\0', "")
        }
        if let Some(exit) = self.child.try_wait().map_err(|_| "Cannot monitor server")? {
            return Err(format!("llama.cpp exited ({exit}). Check diagnostics."));
        }
        if view.ready {
            if self.last.elapsed() > Duration::from_secs(900) {
                return Err("Unloaded after 15 minutes idle".into());
            }
            return Ok(false);
        }
        if self.started.elapsed() > Duration::from_secs(120) {
            return Err("Server startup timed out. Check diagnostics.".into());
        }
        if let Some(req) = &self.probe {
            match req.events.try_recv() {
                Ok(Event::Models(names)) if names.iter().any(|m| m.request == self.alias) => {
                    self.probe = None;
                    view.ready = true;
                    view.status = format!("Ready · 127.0.0.1:{}", view.port);
                    return Ok(true);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                _ => self.probe = None,
            }
        }
        if self.probe.is_none() {
            self.probe = Some(Request::start(view.port, None)?)
        }
        Ok(old != view.logs.len())
    }
}
impl Drop for Runtime {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
