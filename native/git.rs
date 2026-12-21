//! Trusted local repositories only. Never parse a model response as a Git action.
#![forbid(unsafe_code)]
use crate::{db::Result, project::Project};
use command_group::CommandGroup;
use mata_shared::{GitAction as Op, Repository};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

fn pipe(mut src: impl Read + Send + 'static) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut data = Vec::new();
        let _ = src.by_ref().take(524289).read_to_end(&mut data);
        let _ = std::io::copy(&mut src, &mut std::io::sink());
        data
    })
}
fn run(dir: &Path, args: &[&str], input: Option<String>) -> Result<String> {
    let bin =
        PathBuf::from(std::env::var_os("ProgramFiles").ok_or("Cannot locate Git for Windows")?)
            .join("Git/cmd/git.exe");
    let mut cmd = Command::new(bin);
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("GIT_") {
            cmd.env_remove(key);
        }
    }
    cmd.current_dir(dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GCM_INTERACTIVE", "Never")
        .args([
            "--no-pager",
            "--no-optional-locks",
            "--literal-pathspecs",
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.quotePath=false",
            "-c",
            "color.ui=false",
            "-c",
            "diff.renames=false",
            "-c",
            "submodule.recurse=false",
        ])
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = cmd
        .group()
        .kill_on_drop(true)
        .creation_flags(0x08000000)
        .spawn()
        .map_err(|_| "Install Git for Windows in Program Files.")?;
    let mut stdin = child.inner().stdin.take().ok_or("Missing Git input")?;
    let writer = thread::spawn(move || {
        if let Some(data) = input {
            let _ = stdin.write_all(data.as_bytes());
        }
    });
    let out = pipe(child.inner().stdout.take().ok_or("Missing Git output")?);
    let err = pipe(
        child
            .inner()
            .stderr
            .take()
            .ok_or("Missing Git diagnostics")?,
    );
    let start = Instant::now();
    let status = loop {
        if let Ok(Some(status)) = child.try_wait() {
            break Some(status);
        }
        if start.elapsed() > Duration::from_secs(40) {
            break None;
        }
        thread::sleep(Duration::from_millis(12));
    };
    let _ = child.kill();
    let _ = child.wait();
    let _ = writer.join();
    let data = out.join().unwrap_or_default();
    let errors = err.join().unwrap_or_default();
    let status = status.ok_or("Git timed out. Refresh before retrying.")?;
    if !status.success() && !(args.contains(&"--no-index") && status.code() == Some(1)) {
        if args.iter().any(|a| matches!(*a, "push" | "pull" | "fetch")) {
            return Err("Git transfer failed. Check origin, authentication and branch divergence. Refresh before retrying.".into());
        }
        let desc = String::from_utf8_lossy(&errors);
        let detail = desc
            .lines()
            .filter(|s| !s.contains("://"))
            .take(3)
            .collect::<Vec<_>>()
            .join(" ");
        return Err(format!(
            "Git {} failed. {}",
            args[0],
            detail.chars().take(320).collect::<String>()
        ));
    }
    if data.len() > 524288 || data.contains(&0) && !args.contains(&"-z") {
        return Err("Git output is binary or exceeds 512 KiB. Narrow the review.".into());
    }
    String::from_utf8(data).map_err(|_| "Git output is not UTF-8".into())
}
fn endpoint(url: &str) -> String {
    let value = url.trim();
    if value.lines().count() != 1
        || value.contains('@') && value.contains("://")
        || value.contains(['?', '#'])
        || value.contains("::")
    {
        return String::new();
    }
    value.to_owned()
}
fn status(p: &Project) -> Result<Repository> {
    if !p.root.join(".git").exists() {
        return Err("Open the root of a Git repository to use source control.".into());
    }
    let get = |args: &[&str]| run(&p.root, args, None);
    let mut repo = Repository::default();
    let raw = get(&[
        "status",
        "--porcelain=v1",
        "-z",
        "--no-renames",
        "--untracked-files=all",
    ])?;
    for item in raw.split_terminator('\0') {
        let flags = item.get(..2).ok_or("Unknown Git file state")?;
        let path = item.get(3..).ok_or("Missing Git path")?;
        repo.conflicts |= flags.contains('U') || matches!(flags, "DD" | "AA");
        repo.entries.push((flags.into(), path.into()));
    }
    repo.branch = get(&["branch", "--show-current"])?.trim().into();
    repo.head = get(&["rev-parse", "--verify", "HEAD"])
        .unwrap_or_default()
        .trim()
        .into();
    repo.branches = get(&["for-each-ref", "--format=%(refname:short)", "refs/heads"])?
        .lines()
        .map(str::to_owned)
        .collect();
    repo.upstream = get(&["rev-parse", "--abbrev-ref", "@{upstream}"])
        .unwrap_or_default()
        .trim()
        .into();
    repo.remote = endpoint(&get(&["remote", "get-url", "origin"]).unwrap_or_default());
    repo.destination =
        endpoint(&get(&["remote", "get-url", "--push", "--all", "origin"]).unwrap_or_default());
    repo.worktrees = get(&["worktree", "list", "--porcelain"])?
        .lines()
        .filter_map(|s| s.strip_prefix("worktree ").map(str::to_owned))
        .collect();
    Ok(repo)
}
fn diff(p: &Project, r: &Repository, path: &str, staged: bool) -> Result<String> {
    let mut args = vec![
        "diff",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "--no-renames",
        "--src-prefix=a/",
        "--dst-prefix=b/",
        "--full-index",
    ];
    if staged {
        args.push("--cached")
    }
    if !path.is_empty() {
        let flags = &r
            .entries
            .iter()
            .find(|(_, n)| n == path)
            .ok_or("Path changed. Refresh Git.")?
            .0;
        crate::review::key(path)?;
        if flags == "??" {
            if staged {
                return Err("Untracked file has no staged changes".into());
            }
            p.read(path)?;
            args.extend(["--no-index", "--", "/dev/null", path])
        } else {
            args.extend(["--", path])
        }
    }
    let text = run(&p.root, &args, None)?;
    if text.contains("\nBinary files ") || text.contains("\nGIT binary patch") {
        return Err("Binary changes require external review.".into());
    }
    Ok(text)
}
fn parts(diff: &str) -> (String, Vec<String>) {
    let mut head = String::new();
    let mut hunks: Vec<String> = vec![];
    for line in diff.split_inclusive('\n') {
        if line.starts_with("@@ ") {
            hunks.push(String::new())
        }
        hunks.last_mut().unwrap_or(&mut head).push_str(line);
    }
    (head, hunks)
}
fn group_patch(p: &Project, repo: &Repository, paths: &[String], staged: bool) -> Result<String> {
    if paths.is_empty() || paths.len() > 100 {
        return Err("Select between 1 and 100 files for review.".into());
    }
    let mut patch = String::new();
    for name in paths {
        if name.is_empty() {
            return Err("Select a file first.".into());
        }
        let data = diff(p, repo, name, staged)?;
        if data.is_empty() {
            return Err(format!("{name} has changed. Refresh before staging."));
        }
        if patch.len() + data.len() > 2 * 1024 * 1024 {
            return Err("Review a smaller set of files.".into());
        }
        patch.push_str(&data);
    }
    Ok(patch)
}
pub fn execute(p: &Project, previous: Option<&Repository>, op: Op) -> Result<Repository> {
    if matches!(op, Op::Initialize) {
        if p.root
            .ancestors()
            .any(|folder| folder.join(".git").symlink_metadata().is_ok())
        {
            return Err("This folder is already inside a repository. Open its root.".into());
        }
        run(&p.root, &["init", "--quiet"], None)?;
        return status(p);
    }
    let mut repo = status(p)?;
    let get = |args: &[&str]| run(&p.root, args, None);
    if matches!(op, Op::Refresh) {
        return Ok(repo);
    }
    let old = previous.ok_or("Refresh source control first")?;
    if repo.head != old.head
        || repo.branch != old.branch
        || repo.remote != old.remote
        || repo.destination != old.destination
        || repo.upstream != old.upstream
    {
        return Err("Repository changed. Refresh and review again.".into());
    }
    if repo.conflicts && !matches!(op, Op::Log(_) | Op::Show(_) | Op::Worktree(_)) {
        return Err("Resolve the merge conflicts in Git and refresh before continuing.".into());
    }
    match op {
        Op::Refresh | Op::Initialize => unreachable!(),
        Op::Group(paths, staged) => {
            repo.patch = group_patch(p, &repo, &paths, staged)?;
            repo.group = paths;
            repo.staged = staged;
            repo.title = format!(
                "Review {} files to {}",
                repo.group.len(),
                if staged { "unstage" } else { "stage" }
            );
            return Ok(repo);
        }
        Op::ApplyGroup => {
            let patch = group_patch(p, &repo, &old.group, old.staged)?;
            if patch != old.patch {
                return Err("Selection changed. Refresh and review the files again.".into());
            }
            let mut args = vec!["apply", "--cached", "--whitespace=nowarn"];
            if old.staged {
                args.push("--reverse")
            }
            run(&p.root, &args, Some(patch))?;
        }
        Op::Inspect(path, staged) => {
            if path.is_empty() {
                return Err("Select a changed file".into());
            }
            repo.patch = diff(p, &repo, &path, staged)?;
            if repo.patch.is_empty() {
                return Err("No remaining diff. Refresh Git.".into());
            }
            repo.hunks = parts(&repo.patch).1;
            repo.title = path.clone();
            repo.path = path;
            repo.staged = staged;
            return Ok(repo);
        }
        Op::Index(selected) => {
            if old.path.is_empty()
                || old.patch.is_empty()
                || diff(p, &repo, &old.path, old.staged)? != old.patch
            {
                return Err("Diff changed. Review this file again.".into());
            }
            let mut args = vec!["apply", "--cached", "--whitespace=nowarn"];
            if old.staged {
                args.push("--reverse")
            }
            let patch = if let Some(n) = selected {
                let (head, hunks) = parts(&old.patch);
                if hunks.len() < 2 || head.contains(" mode ") {
                    return Err("Use file review for this change".into());
                }
                head + hunks.get(n).ok_or("Hunk expired")?
            } else {
                old.patch.clone()
            };
            run(&p.root, &args, Some(patch))?;
        }
        Op::Review => {
            repo.patch = diff(p, &repo, "", true)?;
            if repo.patch.is_empty() {
                return Err("Stage a change before committing.".into());
            }
            repo.review = true;
            repo.title = "Staged diff".into();
            return Ok(repo);
        }
        Op::Commit(msg) => {
            if !old.review || old.patch.is_empty() || old.patch != diff(p, &repo, "", true)? {
                return Err("Staged changes moved. Review the staged diff again.".into());
            }
            if msg.trim().is_empty() || msg.len() > 4000 || repo.branch.is_empty() {
                return Err("Choose a branch and enter a message.".into());
            }
            for name in [
                "MERGE_HEAD",
                "CHERRY_PICK_HEAD",
                "REVERT_HEAD",
                "rebase-merge",
                "rebase-apply",
            ] {
                if p.root
                    .join(get(&["rev-parse", "--git-path", name])?.trim())
                    .exists()
                {
                    return Err("Finish the current Git operation externally first.".into());
                }
            }
            get(&["commit", "-m", msg.trim()])?;
        }
        Op::Log(path) => {
            let mut args = vec!["log", "-20", "--format=%H %s"];
            if !path.is_empty() {
                crate::review::key(&path)?;
                args.extend(["--", &path])
            }
            if !repo.head.is_empty() {
                repo.log = get(&args)?
                    .lines()
                    .filter_map(|line| line.split_once(' ').map(|(a, b)| (a.into(), b.into())))
                    .collect()
            }
            repo.title = if path.is_empty() {
                "Recent commits".into()
            } else {
                format!("History · {path}")
            };
            return Ok(repo);
        }
        Op::Show(sha) => {
            if !old.log.iter().any(|(id, _)| id == &sha)
                || !sha.bytes().all(|c| c.is_ascii_hexdigit())
            {
                return Err("Select a listed commit".into());
            }
            repo.patch = get(&[
                "show",
                "--no-ext-diff",
                "--no-textconv",
                "--format=medium",
                &sha,
                "--",
            ])?;
            repo.title = "Commit details".into();
            return Ok(repo);
        }
        Op::Worktree(name) => {
            if !repo.worktrees.contains(&name) || !old.worktrees.contains(&name) {
                return Err("Select a listed worktree".into());
            }
            return Ok(repo);
        }
        Op::Branch(ref name) | Op::Switch(ref name) => {
            if name.starts_with('-') || name.is_empty() || name.contains("@{") {
                return Err("Use a local branch name".into());
            }
            get(&["check-ref-format", "--branch", name])?;
            if matches!(op, Op::Branch(_)) {
                get(&["switch", "-c", name])?;
            } else {
                if !repo.branches.contains(name) {
                    return Err("Choose a local branch".into());
                }
                get(&["switch", "--no-guess", name])?;
            }
        }
        Op::Fetch | Op::Push | Op::Pull => {
            if repo.branch.is_empty() || repo.remote.is_empty() {
                return Err(
                    "Select a branch and configure one origin without embedded credentials.".into(),
                );
            }
            let branch = &repo.branch;
            match op {
                Op::Push => {
                    if repo.destination.is_empty() {
                        return Err("Check the push destination".into());
                    }
                    get(&[
                        "-c",
                        "push.followTags=false",
                        "-c",
                        "remote.origin.mirror=false",
                        "push",
                        "--no-force",
                        "--set-upstream",
                        "origin",
                        &format!("HEAD:refs/heads/{branch}"),
                    ])?;
                }
                Op::Pull => {
                    if !repo.entries.is_empty() || repo.upstream != format!("origin/{branch}") {
                        return Err(
                            "Fast-forward requires a clean tree and a matching origin upstream."
                                .into(),
                        );
                    }
                    get(&[
                        "pull",
                        "--ff-only",
                        "--no-rebase",
                        "--no-autostash",
                        "origin",
                        branch,
                    ])?;
                }
                _ => {
                    get(&["fetch", "--no-prune", "--no-tags", "origin"])?;
                }
            }
        }
    }
    status(p)
}

#[test]
fn initialization_is_explicit_and_group_staging_rechecks_disk() -> Result<()> {
    let tmp = tempfile::Builder::new()
        .prefix("git-plain-")
        .tempdir()
        .unwrap();
    let root = tmp.path();
    for name in ["a.txt", "b.txt"] {
        std::fs::write(root.join(name), "original\n").unwrap();
    }
    let project = Project::open(root.into())?;
    assert!(execute(&project, None, Op::Refresh).is_err());
    assert!(!root.join(".git").exists());
    let new = execute(&project, None, Op::Initialize)?;
    assert!(new.head.is_empty());
    assert!(execute(&project, None, Op::Initialize).is_err());
    let group = execute(
        &project,
        Some(&new),
        Op::Group(vec!["a.txt".into(), "b.txt".into()], false),
    )?;
    std::fs::write(root.join("b.txt"), "changed\n").unwrap();
    assert!(execute(&project, Some(&group), Op::ApplyGroup).is_err());
    assert!(run(root, &["ls-files"], None)?.is_empty());
    Ok(())
}
