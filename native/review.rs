#![forbid(unsafe_code)]
use crate::{db::Result, source::read};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};
pub struct FileVersion {
    path: PathBuf,
    text: String,
}
pub struct Change {
    original: FileVersion,
    updated: String,
    pub preview: String,
}
fn check(path: &Path) -> Result<()> {
    let name = path.to_str().ok_or("Unsupported file name")?;
    if name.starts_with('\\')
        || !path.is_absolute()
        || name.chars().skip(2).any(|c| c == ':')
        || path
            .components()
            .any(|c| c.as_os_str().to_string_lossy().starts_with('.'))
    {
        return Err("Select a local source file outside hidden folders".into());
    }
    for item in path.ancestors() {
        let metadata = fs::symlink_metadata(item).map_err(|_| "Cannot inspect source path")?;
        if metadata.file_attributes() & 0x400 != 0 {
            return Err("Links and junctions are unsupported".into());
        }
    }
    Ok(())
}
impl FileVersion {
    pub fn open(path: PathBuf) -> Result<Self> {
        check(&path)?;
        let text = read(&path)?;
        Ok(Self { path, text })
    }
    pub fn prompt(&self, task: &str) -> String {
        format!(
            "{}\n\nFile: {}\n{}\n\nPropose one changed line. Reply only with JSON {{\"line\":1,\"replacement\":\"new line including indentation\"}}. Use a 1-based line number. No commands.",
            task,
            self.path.file_name().unwrap_or_default().to_string_lossy(),
            self.text
        )
    }
    pub fn review(self, response: &str) -> Result<Change> {
        let obj: serde_json::Value = serde_json::from_str(response.trim())
            .map_err(|_| "Expected a JSON edit. Nothing was applied.")?;
        let line = obj["line"]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .filter(|n| *n > 0)
            .ok_or("Invalid line")?;
        let new = obj["replacement"]
            .as_str()
            .filter(|s| s.len() <= 400 && !s.chars().any(forbidden))
            .ok_or("Expected one short replacement line")?;
        if obj.as_object().is_none_or(|o| o.len() != 2) {
            return Err("Unexpected fields in edit".into());
        }
        let old = self.text.lines().nth(line - 1).ok_or("Line outside file")?;
        if old == new || old.len() > 400 || old.chars().any(forbidden) {
            return Err("Unchanged or unsupported line".into());
        }
        let start = self
            .text
            .split_inclusive('\n')
            .take(line - 1)
            .map(str::len)
            .sum::<usize>();
        let mut updated = self.text.clone();
        updated.replace_range(start..start + old.len(), new);
        let preview = format!(
            "{}\nLine {}\n\n− {}\n+ {}\n\nTrust this file and apply this change?",
            self.path.display(),
            line,
            old,
            new
        );
        Ok(Change {
            original: self,
            updated,
            preview,
        })
    }
}
fn forbidden(c: char) -> bool {
    (c.is_control() && c != '\t') || matches!(c,'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
}
impl Change {
    pub fn apply(&mut self) -> Result<()> {
        let path = &self.original.path;
        check(path)?;
        let temp = path.with_file_name(format!(".mata-{}.tmp", std::process::id()));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)
            .map_err(|_| "Cannot stage edit")?;
        let result = (|| {
            file.write_all(self.updated.as_bytes())
                .and_then(|_| file.sync_all())
                .map_err(|_| "Cannot save staged edit")?;
            drop(file);
            check(path)?;
            if read(path)? != self.original.text {
                return Err("File changed. Review the latest version.".into());
            }
            if read(&temp)? != self.updated {
                return Err("Staged edit changed".into());
            }
            crate::replace::replace(path, &temp).map_err(|_| "Cannot replace source file")?;
            std::mem::swap(&mut self.original.text, &mut self.updated);
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(temp);
        }
        result
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn review_conflict_undo() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("mata-review-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("main.rs");
        let other = dir.join("dirty");
        fs::write(&other, "unchanged").unwrap();
        fs::write(&path, "a\r\nb\r\n").unwrap();
        let file = || FileVersion::open(path.clone());
        for bad in [
            r#"{"line":0,"replacement":"x"}"#,
            r#"{"line":2,"replacement":"x","path":"dirty"}"#,
            r#"{"line":2,"replacement":"x\ny"}"#,
        ] {
            assert!(file()?.review(bad).is_err());
        }
        let mut patch = file()?.review(r#"{"line":2,"replacement":"c"}"#)?;
        patch.apply()?;
        assert_eq!(read(&path)?, "a\r\nc\r\n");
        patch.apply()?;
        assert_eq!(read(&path)?, "a\r\nb\r\n");
        fs::write(&path, "new").unwrap();
        assert!(patch.apply().is_err());
        assert_eq!(read(&path)?, "new");
        assert_eq!(read(&other)?, "unchanged");
        fs::remove_file(path).unwrap();
        fs::remove_file(other).unwrap();
        fs::remove_dir(dir).unwrap();
        Ok(())
    }
}
