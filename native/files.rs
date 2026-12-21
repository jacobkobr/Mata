//! User Explorer actions. Never reachable from the model protocol.
#![forbid(unsafe_code)]
use crate::{
    db::Result,
    project::Project,
    review::{guard, key},
};
use mata_shared::FileAction as Op;
use std::{fs, io, os::windows::fs::MetadataExt, path::PathBuf};

fn child(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.into()
    } else {
        format!("{parent}/{name}")
    }
}
fn error(e: io::Error) -> String {
    match e.kind() {
        io::ErrorKind::AlreadyExists => {
            "An item already exists at that location. Choose another name.".into()
        }
        io::ErrorKind::PermissionDenied => {
            "Access denied. Check permissions and whether another program has this item open."
                .into()
        }
        _ => format!("File operation failed. {e}"),
    }
}
pub fn folder(p: &Project, name: &str) -> Result<PathBuf> {
    if !name.is_empty() && !p.folders.iter().any(|v| v == name) {
        return Err("Choose an indexed folder.".into());
    }
    guard(&p.root, &child(name, "guard"))?;
    Ok(p.root.join(name))
}
fn item(p: &Project, name: &str) -> Result<PathBuf> {
    if name.is_empty()
        || !(p.folders.iter().any(|s| s == name) || p.paths.iter().any(|s| s == name))
    {
        return Err("Select an indexed item and refresh Explorer.".into());
    }
    let _locks = guard(&p.root, name)?;
    let path = p.root.join(name);
    let meta = path.symlink_metadata().map_err(error)?;
    if meta.file_attributes() & 0x400 != 0 || meta.is_dir() != p.folders.iter().any(|s| s == name) {
        return Err("The selection changed or contains a link. Refresh Explorer.".into());
    }
    Ok(path)
}
fn check_tree(p: &Project, name: &str, out: &mut Vec<String>) -> Result<()> {
    let path = item(p, name)?;
    out.push(name.into());
    if path.is_dir() {
        for e in fs::read_dir(path).map_err(error)? {
            let part = e.map_err(error)?.file_name();
            check_tree(
                p,
                &child(name, part.to_str().ok_or("Unsupported filename")?),
                out,
            )?
        }
    }
    Ok(())
}
pub fn context(p: &Project, name: &str) -> Result<String> {
    let target = item(p, name)?;
    if target.is_file() {
        return Ok(format!("{name} ---\n{}", p.read(name)?));
    }
    let mut text = format!("{name}/ ---\n");
    for (i, path) in p
        .paths
        .iter()
        .filter(|f| f.starts_with(&format!("{name}/")))
        .enumerate()
    {
        let Ok(data) = p.read(path) else { continue };
        if i >= 30 || text.len() + data.len() + path.len() + 12 > 131072 {
            return Err("Folder exceeds 30 files or 128 KiB. Select a smaller folder.".into());
        }
        text.push_str(&format!("\n--- {path} ---\n{data}"));
    }
    if !text.contains("\n--- ") {
        return Err("No readable indexed text files.".into());
    }
    Ok(text)
}
pub fn execute(p: &Project, op: &Op) -> Result<Vec<(String, String)>> {
    let root = &p.root;
    match op {
        Op::Refresh => Ok(vec![]),
        Op::Reveal(name) => {
            let path = if name.is_empty() {
                folder(p, "")?
            } else {
                item(p, name)?
            };
            let mut command = std::process::Command::new(r"C:\Windows\explorer.exe");
            if path.is_file() {
                command.arg("/select,");
            }
            command.arg(path).spawn().map_err(error)?;
            Ok(vec![])
        }
        Op::Create(name, is_dir) => {
            key(name)?;
            let mut parent = String::new();
            let mut parts = name.split('/').peekable();
            while let Some(segment) = parts.next() {
                let path = child(&parent, segment);
                let _locks = guard(root, &path)?;
                if parts.peek().is_none() && !is_dir {
                    fs::File::create_new(root.join(&path)).map_err(error)?;
                } else if parts.peek().is_none() || !p.folders.contains(&path) {
                    fs::create_dir(root.join(&path)).map_err(error)?;
                }
                parent = path;
            }
            Ok(vec![(String::new(), name.clone())])
        }
        Op::Copy(from, to) | Op::Move(from, to) => {
            let _a = guard(root, from)?;
            let _b = guard(root, to)?;
            let source = item(p, from)?;
            let dest = root.join(to);
            if from == to
                || to
                    .to_lowercase()
                    .starts_with(&format!("{}/", from.to_lowercase()))
            {
                return Err("Choose a different destination outside the selected folder.".into());
            }
            let moving = matches!(op, Op::Move(..));
            if dest.try_exists().map_err(error)? && !(moving && from.eq_ignore_ascii_case(to)) {
                return Err(error(io::ErrorKind::AlreadyExists.into()));
            }
            let mut tree = vec![];
            check_tree(p, from, &mut tree)?;
            if moving {
                crate::replace::move_new(&source, &dest).map_err(error)?;
                Ok(vec![(from.clone(), to.clone())])
            } else {
                for path in tree {
                    let target = format!("{to}{}", &path[from.len()..]);
                    let _dst = guard(root, &target)?;
                    let _src = guard(root, &path)?;
                    let source = item(p, &path)?;
                    if source.is_dir() {
                        fs::create_dir(root.join(target)).map_err(error)?
                    } else {
                        let mut input = fs::File::open(source).map_err(error)?;
                        let mut output = fs::File::create_new(root.join(target)).map_err(error)?;
                        io::copy(&mut input, &mut output).map_err(error)?;
                    }
                }
                Ok(vec![(String::new(), to.clone())])
            }
        }
        Op::Trash(names) => {
            let filtered = roots(names);
            let mut paths = vec![];
            let mut locks = vec![];
            for name in &filtered {
                locks.extend(guard(root, name)?);
                check_tree(p, name, &mut vec![])?;
                paths.push(item(p, name)?);
            }
            if paths.is_empty() {
                return Err("Select a file or folder first.".into());
            }
            trash::delete_all(paths).map_err(|e| {
                format!(
                    "Recycle Bin operation failed. Refresh and inspect the remaining items. {e}"
                )
            })?;
            Ok(filtered
                .into_iter()
                .map(|path| (path, String::new()))
                .collect())
        }
        Op::Transfer(..) | Op::AttachMany(_) | Op::Context(_) => {
            Err("Use the context preview.".into())
        }
    }
}
fn roots(names: &[String]) -> Vec<String> {
    let mut items = names.to_owned();
    items.sort();
    items.dedup();
    items.retain(|s| !names.iter().any(|p| s.starts_with(&format!("{p}/"))));
    items
}
#[test]
fn create_move_copy_and_collisions() -> Result<()> {
    let temp = tempfile::Builder::new()
        .prefix("explorer-")
        .tempdir()
        .unwrap();
    let root = temp.path();
    let act = |op| execute(&Project::open(root.into())?, &op);
    let file = "Demo Project/src/main.rs";
    act(Op::Create(file.into(), false))?;
    fs::write(root.join(file), "fn main(){}").unwrap();
    for bad in [
        file,
        "../out",
        "/out",
        "C:/file",
        "x/aux",
        "bad.",
        "secrets.txt",
    ] {
        assert!(act(Op::Create(bad.into(), false)).is_err())
    }
    act(Op::Move(file.into(), "Demo Project/src/Main.rs".into()))?;
    act(Op::Copy("Demo Project/src".into(), "copy".into()))?;
    assert!(act(Op::Move("copy".into(), "copy/src".into())).is_err());
    assert!(
        act(Op::Copy(
            "copy/Main.rs".into(),
            "Demo Project/src/Main.rs".into()
        ))
        .is_err()
    );
    act(Op::Move("copy/Main.rs".into(), "result.rs".into()))?;
    assert_eq!(
        fs::read_to_string(root.join("result.rs")).unwrap(),
        "fn main(){}"
    );
    assert!(folder(&Project::open(root.into())?, "../").is_err());
    assert_eq!(roots(&["a/b".into(), "a".into(), "a".into()]), ["a"]);
    Ok(())
}

pub fn combined_context(p: &Project, names: &[String]) -> Result<String> {
    let mut text = Vec::new();
    let mut size = 0;
    let mut count = 0;
    for path in roots(names) {
        let data = context(p, &path)?;
        count += if p.folders.contains(&path) {
            data.matches("\n--- ").count()
        } else {
            1
        };
        size += data.len() + 2;
        if count > 30 || size > 131072 {
            return Err("Select at most 30 text files totaling 128 KiB.".into());
        }
        text.push(data)
    }
    Ok(text.join("\n\n"))
}
pub fn transfer(
    p: &Project,
    names: &[String],
    dir: &str,
    cut: bool,
    warn: &mut String,
) -> Result<Vec<(String, String)>> {
    folder(p, dir)?;
    let mut targets = std::collections::BTreeSet::new();
    let mut plan = vec![];
    for name in roots(names) {
        item(p, &name)?;
        let target = child(dir, name.rsplit('/').next().ok_or("Missing file name.")?);
        key(&target)?;
        if target
            .to_lowercase()
            .starts_with(&format!("{}/", name.to_lowercase()))
        {
            return Err("A folder cannot be moved or copied inside itself.".into());
        }
        if !targets.insert(target.to_lowercase())
            || p.root.join(&target).try_exists().map_err(error)?
        {
            return Err(format!(
                "{target} already exists. Rename or choose another destination."
            ));
        }
        plan.push(if cut {
            Op::Move(name, target)
        } else {
            Op::Copy(name, target)
        });
    }
    let mut done = vec![];
    for op in plan {
        match execute(p, &op) {
            Ok(changes) => done.extend(changes),
            Err(e) if done.is_empty() => return Err(e),
            Err(e) => {
                *warn = format!(
                    "Completed {} items before stopping. Check the destination. {e}",
                    done.len()
                );
                break;
            }
        }
    }
    Ok(done)
}
#[test]
fn transfer_checks_collisions_and_nested_selection() -> Result<()> {
    let tmp = tempfile::Builder::new().prefix("tree-").tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir_all(root.join("dst")).unwrap();
    for item in ["src/a.txt", "b.txt", "dst/b.txt"] {
        fs::write(root.join(item), item).unwrap()
    }
    let p = Project::open(root.into())?;
    let names = ["src".into(), "src/a.txt".into(), "b.txt".into()];
    let mut warning = String::new();
    assert!(transfer(&p, &names, "dst", true, &mut warning).is_err());
    assert!(root.join("src/a.txt").exists());
    assert_eq!(
        transfer(&p, &names[..2], "dst", true, &mut warning)?.len(),
        1
    );
    assert_eq!(
        fs::read_to_string(root.join("dst/src/a.txt")).unwrap(),
        "src/a.txt"
    );
    Ok(())
}
