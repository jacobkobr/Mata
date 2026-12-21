//! Opt-in public Hub catalog. No provider requests, account tokens or repo code.
#![forbid(unsafe_code)]
use crate::db::{Db, Result};
use mata_shared::{Catalog, CatalogAction, Variant, View};
use reqwest::{
    Url,
    blocking::Client,
    header::{CONTENT_RANGE, RANGE},
    redirect::Policy,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        mpsc::{self, Receiver, TryRecvError},
    },
    time::Duration,
};
const SITE: &str = "https://huggingface.co";
const MAX: u64 = 96 * 1024 * 1024 * 1024;
const DISK: &str = "Cannot write to the profile model folder. Check available space.";
const STOPPED: &str = "Cancelled. Select the same file to resume a partial download.";
const BAD: &str = "Unexpected Hub response. Try a public, single-file GGUF repository.";
#[derive(Default)]
struct Progress {
    stop: AtomicBool,
    bytes: AtomicU64,
}
impl Progress {
    fn check(&self) -> Result<()> {
        if self.stop.load(Relaxed) {
            Err(STOPPED.into())
        } else {
            Ok(())
        }
    }
}
enum Output {
    List(Catalog),
    File(PathBuf),
}
struct Job {
    rx: Receiver<Result<Output>>,
    progress: Arc<Progress>,
}
pub struct Hub {
    dir: Option<PathBuf>,
    job: Option<Job>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.progress.stop.store(true, Relaxed)
    }
}
impl Hub {
    pub fn new(db: &Db) -> Result<Self> {
        let path = db.sql("PRAGMA database_list")?;
        let dir = path
            .first()
            .and_then(|r| r.get(2))
            .map(Path::new)
            .filter(|p| p.is_absolute())
            .and_then(Path::parent)
            .map(|p| p.join("models"));
        Ok(Self { dir, job: None })
    }
    pub fn act(&mut self, c: &mut Catalog, op: CatalogAction) -> Result<()> {
        if let Some(job) = &self.job {
            if matches!(op, CatalogAction::Stop) {
                job.progress.stop.store(true, Relaxed);
                c.status = "Cancelling…".into();
                return Ok(());
            }
            return Err("Wait for the current transfer or cancel it.".into());
        }
        if matches!(op, CatalogAction::Stop) {
            return Ok(());
        }
        let mut file = None;
        c.bytes = 0;
        c.total = 0;
        if let CatalogAction::Download(hash) = &op {
            let entry = c
                .files
                .iter()
                .find(|f| &f.digest == hash)
                .ok_or("Select a published file.")?;
            c.total = entry.size;
            file = Some((
                self.dir.clone().ok_or(DISK)?,
                c.repo.clone(),
                c.revision.clone(),
                entry.clone(),
            ));
        }
        c.status = if file.is_some() {
            "Downloading and checking SHA-256…"
        } else {
            "Contacting huggingface.co…"
        }
        .into();
        c.busy = true;
        let (tx, rx) = mpsc::sync_channel(1);
        let progress = Arc::new(Progress::default());
        let worker = progress.clone();
        std::thread::spawn(move || {
            let result = client().and_then(|client| {
                if let Some((dir, repo, rev, item)) = file {
                    let url = format!("{SITE}/{repo}/resolve/{rev}/{}", item.name);
                    return download(&dir, &item, &worker, |offset| {
                        let mut request = client.get(&url);
                        if offset != 0 {
                            request = request.header(RANGE, format!("bytes={offset}-"))
                        }
                        let response = request.send().map_err(
                            |_| "Download unavailable. Check your connection and try again.",
                        )?;
                        let status = response.status().as_u16();
                        let range = response
                            .headers()
                            .get(CONTENT_RANGE)
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or_default();
                        let resumed = status == 206
                            && range == format!("bytes {offset}-{}/{}", item.size - 1, item.size);
                        if status != 200 && !resumed {
                            return Err(format!(
                                "Hub returned {status}. Check file availability and access."
                            ));
                        }
                        Ok((response, resumed))
                    })
                    .map(Output::File);
                }
                let q = match op {
                    CatalogAction::Search(q) | CatalogAction::Inspect(q) => q,
                    _ => return Err(BAD.into()),
                };
                browse(&client, q.trim()).map(Output::List)
            });
            let _ = tx.send(result);
        });
        self.job = Some(Job { rx, progress });
        Ok(())
    }
    pub fn poll(&mut self, db: &Db, v: &mut View) -> bool {
        let Some(job) = &self.job else { return false };
        let c = &mut v.catalog;
        let bytes = job.progress.bytes.load(Relaxed);
        let changed = bytes != c.bytes;
        c.bytes = bytes;
        let result = match job.rx.try_recv() {
            Err(TryRecvError::Empty) => return changed,
            Err(TryRecvError::Disconnected) => Err("Catalog worker interrupted.".into()),
            Ok(Ok(Output::List(_))) if job.progress.stop.load(Relaxed) => {
                Err("Search cancelled.".into())
            }
            Ok(value) => value,
        };
        self.job = None;
        c.busy = false;
        match result {
            Ok(Output::List(next)) => *c = next,
            Ok(Output::File(path)) => {
                c.status = match crate::library::register(db, &mut v.library, &path) {
                    Ok(()) => "Verified and registered. Open the library to load the model.".into(),
                    Err(e) => format!("Verified. {e}"),
                }
            }
            Err(e) => c.status = e,
        }
        true
    }
}
fn allowed(u: &Url) -> bool {
    u.scheme() == "https"
        && u.username().is_empty()
        && u.password().is_none()
        && u.port().is_none()
        && u.host_str().is_some_and(|s| {
            s == "huggingface.co" || s.ends_with(".huggingface.co") || s.ends_with(".hf.co")
        })
}
fn client() -> Result<Client> {
    Client::builder()
        .https_only(true)
        .no_proxy()
        .referer(false)
        .user_agent("Mata/0.1")
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(120))
        .redirect(Policy::custom(|a| {
            if a.previous().len() < 5 && allowed(a.url()) {
                a.follow()
            } else {
                a.stop()
            }
        }))
        .build()
        .map_err(|_| "Cannot initialize system HTTPS.".into())
}
fn safe(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 180
        && !s.starts_with('.')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}
fn repository(s: &str) -> bool {
    s.split('/').count() == 2 && s.split('/').all(safe)
}
fn parse(q: &str) -> Result<(String, Option<String>)> {
    let raw = q
        .strip_prefix("https://huggingface.co/")
        .unwrap_or(q)
        .trim_end_matches('/');
    if repository(raw) {
        return Ok((raw.into(), None));
    }
    let pieces: Vec<_> = raw.split('/').collect();
    if pieces.len() >= 5
        && matches!(pieces[2], "resolve" | "blob")
        && pieces[3] == "main"
        && pieces.iter().all(|s| safe(s))
    {
        return Ok((pieces[..2].join("/"), Some(pieces[4..].join("/"))));
    }
    Err("Paste owner/repository or a public huggingface.co file URL on main.".into())
}
fn hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| b.is_ascii_hexdigit())
}
fn browse(client: &Client, q: &str) -> Result<Catalog> {
    if q.is_empty() || q.len() > 512 || q.chars().any(char::is_control) {
        return Err("Enter a model name or repository ID.".into());
    }
    let (req, filter) = if q.contains('/') || q.contains(':') {
        let (repo, file) = parse(q.trim_end_matches("?download=true"))?;
        (
            client.get(format!("{SITE}/api/models/{repo}?blobs=true")),
            Some((repo, file)),
        )
    } else {
        (
            client.get(format!("{SITE}/api/models")).query(&[
                ("search", q),
                ("filter", "gguf"),
                ("limit", "24"),
                ("sort", "downloads"),
            ]),
            None,
        )
    };
    let response = req
        .timeout(Duration::from_secs(20))
        .send()
        .map_err(|_| "Cannot reach huggingface.co. Your local library is still available.")?;
    if !response.status().is_success() {
        return Err(format!(
            "Hub returned {}. Check the public repository name.",
            response.status()
        ));
    }
    let data: Value = serde_json::from_reader(response.take(4 * 1024 * 1024)).map_err(|_| BAD)?;
    let mut c = Catalog::default();
    if let Some((repo, file)) = filter {
        c.repo = repo;
        c.revision = data["sha"]
            .as_str()
            .filter(|s| hex(s, 40))
            .ok_or(BAD)?
            .to_owned();
        c.license = data["cardData"]["license"]
            .as_str()
            .unwrap_or("Unknown")
            .chars()
            .take(90)
            .collect();
        c.context = data["gguf"]["context_length"].as_u64();
        for entry in data["siblings"].as_array().ok_or(BAD)? {
            let name = entry["rfilename"].as_str().unwrap_or_default();
            let size = entry["size"].as_u64().unwrap_or_default();
            let digest = entry["lfs"]["sha256"].as_str().unwrap_or_default();
            if !name.to_ascii_lowercase().ends_with(".gguf")
                || name.contains("-of-")
                || !name.split('/').all(safe)
                || !(1..=MAX).contains(&size)
                || !hex(digest, 64)
                || file.as_ref().is_some_and(|s| s != name)
            {
                continue;
            }
            c.files.push(Variant {
                name: name.into(),
                size,
                digest: digest.to_ascii_lowercase(),
            })
        }
        c.files.sort_by_key(|f| f.size);
        c.files.truncate(120);
        c.status = format!(
            "{} eligible {} · single GGUF with published SHA-256",
            c.files.len(),
            if c.files.len() == 1 { "file" } else { "files" }
        );
    } else {
        c.repos = data
            .as_array()
            .ok_or(BAD)?
            .iter()
            .filter_map(|e| e["id"].as_str().filter(|s| repository(s)).map(String::from))
            .take(24)
            .collect();
        c.status = format!("{} public repositories", c.repos.len());
    }
    Ok(c)
}

fn download<R: Read>(
    dir: &Path,
    item: &Variant,
    progress: &Progress,
    fetch: impl FnOnce(u64) -> Result<(R, bool)>,
) -> Result<PathBuf> {
    progress.check()?;
    if !hex(&item.digest, 64) || !(1..=MAX).contains(&item.size) {
        return Err(BAD.into());
    }
    fs::create_dir_all(dir).map_err(|_| DISK)?;
    let path = dir.join(format!("{}.gguf", item.digest));
    let partial = dir.join(format!("{}.part", item.digest));
    let mut buffer = vec![0; 256 * 1024];
    let mut hash = Sha256::new();
    if path.exists() {
        let mut file = File::open(&path).map_err(|_| DISK)?;
        if file.metadata().map_err(|_| DISK)?.len() != item.size {
            return Err("Existing download size mismatch. The file was left untouched.".into());
        }
        loop {
            progress.check()?;
            let n = file.read(&mut buffer).map_err(|_| DISK)?;
            if n == 0 {
                break;
            }
            hash.update(&buffer[..n]);
            progress.bytes.fetch_add(n as u64, Relaxed);
        }
        if format!("{:x}", hash.finalize()) != item.digest {
            return Err("Existing file failed verification. The file was left untouched.".into());
        }
        return Ok(path);
    }
    // Never append to a pre-existing file. A resumed download streams its
    // existing prefix into a new private file and verifies the entire digest.
    if fs2::available_space(dir).map_err(|_| DISK)? < item.size + 16 * 1024 * 1024 {
        return Err(
            "Not enough disk space for the verified copy. Free the full file size plus 16 MiB."
                .into(),
        );
    }
    let mut temp = tempfile::Builder::new()
        .suffix(".gguf")
        .tempfile_in(dir)
        .map_err(|_| DISK)?;
    let prior = fs::symlink_metadata(&partial)
        .ok()
        .filter(|m| m.is_file() && m.len() < item.size)
        .map_or(0, |m| m.len());
    let (mut response, resume) = fetch(prior)?;
    if resume && prior > 0 {
        let mut input = File::open(&partial).map_err(|_| DISK)?.take(prior);
        while input.limit() > 0 {
            progress.check()?;
            let n = input.read(&mut buffer).map_err(|_| DISK)?;
            if n == 0 {
                return Err("Partial download changed. Retry.".into());
            }
            temp.write_all(&buffer[..n]).map_err(|_| DISK)?;
            hash.update(&buffer[..n]);
            progress.bytes.fetch_add(n as u64, Relaxed);
        }
    }
    let mut transfer = || -> Result<()> {
        loop {
            progress.check()?;
            let n = response
                .read(&mut buffer)
                .map_err(|_| "Download interrupted. Select the same file to resume.")?;
            let next = progress.bytes.load(Relaxed) + n as u64;
            if n == 0 {
                return if next == item.size {
                    Ok(())
                } else {
                    Err("Incomplete transfer. Select the same file to resume.".into())
                };
            }
            if next > item.size {
                return Err("Response exceeds the published file size.".into());
            }
            temp.write_all(&buffer[..n]).map_err(|_| DISK)?;
            hash.update(&buffer[..n]);
            progress.bytes.store(next, Relaxed);
        }
    };
    if let Err(err) = transfer() {
        let n = progress.bytes.load(Relaxed);
        if n > prior && n < item.size {
            temp.persist(&partial).map_err(|_| DISK)?;
        }
        return Err(err);
    }
    if format!("{:x}", hash.finalize()) != item.digest {
        if prior > 0 {
            fs::remove_file(&partial).map_err(|_| DISK)?;
        }
        return Err(
            "SHA-256 mismatch. Discarded the partial file. Retry from the beginning.".into(),
        );
    }
    temp.as_file().sync_all().map_err(|_| DISK)?;
    crate::gguf::inspect(temp.path())?;
    progress.check()?;
    temp.persist_noclobber(&path).map_err(|_| DISK)?;
    if prior > 0 {
        let _ = fs::remove_file(partial);
    }
    Ok(path)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn destinations_and_paths() {
        for url in [
            "http://huggingface.co",
            "https://example.com",
            "https://examplehuggingface.co",
            "https://huggingface.co:8000",
        ] {
            assert!(!allowed(&Url::parse(url).unwrap()))
        }
        assert!(allowed(
            &Url::parse("https://cas-bridge.xethub.hf.co/a").unwrap()
        ));
        assert!(parse("https://huggingface.co/org/model/blob/main/folder/file.gguf").is_ok());
        for q in [
            "../x",
            "user/../file",
            "owner/repo/resolve/main/../x",
            "https://example.org/a/b",
        ] {
            assert!(parse(q).is_err())
        }
    }
    #[test]
    fn stop_resume_and_corruption() -> Result<()> {
        let dir = tempfile::tempdir().unwrap();
        let payload = b"GGUFexample";
        let item = Variant {
            name: "file.gguf".into(),
            size: payload.len() as u64,
            digest: format!("{:x}", Sha256::digest(payload)),
        };
        let partial = dir.path().join(format!("{}.part", item.digest));
        let file = partial.with_extension("gguf");
        let p = Progress::default();
        p.stop.store(true, Relaxed);
        assert_eq!(
            download::<&[u8]>(dir.path(), &item, &p, |_| panic!()).unwrap_err(),
            STOPPED
        );
        let first = download(dir.path(), &item, &Progress::default(), |_| {
            Ok((&payload[..4], false))
        });
        assert!(first.unwrap_err().contains("Incomplete"));
        assert_eq!(fs::read(&partial).unwrap(), &payload[..4]);
        fs::write(&partial, b"oops").unwrap();
        let bad = download(dir.path(), &item, &Progress::default(), |offset| {
            assert_eq!(offset, 4);
            Ok((&payload[4..], true))
        });
        assert!(bad.unwrap_err().contains("SHA-256"));
        assert!(!partial.exists() && !file.exists());
        assert!(
            download(dir.path(), &item, &Progress::default(), |_| Ok((
                &payload[..],
                false
            )))
            .is_err()
        );
        assert!(!file.exists());
        Ok(())
    }
}
