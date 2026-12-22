#![forbid(unsafe_code)]
use crate::db::Result;
use std::{
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};
#[derive(Clone)]
pub struct Project {
    pub root: PathBuf,
    pub folders: Vec<String>,
    pub paths: Vec<String>,
    pub name: String,
    // Only task-scoped inventories use prefixed names. The editor stays rooted
    // at its selected project, never at a common ancestor of workspace folders.
    pub mounts: Mounts,
}
pub type Mounts = std::collections::BTreeMap<String, PathBuf>;

pub fn resolve<'a, 'b>(
    root: &'a Path,
    mounts: &'a Mounts,
    path: &'b str,
) -> Result<(&'a Path, &'b str)> {
    if mounts.is_empty() {
        return Ok((root, path));
    }
    let (folder, file) = path
        .split_once('/')
        .ok_or("Include the workspace folder in the file path")?;
    let dir = mounts
        .get(folder)
        .ok_or_else(|| format!("Unknown task folder {folder}"))?;
    Ok((dir, file))
}
fn permitted(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|m| m.file_attributes() & 0x400 == 0)
        && path.file_name().and_then(|x| x.to_str()).is_some_and(|x| {
            let x = x.to_lowercase();
            !x.starts_with('.')
                && !matches!(
                    x.as_str(),
                    "target"
                        | "node_modules"
                        | "dist"
                        | "build"
                        | "vendor"
                        | "id_rsa"
                        | "id_ed25519"
                        | "credentials"
                        | "secrets"
                )
                && ![".key", ".pem", ".pfx", ".p12", ".env"]
                    .iter()
                    .any(|suffix| x.ends_with(suffix))
        })
}
impl Project {
    pub fn validate(root: &Path) -> Result<()> {
        if !root.is_absolute()
            || root.to_string_lossy().starts_with('\\')
            || root.ancestors().any(|p| {
                p.symlink_metadata()
                    .map_or(true, |m| m.file_attributes() & 0x400 != 0)
            })
            || !permitted(root)
            || !root.is_dir()
        {
            return Err("Select a regular local project directory".into());
        }
        Ok(())
    }
    pub fn open(root: PathBuf) -> Result<Self> {
        Self::validate(&root)?;
        let name = root
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let mut paths = Vec::new();
        let mut folders = Vec::new();
        for entry in ignore::WalkBuilder::new(&root)
            .require_git(false)
            .parents(false)
            .git_global(false)
            .follow_links(false)
            .max_depth(Some(30))
            .filter_entry(|e| permitted(e.path()))
            .build()
            .flatten()
            .take(20000)
        {
            if entry.depth() > 0
                && entry.file_type().is_some_and(|t| t.is_dir())
                && let Ok(path) = entry.path().strip_prefix(&root)
                && let Some(name) = path.to_str()
            {
                folders.push(name.replace(char::from(92), "/"));
            }
            if entry.file_type().is_some_and(|t| t.is_file())
                && entry.metadata().is_ok_and(|m| m.len() <= 131072)
                && let Ok(p) = entry.path().strip_prefix(&root)
                && let Some(s) = p.to_str()
            {
                paths.push(s.replace('\\', "/"))
            }
            if paths.len() == 2000 {
                break;
            }
        }
        paths.sort();
        folders.sort();
        Ok(Self {
            root,
            name,
            paths,
            folders,
            mounts: Mounts::new(),
        })
    }
    pub fn scoped(&self, extra: &[String], allowed: &[String]) -> Result<Self> {
        if extra.is_empty() {
            return Ok(self.clone());
        }
        if !extra.iter().all(|path| allowed.contains(path)) {
            return Err(
                "A task folder was removed. Update Task folders or add it back to the workspace."
                    .into(),
            );
        }
        let mut combined = Self {
            root: self.root.clone(),
            name: self.name.clone(),
            paths: Vec::new(),
            folders: Vec::new(),
            mounts: Mounts::new(),
        };
        let mut seen = Vec::<PathBuf>::new();
        let mut include = |p: &Project| -> Result<()> {
            Self::validate(&p.root)?;
            let canonical = p
                .root
                .canonicalize()
                .map_err(|_| "Cannot verify workspace folder")?;
            let normalized = PathBuf::from(canonical.to_string_lossy().to_lowercase());
            if seen
                .iter()
                .any(|other| other.starts_with(&normalized) || normalized.starts_with(other))
            {
                return Err("Choose separate project folders. Nested or duplicate roots would point to the same files.".into());
            }
            seen.push(normalized);
            let mut alias = p.name.clone();
            let mut i = 2;
            while combined
                .mounts
                .keys()
                .any(|a| a.eq_ignore_ascii_case(&alias))
            {
                alias = format!("{}-{i}", p.name);
                i += 1;
            }
            crate::review::key(&alias)?;
            combined.mounts.insert(alias.clone(), p.root.clone());
            combined
                .paths
                .extend(p.paths.iter().map(|path| format!("{alias}/{path}")));
            Ok(())
        };
        include(self)?;
        for root in extra {
            include(&Self::open(root.into())?)?;
        }
        combined.paths.sort();
        Ok(combined)
    }
    pub fn prefix(&self, root: &Path) -> Result<&str> {
        if self.mounts.is_empty() && root == self.root {
            return Ok("");
        }
        self.mounts
            .iter()
            .find(|(_, dir)| dir.as_path() == root)
            .map(|(name, _)| name.as_str())
            .ok_or("Choose a folder included in this task".into())
    }
    pub fn read(&self, path: &str) -> Result<String> {
        if self
            .paths
            .binary_search_by(|s| s.as_str().cmp(path))
            .is_err()
        {
            return Err("Choose a listed file".into());
        }
        let (root, path) = resolve(&self.root, &self.mounts, path)?;
        let file = root.join(path);
        if !permitted(root) || !file.ancestors().take_while(|p| *p != root).all(permitted) {
            return Err("Path changed. Reopen the folder.".into());
        }
        crate::source::read(&file)
    }
}
#[test]
fn explicit_selection_only() {
    let p = Project::open(std::env::current_dir().unwrap()).unwrap();
    assert!(p.read("Cargo.toml").is_ok());
    for bad in [
        "../Cargo.toml",
        ".git",
        "target/debug/mata.exe",
        "C:/Windows/win.ini",
    ] {
        assert!(p.read(bad).is_err())
    }
}
impl Project {
    pub fn search(
        &self,
        query: &str,
        overlay: Option<&crate::review::Batch>,
    ) -> Result<Vec<mata_shared::Hit>> {
        let spec = mata_shared::SearchSpec {
            query: query.trim().into(),
            ..Default::default()
        };
        self.find(&spec, overlay, &Default::default()).map(|v| v.0)
    }
    pub fn find(
        &self,
        spec: &mata_shared::SearchSpec,
        overlay: Option<&crate::review::Batch>,
        cancel: &std::sync::atomic::AtomicBool,
    ) -> Result<(Vec<mata_shared::Hit>, String)> {
        let filter = crate::search::Filter::new(spec)?;
        let mut hits = Vec::new();
        let mut bytes = 0;
        let new_files = overlay
            .into_iter()
            .flat_map(|o| o.files.keys().filter(|path| !self.paths.contains(path)));
        for path in self.paths.iter().chain(new_files) {
            if cancel.load(std::sync::atomic::Ordering::Relaxed) {
                return Err("Search cancelled.".into());
            }
            if !filter.accepts(path) {
                continue;
            }
            let Ok(text) = overlay.map_or_else(|| self.read(path), |o| o.content(self, path))
            else {
                continue;
            };
            bytes += text.len();
            if bytes > 8 * 1024 * 1024 {
                return Ok((
                    hits,
                    "Reached the 8 MiB search limit. Narrow the file filter.".into(),
                ));
            }
            for (i, s) in text.lines().enumerate() {
                if let Some(m) = filter.pattern.find(s) {
                    let pos = m.start();
                    let start = s.floor_char_boundary(pos.saturating_sub(54).min(s.len()));
                    hits.push(mata_shared::Hit {
                        root: String::new(),
                        path: path.clone(),
                        line: i + 1,
                        text: s[start..].trim().chars().take(170).collect(),
                    });
                    if hits.len() == 100 {
                        return Ok((hits, "Showing the first 100 matching lines.".into()));
                    }
                }
            }
        }
        let message = match hits.len() {
            0 => "No matching lines".into(),
            1 => "1 matching line".into(),
            n => format!("{n} matching lines"),
        };
        Ok((hits, message))
    }
}
