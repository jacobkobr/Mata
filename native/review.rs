//! A proposal is an overlay on the user's actual bytes, independent of the Git index.
#![forbid(unsafe_code)]
use crate::{
    db::Result,
    project::{Mounts, Project, resolve},
    source::read,
};
use mata_shared::{DiffFile, DiffPart};
use serde::{Deserialize, Serialize};
use similar::{DiffTag, TextDiff};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::Write,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
};

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Batch {
    #[serde(default)]
    pub mounts: Mounts,
    pub files: BTreeMap<String, Version>,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Version {
    base: Option<String>,
    after: Option<String>,
    pub parts: Vec<DiffPart>,
}
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "lowercase", deny_unknown_fields)]
pub enum Operation {
    Write {
        path: String,
        content: String,
    },
    Create {
        path: String,
        content: String,
    },
    Replace {
        path: String,
        old: String,
        new: String,
    },
    Delete {
        path: String,
    },
    Move {
        path: String,
        to: String,
    },
}
pub fn key(path: &str) -> Result<()> {
    if path.is_empty()
        || path.len() > 240
        || path.contains(['\\', ':', '?', '*', '<', '>', '|', '"'])
        || path.chars().any(char::is_control)
    {
        return Err("Invalid workspace path".into());
    }
    for p in path.split('/') {
        let stem = p.split('.').next().unwrap_or_default().to_ascii_lowercase();
        if p.is_empty()
            || p.starts_with('.')
            || p.ends_with([' ', '.'])
            || matches!(
                stem.trim(),
                "con" | "prn" | "aux" | "nul" | "id_rsa" | "id_ed25519" | "credentials" | "secrets"
            )
            || matches!(
                p.to_ascii_lowercase().as_str(),
                "target" | "node_modules" | "dist" | "build" | "vendor"
            )
            || stem.starts_with("com")
                && stem.len() == 4
                && stem.ends_with(|c: char| c.is_numeric())
            || stem.starts_with("lpt")
                && stem.len() == 4
                && stem.ends_with(|c: char| c.is_numeric())
            || [".env", ".pem", ".key", ".pfx", ".p12"]
                .iter()
                .any(|s| p.to_ascii_lowercase().ends_with(s))
        {
            return Err(format!("Unsupported path {path}"));
        }
    }
    Ok(())
}
// Hold non-delete-shared handles while validating and replacing so a parent
// cannot be swapped for a junction between the two operations.
pub(crate) fn guard(root: &Path, name: &str) -> Result<Vec<File>> {
    key(name)?;
    let parent = root.join(name);
    let mut locks = Vec::new();
    let mut dirs = parent.ancestors().skip(1).collect::<Vec<_>>();
    dirs.reverse();
    for dir in dirs {
        if !dir.starts_with(root) {
            if dir
                .symlink_metadata()
                .map_or(true, |m| m.file_attributes() & 0x400 != 0)
            {
                return Err("Unsupported parent path".into());
            }
            continue;
        }
        let file = OpenOptions::new()
            .access_mode(0)
            .share_mode(3)
            .custom_flags(0x02000000 | 0x00200000)
            .open(dir)
            .map_err(|e| format!("Parent unavailable for {name} ({:?})", e.raw_os_error()))?;
        let m = file.metadata().map_err(|_| "Cannot verify path")?;
        if !m.is_dir() || m.file_attributes() & 0x400 != 0 {
            return Err("Junctions and links are not allowed".into());
        }
        locks.push(file);
    }
    Ok(locks)
}
fn snapshot(root: &Path, name: &str) -> Result<Option<String>> {
    let _locks = guard(root, name)?;
    let path = root.join(name);
    match path.symlink_metadata() {
        Ok(m) if m.is_file() && m.file_attributes() & 0x400 == 0 => read(&path).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        _ => Err(format!("Unsupported file {name}")),
    }
}
fn syntax(path: &str, source: &str) -> Result<()> {
    let lang = match path.rsplit('.').next() {
        Some("py") => tree_sitter_python::LANGUAGE,
        Some("js" | "mjs" | "cjs" | "jsx") => tree_sitter_javascript::LANGUAGE,
        _ => return Ok(()),
    };
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&lang.into())
        .map_err(|_| "Missing syntax parser")?;
    let tree = parser.parse(source, None).ok_or("Cannot parse candidate")?;
    let mut node = tree.root_node();
    if node.has_error() {
        while let Some(inner) = node.children(&mut node.walk()).find(|n| n.has_error()) {
            node = inner
        }
        let row = node.start_position().row;
        let line = source
            .lines()
            .nth(row)
            .unwrap_or_default()
            .chars()
            .take(120)
            .collect::<String>();
        return Err(format!(
            "Invalid syntax in {path} at line {} near {line:?}. Return a complete, syntactically valid file.",
            row + 1
        ));
    }
    Ok(())
}
fn lines(s: &str) -> Vec<&str> {
    s.split_inclusive('\n').collect()
}
impl Version {
    fn new(base: Option<String>, after: Option<String>) -> Self {
        let mut parts = Vec::new();
        if let (Some(old), Some(new)) = (&base, &after) {
            let a = lines(old);
            let b = lines(new);
            let diff = TextDiff::configure()
                .timeout(std::time::Duration::from_millis(80))
                .diff_lines(old, new);
            for op in diff.ops().iter().filter(|op| op.tag() != DiffTag::Equal) {
                let r = op.old_range();
                let s = op.new_range();
                parts.push(DiffPart {
                    start: r.start,
                    end: r.end,
                    old: a[r].concat(),
                    new: b[s].concat(),
                    enabled: true,
                });
            }
        } else {
            parts.push(DiffPart {
                start: 0,
                end: 0,
                old: base.clone().unwrap_or_default(),
                new: after.clone().unwrap_or_default(),
                enabled: true,
            });
        }
        Self { base, after, parts }
    }
    fn selected(&self) -> Option<String> {
        if self.parts.iter().all(|p| p.enabled) {
            return self.after.clone();
        }
        let mut s = self.base.clone()?;
        let mut a = lines(&s);
        for p in self.parts.iter().rev().filter(|p| p.enabled) {
            a.splice(p.start..p.end, [p.new.as_str()]);
        }
        s = a.concat();
        Some(s)
    }
}
impl Batch {
    /// Build a separate manual proposal from indexed files. Never silently
    /// trim a replacement set at the search preview's line or byte limit.
    pub fn replace(p: &Project, find: &str, new: &str) -> Result<(Self, usize)> {
        if find.trim().is_empty()
            || find.len() > 200
            || new.len() > 4096
            || find == new
            || find.contains(['\r', '\n', '\0'])
            || new.contains(['\r', '\n', '\0'])
        {
            return Err("Use a nonempty single-line search and a different replacement.".into());
        }
        let mut bytes = 0;
        let mut count = 0;
        let mut batch = Self::default();
        for path in &p.paths {
            let Ok(text) = p.read(path) else { continue };
            bytes += text.len();
            if bytes > 8 * 1024 * 1024 {
                return Err("Project exceeds 8 MiB. Use Find in the editor.".into());
            }
            let n = text.matches(find).count();
            if n == 0 {
                continue;
            }
            count += n;
            if batch.files.len() >= 100 || text.len() - n * find.len() + n * new.len() > 131072 {
                return Err("Replacement exceeds 100 files or 128 KiB per file.".into());
            }
            let content = text.replace(find, new);
            batch.update(
                p,
                vec![Operation::Write {
                    path: path.clone(),
                    content,
                }],
            )?;
            if batch.files.get(path).and_then(|f| f.base.as_ref()) != Some(&text) {
                return Err(format!(
                    "{path} changed while preparing the preview. Search again."
                ));
            }
        }
        if count == 0 {
            return Err("No exact, case-sensitive matches in indexed text files.".into());
        }
        Ok((batch, count))
    }

    pub fn display(&self) -> Vec<DiffFile> {
        self.files
            .iter()
            .map(|(path, v)| DiffFile {
                path: path.clone(),
                kind: if v.base.is_none() {
                    "Create"
                } else if v.after.is_none() {
                    "Delete"
                } else {
                    "Modify"
                }
                .into(),
                parts: v.parts.clone(),
            })
            .collect()
    }
    pub fn content(&self, p: &Project, path: &str) -> Result<String> {
        if let Some(v) = self.files.get(path) {
            return v.selected().ok_or("File removed in proposal".into());
        }
        p.read(path)
    }
    pub fn update(&mut self, p: &Project, ops: Vec<Operation>) -> Result<()> {
        if ops.is_empty() || ops.len() > 64 {
            return Err("Expected 1–64 operations per batch".into());
        }
        let mut next = self.clone();
        if !next.files.is_empty() && next.mounts != p.mounts {
            return Err("Finish reviewing changes before switching task folders.".into());
        }
        next.mounts = p.mounts.clone();
        for op in ops {
            match op {
                Operation::Create { path, content } => next.put(p, path, Some(content), true)?,
                Operation::Write { path, content } => next.put(p, path, Some(content), false)?,
                Operation::Delete { path } => next.put(p, path, None, false)?,
                Operation::Move { path, to } => {
                    let s = next.content(p, &path)?;
                    next.put(p, to, Some(s), true)?;
                    next.put(p, path, None, false)?
                }
                Operation::Replace { path, old, new } => {
                    let text = next.content(p, &path)?.replace("\r\n", "\n");
                    let old = old.replace("\r\n", "\n");
                    if old.is_empty() || text.matches(&old).count() != 1 {
                        return Err(format!(
                            "Use a unique matching block in {path} or rewrite the file"
                        ));
                    }
                    next.put(p, path, Some(text.replacen(&old, &new, 1)), false)?
                }
            }
        }
        if next.files.len() > 100
            || next
                .files
                .values()
                .map(|v| v.after.as_ref().map_or(0, String::len))
                .sum::<usize>()
                > 2_000_000
        {
            return Err("Review the current batch before adding more changes".into());
        }
        for (path, v) in &next.files {
            if let Some(s) = &v.after {
                syntax(path, s)?
            }
        }
        *self = next;
        Ok(())
    }
    fn put(
        &mut self,
        p: &Project,
        path: String,
        after: Option<String>,
        create: bool,
    ) -> Result<()> {
        key(&path)?;
        let (dir, relative) = resolve(&p.root, &p.mounts, &path)?;
        if self
            .files
            .keys()
            .chain(p.paths.iter())
            .any(|s| s != &path && s.to_lowercase() == path.to_lowercase())
        {
            return Err(format!("Case collision at {path}"));
        }
        let base = if let Some(v) = self.files.get(&path) {
            v.base.clone()
        } else {
            snapshot(dir, relative)?
        };
        let exists = self
            .files
            .get(&path)
            .map_or(base.is_some(), |v| v.selected().is_some());
        if create == exists || base.is_some() && !p.paths.contains(&path) {
            return Err(format!("Check whether {path} exists and is allowed"));
        }
        if let Some(s) = &after
            && (s.len() > 131072 || s.contains('\0'))
        {
            return Err("Expected UTF-8 text of at most 128 KiB".into());
        }
        let after = after.map(|s| {
            let prior = base.as_deref().unwrap_or_default();
            let mut s = s.replace("\r\n", "\n");
            if prior.ends_with('\n') && !s.ends_with('\n') && !s.is_empty() {
                s.push('\n')
            }
            if prior.contains("\r\n") {
                s = s.replace('\n', "\r\n")
            }
            if prior.starts_with('\u{feff}') && !s.starts_with('\u{feff}') {
                s.insert(0, '\u{feff}')
            }
            s
        });
        if base == after {
            self.files.remove(&path);
        } else {
            self.files.insert(path, Version::new(base, after));
        }
        Ok(())
    }
    pub fn toggle(&mut self, path: &str, index: Option<usize>, enabled: bool) -> Result<()> {
        let file = self.files.get_mut(path).ok_or("Proposal expired")?;
        if let Some(i) = index {
            file.parts.get_mut(i).ok_or("Hunk expired")?.enabled = enabled
        } else {
            for part in &mut file.parts {
                part.enabled = enabled
            }
        }
        Ok(())
    }
    pub fn validate(&self, root: &Path, allowed: &[String]) -> Result<()> {
        if !self.mounts.is_empty() {
            if !self.mounts.values().any(|dir| dir == root) {
                return Err("Reopen the original task project.".into());
            }
            for dir in self.mounts.values() {
                if !allowed.iter().any(|p| Path::new(p) == dir) {
                    return Err(format!(
                        "Re-add {} to the workspace before applying or undoing this review.",
                        dir.display()
                    ));
                }
                Project::validate(dir)?;
            }
        }
        for (name, v) in &self.files {
            if let Some(text) = v.selected()
                && v.parts.iter().any(|p| p.enabled)
                && v.parts.iter().any(|p| !p.enabled)
            {
                syntax(name, &text)?
            }
            let (dir, relative) = resolve(root, &self.mounts, name)?;
            if v.parts.iter().any(|p| p.enabled) && snapshot(dir, relative)? != v.base {
                return Err(format!(
                    "Conflict in {name}. Restore the recorded version or exclude this file before applying."
                ));
            }
        }
        Ok(())
    }
    pub fn apply(&self, root: &Path, allowed: &[String]) -> Result<Self> {
        self.validate(root, allowed)?;
        let mut undo = Self {
            mounts: self.mounts.clone(),
            ..Default::default()
        };
        for (name, v) in &self.files {
            let after = v.selected();
            if after == v.base {
                continue;
            }
            let (dir, relative) = resolve(root, &self.mounts, name)?;
            if let Err(e) = write_version(dir, relative, &v.base, &after) {
                for (file, rev) in undo.files.iter().rev() {
                    let (dir, relative) = resolve(root, &self.mounts, file)?;
                    if write_version(dir, relative, &rev.base, &rev.after).is_err() {
                        return Err(format!(
                            "{e}. Rollback incomplete. Check {file} before continuing."
                        ));
                    }
                }
                return Err(e);
            }
            undo.files
                .insert(name.clone(), Version::new(after, v.base.clone()));
        }
        Ok(undo)
    }
    pub fn isolate(&self, p: &Project) -> Result<tempfile::TempDir> {
        if !self.files.is_empty() && self.mounts != p.mounts {
            return Err("Task folders changed. Reopen the proposal.".into());
        }
        let allowed = p
            .mounts
            .values()
            .map(|path| path.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        self.validate(&p.root, &allowed)?;
        let temp = tempfile::Builder::new()
            .prefix("mata-proposal-")
            .tempdir()
            .map_err(|_| "Cannot create a proposal workspace")?;
        for folder in p.mounts.keys() {
            fs::create_dir(temp.path().join(folder)).map_err(|_| "Cannot prepare task folder")?;
        }
        let mut total = 0;
        for name in p
            .paths
            .iter()
            .chain(self.files.keys().filter(|n| !p.paths.contains(n)))
        {
            key(name)?;
            let text = match self.files.get(name) {
                Some(v) => v.selected(),
                None => Some(p.read(name)?),
            };
            if let Some(text) = text {
                total += text.len();
                if total > 32 * 1024 * 1024 {
                    return Err("Proposal test copy exceeds 32 MiB".into());
                }
                let dest = temp.path().join(name);
                if let Some(parent) = dest.parent() {
                    fs::create_dir_all(parent).map_err(|_| "Cannot prepare test copy")?;
                }
                fs::write(dest, text).map_err(|_| "Cannot copy test inputs")?;
            }
        }
        Ok(temp)
    }
}
fn write_version(
    root: &Path,
    name: &str,
    expected: &Option<String>,
    value: &Option<String>,
) -> Result<()> {
    let _locks = guard(root, name)?;
    let path = root.join(name);
    if snapshot(root, name)? != *expected {
        return Err(format!("Conflict in {name}"));
    }
    let Some(text) = value else {
        return fs::remove_file(path).map_err(|_| format!("Cannot delete {name}"));
    };
    let mut temp = tempfile::NamedTempFile::new_in(path.parent().ok_or("Missing parent")?)
        .map_err(|_| "Cannot stage replacement")?;
    temp.write_all(text.as_bytes())
        .and_then(|_| temp.as_file().sync_all())
        .map_err(|_| "Cannot flush staged version")?;
    let staged = temp.into_temp_path();
    if snapshot(root, name)? != *expected {
        return Err(format!("Conflict in {name}"));
    }
    if expected.is_none() {
        staged
            .persist_noclobber(&path)
            .map_err(|_| format!("Cannot create {name}"))?
    } else {
        crate::replace::replace(&path, &staged).map_err(|_| format!("Cannot replace {name}"))?
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn output_directories_do_not_exclude_rust_build_scripts() {
        assert!(key("server/build.rs").is_ok());
        for path in [
            "server/Build/cache",
            "target/a.txt",
            "credentials.json",
            "project/../lib.rs",
        ] {
            assert!(key(path).is_err());
        }
    }
    #[test]
    fn manual_replacement_is_reviewable_and_reversible() -> Result<()> {
        let dir = tempfile::Builder::new()
            .prefix("manual-")
            .tempdir()
            .unwrap();
        let a = dir.path().join("one.txt");
        let b = dir.path().join("two.txt");
        let original = "\u{feff}word Word word\r\n";
        fs::write(&a, original).unwrap();
        fs::write(&b, "word").unwrap();
        let p = Project::open(dir.path().into())?;
        assert!(Batch::replace(&p, "", "other").is_err());
        let (mut batch, n) = Batch::replace(&p, "word", "phrase")?;
        assert_eq!(n, 3);
        assert_eq!(fs::read_to_string(&a).unwrap(), original);
        batch.toggle("two.txt", None, false)?;
        let undo = batch.apply(dir.path(), &[])?;
        assert_eq!(
            fs::read_to_string(&a).unwrap(),
            "\u{feff}phrase Word phrase\r\n"
        );
        assert_eq!(fs::read_to_string(&b).unwrap(), "word");
        undo.apply(dir.path(), &[])?;
        assert_eq!(fs::read_to_string(a).unwrap(), original);
        Ok(())
    }
    #[test]
    fn reject_partial_and_stale_writes_and_reverse() -> Result<()> {
        let dir = tempfile::Builder::new()
            .prefix("change-review-")
            .tempdir()
            .unwrap();
        let root = dir.path();
        let file = root.join("a.txt");
        let old = "\u{feff}one\r\nstays\r\ntwo\r\n";
        fs::write(&file, old).unwrap();
        let moved = root.join("b.txt");
        fs::write(&moved, "move me").unwrap();
        let p = Project::open(root.to_owned())?;
        let mut batch = Batch::default();
        batch.update(
            &p,
            vec![
                Operation::Write {
                    path: "a.txt".into(),
                    content: "first\nstays\nsecond\n".into(),
                },
                Operation::Move {
                    path: "b.txt".into(),
                    to: "c.txt".into(),
                },
                Operation::Create {
                    path: "d.txt".into(),
                    content: "hello\n".into(),
                },
            ],
        )?;
        batch.toggle("a.txt", Some(0), false)?;
        let copy = batch.isolate(&p)?;
        let expected = "\u{feff}one\r\nstays\r\nsecond\r\n";
        assert_eq!(read(&copy.path().join("a.txt"))?, expected);
        assert_eq!(read(&file)?, old);
        fs::write(&moved, "outside").unwrap();
        assert!(batch.apply(root, &[]).is_err());
        assert_eq!(read(&file)?, old);
        fs::write(&moved, "move me").unwrap();
        let undo = batch.apply(root, &[])?;
        assert_eq!(read(&file)?, expected);
        assert!(!moved.exists());
        assert_eq!(read(&root.join("c.txt"))?, "move me");
        fs::write(&file, "external").unwrap();
        assert!(undo.apply(root, &[]).is_err());
        fs::write(&file, expected).unwrap();
        undo.apply(root, &[])?;
        assert_eq!(read(&file)?, old);
        assert_eq!(read(&moved)?, "move me");
        assert!(!root.join("d.txt").exists());
        assert!(!root.join("c.txt").exists());
        Ok(())
    }
    #[test]
    fn reject_collisions_and_escapes() -> Result<()> {
        let dir = tempfile::Builder::new()
            .prefix("change-review-")
            .tempdir()
            .unwrap();
        fs::write(dir.path().join("a.txt"), "a").unwrap();
        let p = Project::open(dir.path().to_owned())?;
        for bad in [
            "A.txt",
            "a.txt",
            "../a",
            ".git/config",
            "C:/a",
            "nul.txt",
            "c/../a",
            "link:stream",
            "nested./a",
            "node_modules/one",
            "\\\\host\\path",
        ] {
            let mut b = Batch::default();
            assert!(
                b.update(
                    &p,
                    vec![
                        Operation::Create {
                            path: "b".into(),
                            content: "new".into()
                        },
                        Operation::Create {
                            path: bad.into(),
                            content: "test".into()
                        }
                    ]
                )
                .is_err(),
                "{bad}"
            );
            assert!(b.files.is_empty());
        }
        Ok(())
    }
}

#[test]
fn parsing_is_local() {
    for (file, bad, good) in [
        ("main.js", "const x = ", "const x = 42"),
        ("test.py", "assert x == '", "assert x == 'ok'"),
    ] {
        assert!(syntax(file, bad).is_err());
        assert!(syntax(file, good).is_ok());
    }
}

pub fn prepare_save(p: &Project, name: &str, original: &str, draft: &str) -> Result<String> {
    if draft.len() > 131072 || draft.contains('\0') {
        return Err("Save requires UTF-8 text up to 128 KiB.".into());
    }
    let prior = p.read(name)?;
    if prior != original {
        return Err(format!(
            "{name} changed outside this editor. Your buffer is intact. Compare with disk or discard it to reload."
        ));
    }
    let mut next = draft.replace("\r\n", "\n");
    if prior.contains("\r\n") {
        next = next.replace('\n', "\r\n")
    }
    if prior.starts_with('\u{feff}') && !next.starts_with('\u{feff}') {
        next.insert(0, '\u{feff}')
    }
    if next.len() > 131072 {
        return Err("Saved text exceeds the 128 KiB preview limit.".into());
    }
    Ok(next)
}
pub fn save_prepared(p: &Project, name: &str, prior: String, next: String) -> Result<()> {
    write_version(&p.root, name, &Some(prior), &Some(next))
}
