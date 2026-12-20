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
    Text(String),
    Done,
    Models(Vec<String>),
    Failed(String),
}
pub struct Request {
    pub events: Receiver<Event>,
    child: Child,
    reader: Option<thread::JoinHandle<()>>,
}
impl Drop for Request {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        // Release a producer blocked on the bounded channel before joining.
        self.events = sync_channel(1).1;
        if let Some(worker) = self.reader.take() {
            let _ = worker.join();
        }
    }
}
impl Request {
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
        let child = cmd
            .arg(format!("http://127.0.0.1:{port}/v1/{endpoint}"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "Windows curl unavailable")?;
        let (tx, events) = sync_channel(64);
        let mut req = Self {
            events,
            child,
            reader: None,
        };
        let mut input = req.child.stdin.take().ok_or("Missing input")?;
        let output = req.child.stdout.take().ok_or("Missing stream")?;
        req.reader = Some(thread::spawn(move || {
            let run = || -> Result<Event> {
                if let Some(body) = payload {
                    serde_json::to_writer(&mut input, &body).map_err(|_| "Request disconnected")?;
                    input.flush().map_err(|_| "Connection lost")?;
                    drop(input);
                    decode(BufReader::new(output), |s| tx.send(Event::Text(s)).is_ok())?;
                    Ok(Event::Done)
                } else {
                    drop(input);
                    let v: Value = serde_json::from_reader(output.take(1024 * 1024)).map_err(
                        |_| "Start a local OpenAI-compatible server and check its port.",
                    )?;
                    let names: Vec<_> = v["data"]
                        .as_array()
                        .ok_or("Expected a model list")?
                        .iter()
                        .flat_map(|m| {
                            m["aliases"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(Value::as_str)
                                .chain(m["id"].as_str())
                        })
                        .filter(|s| {
                            !s.is_empty() && s.len() < 256 && !s.chars().any(char::is_control)
                        })
                        .take(100)
                        .map(str::to_owned)
                        .collect();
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
fn decode(mut reader: impl BufRead, mut emit: impl FnMut(String) -> bool) -> Result<()> {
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
            return Ok(());
        }
        let obj: Value = serde_json::from_str(data).map_err(|_| "Malformed response")?;
        if obj["choices"][0]["finish_reason"] == "length" {
            return Err("Response truncated. Reduce context or split this task.".into());
        }
        if obj.get("error").is_some() {
            return Err("Model rejected request".into());
        }
        if let Some(text) = obj["choices"][0]["delta"]["content"].as_str()
            && !text.is_empty()
            && (text.contains('\0') || !emit(text.to_owned()))
        {
            return Err("Invalid text or stopped".into());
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
