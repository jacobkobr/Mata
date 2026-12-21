//! Explicit user console. No agent or provider code has an input handle.
#![forbid(unsafe_code)]
use crate::db::Result;
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::{
    io::{Read, Write},
    path::Path,
    sync::mpsc::{Receiver, SyncSender, sync_channel},
    thread,
};
pub struct Console {
    child: Box<dyn Child + Send + Sync>,
    control: Box<dyn MasterPty + Send>,
    input: SyncSender<String>,
    output: Receiver<Vec<u8>>,
}
fn size(rows: u16, cols: u16) -> PtySize {
    PtySize {
        rows: rows.clamp(2, 160),
        cols: cols.clamp(8, 480),
        pixel_width: 0,
        pixel_height: 0,
    }
}
const PROFILES: [(&str, &str); 3] = [
    ("PowerShell 7", r"C:\Program Files\PowerShell\7\pwsh.exe"),
    (
        "Windows PowerShell",
        r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
    ),
    ("Command Prompt", r"C:\Windows\System32\cmd.exe"),
];
pub fn profiles() -> Vec<String> {
    PROFILES
        .iter()
        .filter(|(_, exe)| Path::new(exe).is_file())
        .map(|(name, _)| name.to_string())
        .collect()
}
impl Console {
    pub fn start(dir: &Path, profile: &str) -> Result<Self> {
        let pair = native_pty_system()
            .openpty(size(15, 100))
            .map_err(|_| "Windows ConPTY unavailable")?;
        let (_, exe) = PROFILES
            .iter()
            .find(|(name, exe)| *name == profile && Path::new(exe).is_file())
            .ok_or("Shell unavailable. Select an installed profile.")?;
        let mut command = CommandBuilder::new(*exe);
        if profile == "Command Prompt" {
            command.args(["/d", "/q"])
        } else {
            command.args(["-NoLogo", "-NoProfile"])
        }
        command.cwd(dir);
        let mut read = pair
            .master
            .try_clone_reader()
            .map_err(|_| "Terminal reader unavailable")?;
        let mut write = pair
            .master
            .take_writer()
            .map_err(|_| "Terminal input unavailable")?;
        let child = pair
            .slave
            .spawn_command(command)
            .map_err(|e| format!("Cannot start shell: {e}"))?;
        drop(pair.slave);
        let (tx, output) = sync_channel(24);
        let (input, rx) = sync_channel::<String>(64);
        let mut initial = Some(input.clone());
        thread::spawn(move || {
            let mut data = [0; 8192];
            let mut first = true;
            while let Ok(n) = read.read(&mut data) {
                // ConPTY requests the cursor location before starting the shell.
                // A fresh console has no inherited scrollback and starts at 1,1.
                if first && &data[..n] == b"\x1b[6n" {
                    first = false;
                    if let Some(tx) = initial.take() {
                        let _ = tx.try_send("\x1b[1;1R".into());
                    }
                    continue;
                }
                first = false;
                initial.take();
                if n == 0 || tx.send(data[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        thread::spawn(move || {
            for s in rx {
                if write
                    .write_all(s.as_bytes())
                    .and_then(|_| write.flush())
                    .is_err()
                {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            control: pair.master,
            input,
            output,
        })
    }
    pub fn write(&self, data: String) -> Result<()> {
        if data.len() > 65536 {
            return Err("Paste fewer than 64 KiB at a time.".into());
        }
        self.input
            .try_send(data)
            .map_err(|_| "Terminal busy or closed".into())
    }
    pub fn resize(&self, rows: u16, cols: u16) -> Result<()> {
        self.control
            .resize(size(rows, cols))
            .map_err(|_| "Cannot resize terminal".into())
    }
    pub fn poll(&mut self) -> (Vec<u8>, Option<String>) {
        let bytes: Vec<_> = self.output.try_iter().take(4).flatten().collect();
        let exit = if bytes.is_empty() {
            self.child.try_wait().ok().flatten().map(|s| s.to_string())
        } else {
            None
        };
        (bytes, exit)
    }
}
impl Drop for Console {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
