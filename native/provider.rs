#![forbid(unsafe_code)]
use crate::db::Result;
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Read, Write},
    os::windows::process::CommandExt,
    process::{Child, Command, Stdio},
    sync::mpsc::{Receiver, sync_channel},
    thread,
};
pub enum Event {
    Activity(String),
    Proposal(crate::review::Batch, String),
    Text(String),
    Done(String),
    Models(Vec<mata_shared::Model>),
    Failed(String),
}
pub struct Request {
    pub events: Receiver<Event>,
    child: Option<Child>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    reader: Option<thread::JoinHandle<()>>,
}
impl Drop for Request {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Release);
        if let Some(child) = &mut self.child {
            let _ = child.kill();
            let _ = child.wait();
        }
        // Release a producer blocked on the bounded channel before joining.
        self.events = sync_channel(1).1;
        if let Some(worker) = self.reader.take() {
            let _ = worker.join();
        }
    }
}
impl Request {
    pub fn worker(
        f: impl FnOnce(
            &std::sync::atomic::AtomicBool,
            &std::sync::mpsc::SyncSender<Event>,
        ) -> Result<Event>
        + Send
        + 'static,
    ) -> Self {
        let (tx, events) = sync_channel(64);
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let cancel = stop.clone();
        let reader = thread::spawn(move || {
            let result = f(&cancel, &tx);
            let _ = tx.send(result.unwrap_or_else(Event::Failed));
        });
        Self {
            child: None,
            events,
            stop,
            reader: Some(reader),
        }
    }
    pub fn start(port: u16, payload: Option<Value>) -> Result<Self> {
        let chat = payload.is_some();
        let endpoint = if chat { "chat/completions" } else { "models" };
        let mut cmd = Command::new(r"C:\Windows\System32\curl.exe");
        cmd.creation_flags(0x08000000).args([
            "-q",
            "--noproxy",
            "*",
            "--fail",
            "--silent",
            "--no-buffer",
            "--connect-timeout",
            "3",
            "--max-time",
            if chat { "600" } else { "8" },
        ]);
        if chat {
            cmd.args([
                "-H",
                "Content-Type: application/json",
                "--data-binary",
                "@-",
            ]);
        }
        let mut child = cmd
            .arg(format!("http://127.0.0.1:{port}/v1/{endpoint}"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "Windows curl unavailable")?;
        let (tx, events) = sync_channel(64);
        let mut input = child.stdin.take().ok_or("Missing input")?;
        let output = child.stdout.take().ok_or("Missing stream")?;
        let mut req = Self {
            events,
            child: Some(child),
            stop: Default::default(),
            reader: None,
        };
        req.reader = Some(thread::spawn(move || {
            let run = || -> Result<Event> {
                if let Some(body) = payload {
                    serde_json::to_writer(&mut input, &body).map_err(|_| "Request disconnected")?;
                    input.flush().map_err(|_| "Connection lost")?;
                    drop(input);
                    decode(BufReader::new(output), |s| tx.send(Event::Text(s)).is_ok())
                        .map(Event::Done)
                } else {
                    drop(input);
                    let v: Value = serde_json::from_reader(output.take(1024 * 1024)).map_err(
                        |_| "Start a local OpenAI-compatible server and check its port.",
                    )?;
                    let names = discover(&v)?;
                    if names.is_empty() {
                        return Err("No models found. Load a model first.".into());
                    }
                    Ok(Event::Models(names))
                }
            };
            let _ = tx.send(run().unwrap_or_else(Event::Failed));
        }));
        Ok(req)
    }
}
fn decode(mut reader: impl BufRead, mut emit: impl FnMut(String) -> bool) -> Result<String> {
    let start = std::time::Instant::now();
    let mut first = None;
    let mut prompt = None;
    let mut generated = None;
    let mut rate = None;
    let mut line = String::new();
    let mut total = 0;
    loop {
        line.clear();
        let n = reader
            .by_ref()
            .take(262145)
            .read_line(&mut line)
            .map_err(|_| "Invalid model stream")?;
        if n == 0 {
            return Err("Stream interrupted. Check the server and model.".into());
        }
        total += n;
        if n > 262144 || total > 16 * 1024 * 1024 {
            return Err("Stream exceeded size limit".into());
        }
        let Some(data) = line.strip_prefix("data:") else {
            continue;
        };
        if data.trim() == "[DONE]" {
            let mut info = format!("Elapsed {:.2} s", start.elapsed().as_secs_f64());
            if let Some(ms) = first {
                info.push_str(&format!(" · first text {ms} ms"))
            }
            if let (Some(p), Some(g)) = (prompt, generated) {
                info.push_str(&format!("\n{p} input · {g} output tokens"))
            }
            if let Some(r) = rate {
                info.push_str(&format!(" · {r:.1} tokens/s"))
            }
            return Ok(info);
        }
        let obj: Value = serde_json::from_str(data).map_err(|_| "Malformed response")?;
        if let Some(n) = obj["usage"]["prompt_tokens"].as_u64() {
            prompt = Some(n)
        }
        if let Some(n) = obj["usage"]["completion_tokens"].as_u64() {
            generated = Some(n)
        }
        if let Some(n) = obj["timings"]["predicted_per_second"].as_f64() {
            rate = Some(n)
        }
        if obj["choices"][0]["finish_reason"] == "length" {
            return Err("Response truncated. Reduce context or split this task.".into());
        }
        if obj.get("error").is_some() {
            return Err("Model rejected request".into());
        }
        if let Some(text) = obj["choices"][0]["delta"]["content"].as_str()
            && !text.is_empty()
        {
            first.get_or_insert(start.elapsed().as_millis());
            if text.contains('\0') || !emit(text.to_owned()) {
                return Err("Invalid text or stopped".into());
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fragmented() {
        let mut s = String::new();
        let data = "data: {\"choices\":[{\"delta\":{\"content\":\"🌵\"}}]}\r\n\r\ndata: [DONE]\n";
        decode(BufReader::with_capacity(1, data.as_bytes()), |t| {
            s.push_str(&t);
            true
        })
        .unwrap();
        assert_eq!(s, "🌵");
        assert!(decode("data: {}\n".as_bytes(), |_| true).is_err());
        assert!(decode("data: bad\n".as_bytes(), |_| true).is_err());
    }
}

fn discover(v: &Value) -> Result<Vec<mata_shared::Model>> {
    let ok =
        |name: &&str| !name.is_empty() && name.len() < 256 && !name.chars().any(char::is_control);
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for row in v["data"]
        .as_array()
        .ok_or("Expected a local model list")?
        .iter()
        .take(100)
    {
        let Some(id) = row["id"].as_str().filter(ok) else {
            continue;
        };
        if !seen.insert(id.to_owned()) {
            continue;
        }
        let alias = row["aliases"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .find(|v| *v == "mata-local")
            .unwrap_or(id);
        out.push(mata_shared::Model {
            id: id.into(),
            request: alias.into(),
            status: row["status"]["value"]
                .as_str()
                .unwrap_or("available")
                .chars()
                .take(32)
                .collect(),
            context: row["meta"]["n_ctx"].as_u64(),
            provider: row["owned_by"]
                .as_str()
                .unwrap_or("local")
                .chars()
                .take(60)
                .collect(),
        });
    }
    Ok(out)
}
#[test]
fn aliases_are_not_competitors() {
    let models=discover(&serde_json::json!({"data":[{"id":"Qwen/Qwen3-4B-GGUF:Q4_K_M","aliases":["mata-local","local-2"]}]})).unwrap();
    assert_eq!(models.len(), 1);
    assert_eq!(models[0].request, "mata-local");
    assert_eq!(models[0].label(), "Qwen3 · 4B");
    assert_eq!(models[0].quant(), "Q4_K_M");
}
