//! Opt-in provider for Agent edits. No upstream process sees the original workspace path.
//! Only an isolated copy is writable. The usual review path owns every real write.
#![forbid(unsafe_code)]
use crate::{
    db::Result,
    project::Project,
    provider::{Event, Request},
    review::{Batch, Operation},
};
use command_group::{CommandGroup, GroupChild};
use reqwest::blocking::Client;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::File,
    io::{Read, copy},
    net::TcpListener,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::SyncSender,
    },
    thread::sleep,
    time::{Duration, Instant},
};

const HASH: &str = "0288c42bedd7c7694e382157f9cbb1b1ea98881b90247ba6c993eed02539cb9b";
pub struct Model {
    pub port: u16,
    pub id: String,
    pub context: u64,
}
struct Server {
    process: GroupChild,
    client: Client,
    address: String,
    password: String,
    _home: tempfile::TempDir,
}
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}
impl Server {
    fn launch(bin: &Path, dir: &Path, model: &Model) -> Result<Self> {
        if !bin.is_absolute() {
            return Err("Select an absolute path to the verified Windows agent.".into());
        }
        let mut file = File::options()
            .read(true)
            .share_mode(1)
            .open(bin)
            .map_err(|_| "Cannot open the local coding service.")?;
        let mut hash = Sha256::new();
        copy(&mut file, &mut hash).map_err(|_| "Cannot verify the local coding service.")?;
        if format!("{:x}", hash.finalize()) != HASH {
            return Err("The coding service does not match the tested Windows build.".into());
        }
        let home = tempfile::Builder::new()
            .prefix("mata-service-")
            .tempdir()
            .map_err(|_| "Cannot create a temporary agent profile.")?;
        let root = home.path();
        let client = Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(3))
            .build()
            .map_err(|_| "Cannot start local client.")?;
        let mut random = [0u8; 32];
        getrandom::fill(&mut random).map_err(|_| "Cannot initialize local authentication.")?;
        let password = format!("{:x}", Sha256::digest(random));
        let provider = json!({"providers":{"mata":{"name":"Mata","package":"@opencode/ai/providers/openai-compatible",
            "settings":{"apiKey":"local","provider":"mata","baseURL":format!("http://127.0.0.1:{}/v1",model.port)},
            "body":{"chat_template_kwargs":{"enable_thinking":false}},
            "models":{(model.id.clone()):{"name":model.id,"limit":{"context":model.context,"output":(model.context/4).min(4096)},"capabilities":{"tools":true}}}
        }}});
        let mut cmd = Command::new(bin);
        cmd.current_dir(dir)
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        for key in [
            "SystemRoot",
            "WINDIR",
            "COMSPEC",
            "PATHEXT",
            "NUMBER_OF_PROCESSORS",
            "PROCESSOR_ARCHITECTURE",
        ] {
            if let Some(val) = std::env::var_os(key) {
                cmd.env(key, val);
            }
        }
        cmd.env("PATH", r"C:\Windows\System32");
        for key in [
            "HOME",
            "USERPROFILE",
            "APPDATA",
            "LOCALAPPDATA",
            "TEMP",
            "TMP",
            "OPENCODE_TEST_HOME",
        ] {
            cmd.env(key, root);
        }
        for key in ["CACHE", "STATE", "DATA", "CONFIG"] {
            cmd.env(format!("XDG_{key}_HOME"), root.join(key));
        }
        for key in [
            "MODELS_FETCH",
            "AUTOUPDATE",
            "LSP_DOWNLOAD",
            "FILEWATCHER",
            "PROJECT_CONFIG",
            "CLAUDE_CODE",
            "EXTERNAL_SKILLS",
            "SHARE",
        ] {
            cmd.env(format!("OPENCODE_DISABLE_{key}"), "true");
        }
        let port = TcpListener::bind(("127.0.0.1", 0))
            .and_then(|s| s.local_addr())
            .map_err(|_| "No free local port.")?
            .port();
        cmd.env("OPENCODE_CONFIG_DIR", root.join("config"))
            .env("OPENCODE_DB", root.join("db.sqlite"))
            .env("OPENCODE_PASSWORD", &password)
            .env("OPENCODE_CONFIG_CONTENT", provider.to_string())
            .args([
                "serve",
                "--hostname",
                "127.0.0.1",
                "--port",
                &port.to_string(),
            ]);
        let process = cmd
            .group()
            .creation_flags(0x08000000)
            .kill_on_drop(true)
            .spawn()
            .map_err(|_| "Cannot launch the local coding service.")?;
        Ok(Self {
            process,
            client,
            address: format!("http://127.0.0.1:{port}/api"),
            password,
            _home: home,
        })
    }
    fn call(&self, path: &str, data: Option<Value>) -> Result<Value> {
        let url = format!("{}/{path}", self.address);
        let req = match data {
            Some(body) => self
                .client
                .post(url)
                .header("Content-Type", "application/json")
                .body(body.to_string()),
            None => self.client.get(url),
        };
        let response = req
            .basic_auth("opencode", Some(&self.password))
            .send()
            .map_err(|_| "Local coding service unavailable.")?;
        if !response.status().is_success() {
            return Err(format!(
                "Coding service request failed ({}).",
                response.status()
            ));
        }
        if response.status().as_u16() == 204 {
            return Ok(Value::Null);
        }
        serde_json::from_reader(response.take(4 * 1024 * 1024))
            .map_err(|_| "Invalid or oversized response from local coding service.".into())
    }
    fn run(
        &mut self,
        model: &Model,
        prompt: &str,
        stop: &AtomicBool,
        tx: &SyncSender<Event>,
    ) -> Result<String> {
        let start = Instant::now();
        loop {
            if stop.load(Ordering::Acquire) {
                return Err("Stopped".into());
            }
            if let Ok(info) = self.call("info", None) {
                if info["version"] != "2.6.6" || info["pid"] != self.process.inner().id() {
                    return Err("Unexpected local service identity.".into());
                }
                break;
            }
            if start.elapsed() > Duration::from_secs(20) {
                return Err("The local coding service took too long to start.".into());
            }
            sleep(Duration::from_millis(100));
        }
        let session=self.call("session",Some(json!({"title":"Mata","model":{"id":model.id,"providerID":"mata"},
            "permissions":[{"action":"*","resource":"*","effect":"deny"},
            {"action":"read","resource":"*","effect":"allow"},{"action":"glob","resource":"*","effect":"allow"},
            {"action":"grep","resource":"*","effect":"allow"},{"action":"edit","resource":"*","effect":"allow"},
            {"action":"external_directory","resource":"*","effect":"deny"}]})))?;
        let sid = session["data"]["id"]
            .as_str()
            .filter(|s| {
                s.starts_with("ses_") && s.bytes().all(|b| b == b'_' || b.is_ascii_alphanumeric())
            })
            .ok_or("No local session ID.")?;
        let path = format!("session/{sid}");
        self.call(&format!("{path}/prompt"), Some(json!({"text":prompt})))?;
        let mut seen = BTreeSet::new();
        loop {
            if stop.load(Ordering::Acquire) || start.elapsed() > Duration::from_secs(300) {
                let _ = self.call(&format!("{path}/interrupt"), Some(json!({})));
                return Err("Coding service stopped or timed out.".into());
            }
            let page = self.call(&format!("{path}/message"), None)?;
            let rows = page["data"]
                .as_array()
                .ok_or("No local session messages.")?;
            for row in rows.iter().rev().filter(|r| r["type"] == "assistant") {
                let mut answer = String::new();
                for item in row["content"]
                    .as_array()
                    .ok_or("Invalid response content.")?
                {
                    if item["type"] == "tool" && seen.insert(item["id"].to_string()) {
                        let name = item["name"].as_str().unwrap_or("tool");
                        if !matches!(
                            name,
                            "read" | "glob" | "grep" | "edit" | "write" | "apply_patch"
                        ) {
                            return Err(format!(
                                "Unavailable tool {name}. No workspace edits made."
                            ));
                        }
                        let _ = tx.try_send(Event::Activity(format!("Proposal copy · {name}")));
                    }
                    if item["type"] == "text" {
                        answer.push_str(item["text"].as_str().unwrap_or_default())
                    }
                }
                match row["finish"].as_str() {
                    Some("stop") => return Ok(answer),
                    Some("tool-calls") | None => {}
                    _ => {
                        return Err(
                            "The model did not complete the proposal. Try a smaller request."
                                .into(),
                        );
                    }
                }
            }
            sleep(Duration::from_millis(350));
        }
    }
}

fn snapshot(root: &Path) -> Result<BTreeMap<String, String>> {
    let p = Project::open(root.into())?;
    let mut bytes = 0;
    p.paths
        .iter()
        .map(|path| {
            let data = p.read(path)?;
            bytes += data.len();
            if bytes > 32 * 1024 * 1024 {
                return Err("Temporary project exceeds the proposal size limit.".into());
            }
            Ok((path.clone(), data))
        })
        .collect()
}

fn collect(
    project: &Project,
    batch: &mut Batch,
    before: BTreeMap<String, String>,
    after: BTreeMap<String, String>,
) -> Result<()> {
    let mut ops = Vec::new();
    if before.keys().any(|path| !after.contains_key(path)) {
        return Err("The service removed or excluded a file. No changes imported.".into());
    }
    for (path, content) in after {
        if let Some(old) = before.get(&path) {
            if old == &content {
                continue;
            }
            if batch.content(project, &path)? != *old {
                return Err(format!("Conflict in {path}. Your edits are intact."));
            }
            ops.push(Operation::Write { path, content });
        } else {
            ops.push(Operation::Create { path, content });
        }
    }
    if ops.is_empty() {
        return Err(
            "The agent made no reviewable edits. Try a more specific request or switch to Ask."
                .into(),
        );
    }
    batch.update(project, ops)
}
pub fn start(
    bin: PathBuf,
    project: Project,
    mut batch: Batch,
    prompt: String,
    model: Model,
) -> Request {
    Request::worker(move |stop, tx| {
        let _ = tx.try_send(Event::Activity("Preparing an isolated project copy".into()));
        let temp = batch.isolate(&project)?;
        let before = snapshot(temp.path())?;
        let mut server = Server::launch(&bin, temp.path(), &model)?;
        let _ = tx.try_send(Event::Activity("Starting local coding service".into()));
        let summary = server.run(&model, &prompt, stop, tx)?;
        drop(server);
        collect(&project, &mut batch, before, snapshot(temp.path())?)?;
        Ok(Event::Proposal(
            batch,
            if summary.trim().is_empty() {
                "Review the proposed changes.".into()
            } else {
                summary
            },
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn review_preserves_intervening_edits() -> Result<()> {
        let dir = tempfile::Builder::new()
            .prefix("review-service-")
            .tempdir()
            .unwrap();
        let p = dir.path().join("marker.txt");
        fs::write(&p, "before").unwrap();
        let project = Project::open(dir.path().into())?;
        let mut batch = Batch::default();
        let before = snapshot(&project.root)?;
        let mut after = before.clone();
        after.insert("marker.txt".into(), "proposal".into());
        after.insert("extra.txt".into(), "new".into());
        fs::write(&p, "mine").unwrap();
        assert!(collect(&project, &mut batch, before.clone(), after.clone()).is_err());
        assert!(batch.files.is_empty());
        fs::write(&p, "before").unwrap();
        collect(&project, &mut batch, before, after)?;
        assert_eq!(batch.display().len(), 2);
        assert_eq!(fs::read_to_string(&p).unwrap(), "before");
        let undo = batch.apply(&project.root, &[])?;
        assert_eq!(fs::read_to_string(&p).unwrap(), "proposal");
        fs::write(&p, "manual").unwrap();
        assert!(undo.apply(&project.root, &[]).is_err());
        assert_eq!(fs::read_to_string(&p).unwrap(), "manual");
        Ok(())
    }
}
