//! The engine owns the sole result receiver. Dropping it invalidates a stale request.
use crate::{db::Result, project::Project};
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use mata_shared::{Hit, SearchSpec};
use regex::{Regex, RegexBuilder};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{Receiver, channel},
};

pub struct Filter {
    pub pattern: Regex,
    include: GlobSet,
    exclude: GlobSet,
    folder: String,
}
fn globs(input: &str) -> Result<GlobSet> {
    if input.len() > 512 {
        return Err("Use a path pattern up to 512 bytes.".into());
    }
    let mut builder = GlobSetBuilder::new();
    for glob in input.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let prefix = if glob.contains('/') { "" } else { "**/" };
        builder.add(
            GlobBuilder::new(&format!("{prefix}{glob}"))
                .literal_separator(true)
                .case_insensitive(true)
                .build()
                .map_err(|_| format!("Check the path pattern {glob}."))?,
        );
    }
    builder.build().map_err(|_| "Invalid path pattern.".into())
}
impl Filter {
    pub fn new(spec: &SearchSpec) -> Result<Self> {
        if spec.query.is_empty() || spec.query.len() > 200 {
            return Err("Enter a search term up to 200 bytes.".into());
        }
        let mut source = if spec.regex {
            spec.query.clone()
        } else {
            regex::escape(&spec.query)
        };
        if spec.word {
            source = format!(r"\b(?:{source})\b")
        }
        let pattern = RegexBuilder::new(&source)
            .size_limit(1024 * 1024)
            .case_insensitive(!spec.case_sensitive)
            .build()
            .map_err(|_| "Check the regular expression. It may be invalid or too complex.")?;
        Ok(Self {
            pattern,
            include: globs(&spec.include)?,
            exclude: globs(&spec.exclude)?,
            folder: spec.folder.clone(),
        })
    }
    pub fn accepts(&self, path: &str) -> bool {
        (self.folder.is_empty()
            || path
                .strip_prefix(&self.folder)
                .is_some_and(|s| s.starts_with('/')))
            && (self.include.is_empty() || self.include.is_match(path))
            && !self.exclude.is_match(path)
    }
}
type Outcome = Result<(Vec<Hit>, String)>;
pub struct Job {
    pub epoch: u32,
    pub rx: Receiver<Outcome>,
    cancel: Arc<AtomicBool>,
}
impl Job {
    pub fn new(epoch: u32, p: Project, spec: SearchSpec) -> Self {
        let (tx, rx) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = cancel.clone();
        std::thread::spawn(move || {
            let _ = tx.send(p.find(&spec, None, &stop));
        });
        Self { epoch, rx, cancel }
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed)
    }
}
#[test]
fn scoped_word_regex_and_cancel() -> Result<()> {
    let dir = tempfile::Builder::new().prefix("find-").tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir(root.join("src")).unwrap();
    for file in ["src/a.rs", "a.rs", "src/a.txt", "src/omit.rs"] {
        std::fs::write(root.join(file), "α hello12x\nHello12\nhello13").unwrap()
    }
    let p = Project::open(root.into())?;
    let mut spec = SearchSpec {
        query: r"hello\d+".into(),
        word: true,
        regex: true,
        case_sensitive: true,
        include: "*.rs".into(),
        exclude: "omit.rs".into(),
        folder: "src".into(),
    };
    let (hits, _) = p.find(&spec, None, &AtomicBool::new(false))?;
    assert_eq!(hits.len(), 1);
    assert_eq!((&*hits[0].path, hits[0].line), ("src/a.rs", 3));
    assert!(p.find(&spec, None, &AtomicBool::new(true)).is_err());
    spec.query = "(".into();
    assert!(Filter::new(&spec).is_err());
    Ok(())
}
