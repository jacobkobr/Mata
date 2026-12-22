//! Manual, one-shot Rust, Python and Node checks. No prompt or model output becomes a command.
#![forbid(unsafe_code)]
use crate::db::Result;
use command_group::{CommandGroup, GroupChild};
use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const LIMIT: usize = 64 * 1024;
fn drain(mut pipe: impl Read + Send + 'static) -> JoinHandle<String> {
    thread::spawn(move || {
        let mut buf = [0; 4096];
        let mut bytes = Vec::new();
        let mut truncated = false;
        while let Ok(n) = pipe.read(&mut buf) {
            if n == 0 {
                break;
            }
            let count = n.min(LIMIT - bytes.len());
            bytes.extend_from_slice(&buf[..count]);
            truncated |= count != n;
        }
        let mut s = String::from_utf8_lossy(&bytes).into_owned();
        if truncated {
            s.push_str("\n[Output limited to 64 KiB]\n")
        }
        s
    })
}
pub struct Approval {
    pub id: u64,
    dir: PathBuf,
    cargo: PathBuf,
    args: Vec<String>,
    label: String,
    copy: Option<tempfile::TempDir>,
}
impl Approval {
    pub fn new(dir: &Path, filter: String, id: u64) -> Result<Self> {
        if filter.len() > 100
            || !filter
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == ':' || c == '_')
        {
            return Err("Use a Rust test name such as tests::sum".into());
        }

        if !dir.join("Cargo.toml").is_file() {
            let node =
                PathBuf::from(std::env::var_os("ProgramFiles").ok_or("Missing Program Files")?)
                    .join("nodejs/node.exe");
            let python =
                PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Missing LocalAppData")?)
                    .join("Programs/Python");
            let (cargo, label, args) =
                if dir.join("package.json").is_file() || dir.join("cli.js").is_file() {
                    let mut args = vec!["--test".to_string()];
                    if !filter.is_empty() {
                        args.push(format!("--test-name-pattern={filter}"))
                    }
                    (node, "node", args)
                } else {
                    let py = std::fs::read_dir(python)
                        .map_err(|_| "Python runtime unavailable")?
                        .flatten()
                        .map(|e| e.path().join("python.exe"))
                        .find(|p| p.is_file())
                        .ok_or("Install Python or open a Cargo or Node project")?;
                    let mut args = vec![
                        "-I".into(),
                        "-m".into(),
                        "unittest".into(),
                        "discover".into(),
                    ];
                    if !filter.is_empty() {
                        args.push("-k".into());
                        args.push(filter)
                    }
                    (py, "python", args)
                };
            if !cargo.is_file() {
                return Err(format!("{label} is unavailable"));
            }
            return Ok(Self {
                id,
                dir: dir.to_owned(),
                cargo,
                args,
                label: label.into(),
                copy: None,
            });
        }
        let cargo = PathBuf::from(std::env::var_os("USERPROFILE").ok_or("Cannot locate Cargo")?)
            .join(".cargo/bin/cargo.exe");
        if !cargo.is_file() {
            return Err("Install the Rust toolchain using rustup".into());
        }
        let mut args = vec![
            "test".into(),
            "--locked".into(),
            "--offline".into(),
            "--lib".into(),
        ];
        if !filter.is_empty() {
            args.push(filter)
        }
        Ok(Self {
            id,
            dir: dir.to_owned(),
            cargo,
            args,
            label: "cargo".into(),
            copy: None,
        })
    }
    pub fn isolate(mut self, copy: tempfile::TempDir, prefix: &str) -> Self {
        self.dir = copy.path().join(prefix);
        self.copy = Some(copy);
        self
    }
    pub fn description(&self) -> String {
        format!(
            "{} {}\n{}\n{}",
            self.label,
            self.args.join(" "),
            self.dir.display(),
            if self.copy.is_some() {
                "Proposal copy (indexed UTF-8 files only)"
            } else {
                "Working tree"
            }
        )
    }
    pub fn start(self) -> Result<Run> {
        let mut child = Command::new(self.cargo)
            .args(self.args)
            .current_dir(self.dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .group()
            .kill_on_drop(true)
            .creation_flags(0x08000000)
            .spawn()
            .map_err(|_| "Could not start the test program")?;
        let out = child.inner().stdout.take().ok_or("Missing output pipe")?;
        let err = child.inner().stderr.take().ok_or("Missing error pipe")?;
        Ok(Run {
            _copy: self.copy,
            child,
            readers: vec![drain(out), drain(err)],
            start: Instant::now(),
        })
    }
}
pub struct Run {
    _copy: Option<tempfile::TempDir>,
    child: GroupChild,
    readers: Vec<JoinHandle<String>>,
    start: Instant,
}
impl Run {
    pub fn poll(&mut self) -> Option<String> {
        if self.start.elapsed() > Duration::from_secs(180) {
            return Some("Timed out after 3 minutes".into());
        }
        match self.child.try_wait() {
            Ok(None) => None,
            Err(_) => Some("Could not check child process".into()),
            Ok(Some(status)) => Some(format!(
                "{} · exit {}",
                if status.success() { "Passed" } else { "Failed" },
                status
                    .code()
                    .map_or_else(|| "unknown".into(), |c| c.to_string())
            )),
        }
    }
    pub fn finish(mut self) -> String {
        let _ = self.child.kill();
        let _ = self.child.wait();
        self.readers
            .drain(..)
            .filter_map(|r| r.join().ok())
            .collect::<Vec<_>>()
            .join("\n")
    }
}
impl Drop for Run {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        for t in self.readers.drain(..) {
            let _ = t.join();
        }
    }
}
#[test]
fn reject_arguments() {
    for arg in ["--all", "foo;bar", "a b", "../test"] {
        assert!(Approval::new(Path::new("."), arg.into(), 1).is_err())
    }
}
