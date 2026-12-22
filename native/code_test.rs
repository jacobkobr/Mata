use super::*;
use std::{
    fs,
    io::{Read, Write},
    net::TcpListener,
    process::Command,
    thread,
};
#[test]
fn proposed_fix() -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port().to_string();
    let dir = std::env::temp_dir().join(format!("mata-fix-{}-{port}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let file = dir.join("lib.rs");
    let original =
        "fn double(n:i32)->i32 { n+2 }\n#[test] fn doubles_three(){ assert_eq!(double(3),6); }\n";
    fs::write(&file, original).unwrap();
    let git = |args: &[&str]| {
        assert!(
            Command::new("git")
                .args(args)
                .current_dir(&dir)
                .output()
                .unwrap()
                .status
                .success()
        )
    };
    git(&["init"]);
    fs::write(dir.join("notes"), "base").unwrap();
    git(&["add", "lib.rs", "notes"]);
    git(&[
        "-c",
        "user.name=Mata Test",
        "-c",
        "user.email=test@example.invalid",
        "-c",
        "commit.gpgsign=false",
        "commit",
        "-m",
        "fixture",
    ]);
    fs::write(dir.join("notes"), "local edit").unwrap();
    fs::write(dir.join("extra"), "untracked").unwrap();
    let focused = || {
        let exe = dir.join("check.exe");
        assert!(
            Command::new("rustc")
                .current_dir(&dir)
                .args(["--test", "lib.rs", "-o", "check.exe"])
                .output()
                .unwrap()
                .status
                .success()
        );
        Command::new(exe)
            .arg("doubles_three")
            .output()
            .unwrap()
            .status
            .success()
    };
    assert!(!focused());
    let server = thread::spawn(move || {
        for i in 0..5 {
            let (mut s, _) = listener.accept().unwrap();
            s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            let mut request = Vec::new();
            loop {
                let mut buf = [0; 4096];
                let n = s.read(&mut buf).unwrap();
                assert_ne!(n, 0);
                request.extend_from_slice(&buf[..n]);
                if let Some(index) = request.windows(4).position(|p| p == b"\r\n\r\n")
                    && let Ok(body) =
                        serde_json::from_slice::<serde_json::Value>(&request[index + 4..])
                {
                    if i < 2 {
                        assert!(body.to_string().contains("doubles_three"));
                    } else {
                        assert!(!body.to_string().contains("private"));
                        assert_eq!(
                            body["messages"].as_array().unwrap().len(),
                            if i == 4 { 3 } else { 1 }
                        );
                        assert_eq!(body["messages"][0]["content"], "approved");
                    }
                    assert!(!body.to_string().contains("untracked"));
                    break;
                }
            }
            let proposal =
                json!({"ops":[{"op":"replace","path":"lib.rs","old":"n+2","new":"n*2"}]});
            let event = json!({"choices":[{"delta":{"content":proposal.to_string()}}]});
            write!(
                s,
                "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\ndata: {event}\n\ndata: [DONE]\n\n"
            )
            .unwrap();
        }
    });
    let mut e = Engine::new(Db::open(":memory:")?)?;
    e.mount(dir.clone())?;
    let t = e.view.thread;
    for accept in [false, true] {
        e.act(Action::Edit(
            t,
            port.clone(),
            "fixture".into(),
            "fix double".into(),
        ))?;
        e.open(0, Thread(0))?;
        let started = Instant::now();
        while e.active.is_some() {
            assert!(started.elapsed() < Duration::from_secs(5));
            thread::sleep(Duration::from_millis(10));
            e.poll()?;
        }
        assert!(!e.view.messages.iter().any(|m| m.prompt.contains("double")));
        assert!(e.view.preview.is_none());
        e.open(1, t)?;
        assert!(!e.view.changes.is_empty(), "{:?}", e.view.activity);
        assert!(e.view.changes[0].parts[0].new.contains("n*2"));
        assert_eq!(fs::read_to_string(&file).unwrap(), original);
        e.act(Action::Decide(t, accept))?;
        if !accept {
            assert_eq!(fs::read_to_string(&file).unwrap(), original);
        }
    }
    e.create(0)?;
    let chat = e.view.thread;
    e.db.sql(&format!("INSERT INTO turns(thread,prompt,answer,model,state) VALUES({},'private file','private summary','local','Complete')",chat.0))?;
    for a in [
        Action::Fresh(chat, port.clone(), "fixture".into(), "approved".into()),
        Action::Retry(chat, port.clone(), "fixture".into()),
        Action::Send(chat, port.clone(), "fixture".into(), "follow up".into()),
    ] {
        e.act(a)?;
        let started = Instant::now();
        while e.active.is_some() {
            assert!(started.elapsed() < Duration::from_secs(5));
            thread::sleep(Duration::from_millis(10));
            e.poll()?;
        }
        assert_eq!(e.view.status, "Complete");
    }
    e.act(Action::Handoff(chat, "approved".into()))?;
    assert_eq!(e.view.mode, 1);
    assert_eq!(e.view.draft, "approved");
    assert_eq!(e.view.origin, Some(chat));
    assert!(!e.view.messages.iter().any(|m| m.prompt.contains("private")));
    e.act(Action::Back)?;
    assert_eq!(e.view.thread, chat);
    server.join().unwrap();
    assert!(focused());
    assert_eq!(fs::read(dir.join("notes")).unwrap(), b"local edit");
    assert_eq!(fs::read(dir.join("extra")).unwrap(), b"untracked");
    fs::remove_dir_all(dir).unwrap();
    Ok(())
}

#[test]
fn persistent_workspace_session_boundaries() -> Result<()> {
    use mata_shared::WorkspaceAction as Root;
    let temp = tempfile::Builder::new()
        .prefix("workspace-")
        .tempdir()
        .unwrap();
    let left = temp.path().join("Left");
    let right = temp.path().join("Other project");
    let path = temp.path().join("profile.db");
    let db = path.to_str().unwrap();
    for dir in [&left, &right] {
        fs::create_dir(dir).unwrap();
        fs::write(dir.join("data.txt"), dir.to_string_lossy().as_bytes()).unwrap();
    }
    let mut e = Engine::new(Db::open(db)?)?;
    let chat = e.view.thread;
    e.add_folders(vec![left.clone(), right.clone(), left.clone()])?;
    let first = e.view.thread;
    use mata_shared::SessionAction as Op;
    e.act(Action::Session(first, Op::Section("Test’s section".into())))?;
    e.act(Action::Session(first, Op::Unread(true)))?;
    assert!(e.view.unread);
    assert!(
        e.act(Action::Session(
            first,
            Op::Move(temp.path().to_string_lossy().into())
        ))
        .is_err()
    );
    e.act(Action::Draft(first, "unsent".into()))?;
    assert_eq!(e.view.roots.len(), 2);
    assert!(
        e.workspace(Root::Select(temp.path().to_string_lossy().into()))
            .is_err()
    );
    e.workspace(Root::NewTask(right.to_string_lossy().into()))?;
    let second = e.view.thread;
    assert_ne!(first, second);
    assert!(e.view.draft.is_empty());
    e.act(Action::Rename(first, "Background task".into()))?;
    e.act(Action::Mark(first, true, false))?;
    assert_eq!(e.view.thread, second);
    assert!(e.act(Action::Delete(chat)).is_err());
    assert!(
        e.workspace(Root::Jump(
            left.to_string_lossy().into(),
            "data.txt".into(),
            1
        ))
        .is_err()
    );
    drop(e);
    let mut e = Engine::new(Db::open(db)?)?;
    e.open(1, Thread(0))?;
    assert_eq!(e.view.roots.len(), 2);
    assert!(
        e.view
            .list
            .iter()
            .any(|r| r.thread == first && r.pinned && r.title == "Background task")
    );
    assert!(
        e.view
            .list
            .iter()
            .any(|r| r.thread == first && r.unread && r.section == "Test’s section")
    );
    e.act(Action::Open(1, first))?;
    assert!(!e.view.unread);
    assert_eq!(e.view.section, "Test’s section");
    assert_eq!(e.view.draft, "unsent");
    assert_eq!(e.view.root, left.to_string_lossy());
    let loose = e
        .view
        .list
        .iter()
        .find(|s| s.project.is_empty())
        .unwrap()
        .thread;
    e.act(Action::Open(1, loose))?;
    assert_eq!(e.view.thread, loose);
    assert!(e.project.is_none() && e.view.root.is_empty());
    assert_eq!(e.view.roots.len(), 2);
    e.workspace(Root::Select(left.to_string_lossy().into()))?;
    assert_eq!(e.view.thread, first);
    e.workspace(Root::NewTask(String::new()))?;
    assert_ne!(e.view.thread, loose);
    assert!(e.project.is_none() && e.view.root.is_empty());
    assert_eq!(e.view.roots.len(), 2);
    e.act(Action::Open(1, first))?;
    assert_eq!(e.view.draft, "unsent");
    e.workspace(Root::Remove(right.to_string_lossy().into()))?;
    assert!(
        e.workspace(Root::Select(right.to_string_lossy().into()))
            .is_err()
    );
    assert!(right.join("data.txt").is_file());
    assert!(e.view.list.iter().any(|r| r.thread == second));
    Ok(())
}

#[test]
fn task_scope_keeps_same_named_files_distinct() -> Result<()> {
    use mata_shared::{SessionAction::TaskFolders, WorkspaceAction as Root};
    let temp = tempfile::Builder::new()
        .prefix("multi-test-")
        .tempdir()
        .unwrap();
    let a = temp.path().join("left").join("app");
    let b = temp.path().join("right").join("app");
    let third = temp.path().join("excluded");
    for (dir, text) in [(&a, "client"), (&b, "server"), (&third, "excluded")] {
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::write(dir.join("src/lib.rs"), text).unwrap();
    }
    let ap = a.to_string_lossy().to_string();
    let bp = b.to_string_lossy().to_string();
    let file = temp.path().join("test.db");
    let db = file.to_str().unwrap();
    let mut e = Engine::new(Db::open(db)?)?;
    e.add_folders(vec![a.clone(), b.clone()])?;
    let t = e.view.thread;
    assert!(
        e.act(Action::Session(
            t,
            TaskFolders(vec![third.to_string_lossy().into()], false)
        ))
        .is_err()
    );
    assert!(
        e.act(Action::Session(t, TaskFolders(vec![ap.clone()], false)))
            .is_err()
    );
    e.act(Action::Session(t, TaskFolders(vec![bp.clone()], true)))?;
    e.create(1)?;
    assert_eq!(e.view.task_folders, std::slice::from_ref(&bp));
    e.act(Action::Open(1, t))?;
    let task = load_task(&e.db, t)?;
    let scope = e
        .project
        .as_ref()
        .unwrap()
        .scoped(&task.folders, &e.view.roots)?;
    assert!(scope.read("src/lib.rs").is_err());
    assert!(scope.read("excluded/src/lib.rs").is_err());
    let mut agent = Agent::begin(t, task, &scope, None, String::new())?;
    assert!(agent.context().contains("client") && agent.context().contains("server"));
    assert!(
        agent
            .step(
                &scope,
                r#"{"ops":[{"op":"create","path":"app-2/../escape","content":"bad"}]}"#
            )
            .is_err()
    );
    assert!(
        agent
            .step(
                &scope,
                r#"{"ops":[{"op":"create","path":"excluded/test.txt","content":"bad"}]}"#
            )
            .is_err()
    );
    agent.step(&scope,r#"{"ops":[{"op":"write","path":"app/src/lib.rs","content":"client2"},{"op":"write","path":"app-2/src/lib.rs","content":"server2"}]}"#)?;
    let copy = agent.task.changes.isolate(&scope)?;
    assert_eq!(
        fs::read_to_string(copy.path().join("app-2/src/lib.rs")).unwrap(),
        "server2"
    );
    save_task(&e.db, t, &agent.task)?;
    drop(e);
    let mut e = Engine::new(Db::open(db)?)?;
    e.mount_thread(a.clone(), t)?;
    let decide = Action::Decide(t, true);
    assert!(
        e.act(Action::Session(t, TaskFolders(vec![], false)))
            .is_err()
    );
    fs::write(b.join("src/lib.rs"), "manual").unwrap();
    assert!(e.act(decide).is_err());
    assert_eq!(fs::read_to_string(a.join("src/lib.rs")).unwrap(), "client");
    fs::write(b.join("src/lib.rs"), "server").unwrap();
    e.workspace(Root::Remove(bp.clone()))?;
    assert!(e.act(Action::Decide(t, true)).is_err());
    e.add_folders(vec![b.clone()])?;
    e.act(Action::Decide(t, true))?;
    assert_eq!(fs::read_to_string(b.join("src/lib.rs")).unwrap(), "server2");
    assert_eq!(fs::read_to_string(a.join("src/lib.rs")).unwrap(), "client2");
    e.act(Action::Undo(t))?;
    assert_eq!(fs::read_to_string(b.join("src/lib.rs")).unwrap(), "server");
    assert_eq!(fs::read_to_string(a.join("src/lib.rs")).unwrap(), "client");
    e.create(1)?;
    assert!(e.view.task_folders.is_empty());
    Ok(())
}
