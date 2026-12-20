//! Read metadata without mapping model tensors. Never execute model-provided code.
#![forbid(unsafe_code)]
use crate::db::Result;
use mata_shared::Entry;
use std::{
    fs::File,
    io::{BufReader, Read},
    path::Path,
};
const LIMIT: u64 = 128 * 1024 * 1024;
struct Header {
    reader: BufReader<File>,
    remaining: u64,
}
impl Header {
    fn take(&mut self, n: u64) -> Result<()> {
        self.remaining = self
            .remaining
            .checked_sub(n)
            .ok_or("GGUF metadata too large or truncated")?;
        Ok(())
    }
    fn fixed<const N: usize>(&mut self) -> Result<[u8; N]> {
        self.take(N as u64)?;
        let mut bytes = [0; N];
        self.reader
            .read_exact(&mut bytes)
            .map_err(|_| "Truncated GGUF header")?;
        Ok(bytes)
    }
    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.fixed()?))
    }
    fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.fixed()?))
    }
    fn skip(&mut self, n: u64) -> Result<()> {
        self.take(n)?;
        self.reader
            .seek_relative(n as i64)
            .map_err(|_| "Invalid metadata offset".into())
    }
    fn string(&mut self) -> Result<String> {
        let n = self.u64()?;
        if n > 65536 {
            return Err("Invalid GGUF metadata length".into());
        }
        self.take(n)?;
        let mut buf = vec![0; n as usize];
        self.reader
            .read_exact(&mut buf)
            .map_err(|_| "Truncated metadata")?;
        String::from_utf8(buf).map_err(|_| "Invalid UTF-8 metadata".into())
    }
    fn value(&mut self, ty: u32, n: u64) -> Result<()> {
        let width = match ty {
            0 | 1 | 7 => 1,
            2 | 3 => 2,
            4..=6 => 4,
            10..=12 => 8,
            8 => {
                if n > 2_000_000 {
                    return Err("Metadata array too large".into());
                }
                for _ in 0..n {
                    let len = self.u64()?;
                    self.skip(len)?
                }
                return Ok(());
            }
            9 if n == 1 => {
                let subtype = self.u32()?;
                let count = self.u64()?;
                if subtype == 9 {
                    return Err("Nested arrays unsupported".into());
                }
                return self.value(subtype, count);
            }
            _ => return Err("Unsupported GGUF value type".into()),
        };
        self.skip(n.checked_mul(width).ok_or("Invalid metadata length")?)
    }
}
pub fn inspect(path: &Path) -> Result<Entry> {
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("gguf"))
    {
        return Err("Choose a local GGUF file.".into());
    }
    let file = File::open(path).map_err(|_| "Model file missing or unreadable")?;
    let meta = file.metadata().map_err(|_| "Cannot stat model file")?;
    if !meta.is_file() {
        return Err("Expected a regular GGUF file".into());
    }
    let bytes = meta.len();
    let mut h = Header {
        reader: BufReader::new(file),
        remaining: bytes.min(LIMIT),
    };
    if &h.fixed::<4>()? != b"GGUF" || !matches!(h.u32()?, 2 | 3) {
        return Err("Expected a GGUF v2 or v3 header".into());
    }
    let tensors = h.u64()?;
    let count = h.u64()?;
    if !(1..=1_000_000).contains(&tensors) || count > 65536 {
        return Err("Invalid GGUF tensor or metadata count".into());
    }
    let mut entry = Entry {
        bytes,
        name: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        path: path.to_string_lossy().into_owned(),
        ..Default::default()
    };
    for _ in 0..count {
        let key = h.string()?;
        let ty = h.u32()?;
        match (key.as_str(), ty) {
            ("general.name", 8) => {
                let name = h.string()?;
                if !name.is_empty() {
                    entry.name = name.chars().filter(|c| !c.is_control()).take(128).collect()
                }
            }
            ("general.architecture", 8) => entry.architecture = h.string()?,
            ("split.count", 2) => {
                if u16::from_le_bytes(h.fixed()?) > 1 {
                    return Err("Split GGUF detected. Import a merged file.".into());
                }
            }
            ("split.count", 4) => {
                if h.u32()? > 1 {
                    return Err("Split GGUF detected. Import a merged file.".into());
                }
            }
            (_, 4) if key.ends_with(".context_length") => entry.context = u64::from(h.u32()?),
            _ => h.value(ty, 1)?,
        }
    }
    if entry.architecture.is_empty() || entry.architecture.len() > 96 {
        return Err("Missing or unsupported architecture metadata".into());
    }
    let mut end = 0;
    for _ in 0..tensors {
        let n = h.u64()?;
        h.skip(n)?;
        let dims = h.u32()?;
        if !(1..=4).contains(&dims) {
            return Err("Invalid tensor dimensions".into());
        }
        h.skip(u64::from(dims) * 8 + 4)?;
        end = end.max(h.u64()?);
    }
    if end >= bytes - (bytes.min(LIMIT) - h.remaining) {
        return Err("Truncated model tensor data".into());
    }
    Ok(entry)
}
#[test]
fn malformed() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("broken.gguf");
    assert!(inspect(&p).is_err());
    for data in [
        b"not gguf".as_slice(),
        b"GGUF\x03\0\0\0",
        b"GGUF\x03\0\0\0\xff\xff\xff\xff\xff\xff\xff\xff",
    ] {
        std::fs::write(&p, data).unwrap();
        assert!(inspect(&p).is_err());
    }
}
