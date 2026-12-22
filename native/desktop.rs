#![forbid(unsafe_code)]
use crate::engine::{self, Action};
use mata_shared::{Command, View};
use std::{
    sync::{
        Mutex,
        mpsc::{Receiver, SyncSender, sync_channel},
    },
    thread,
};
use tauri::{Manager, State, ipc::Channel};
type Update = Result<View, String>;
use std::sync::atomic::{AtomicBool, Ordering};
struct Bridge {
    dirty: AtomicBool,
    input: SyncSender<Action>,
    output: Mutex<Option<Receiver<Update>>>,
}
fn translate(cmd: Command) -> Action {
    use Command::*;
    match cmd {
        Session(t, op) => Action::Session(t, op),
        Appearance(settings) => Action::Appearance(settings),
        Save(t, edits) => Action::Save(t, edits),
        Side(e, path) => Action::Side(e, path),
        Files(epoch, op) => Action::Files(epoch, op),
        Workspace(epoch, op) => Action::Workspace(epoch, op),
        CloseProject(epoch) => Action::CloseProject(epoch),
        Terminal(op) => Action::Terminal(op),
        Catalog(op) => Action::Catalog(op),
        Library(op) => Action::Library(op),
        Generation(t, g) => Action::Generation(t, g),
        Compare(t, p, models, s, b) => Action::Compare(t, p, models, s, b),
        Candidate(t, id, i, a) => Action::Candidate(t, id, i, a),
        Git(t, op) => Action::Git(t, op),
        Replace(t, find, new) => Action::Replace(t, find, new),
        Checklist(t, id, plan) => Action::Checklist(t, id, plan),
        Resume(t) => Action::Resume(t),
        Mark(t, p, a) => Action::Mark(t, p, a),
        ArchiveView(b) => Action::ArchiveView(b),
        Fork(t, id) => Action::Fork(t, id),
        Find(e, s) => Action::Find(e, s),
        Jump(s, n) => Action::Jump(s, n),
        Open(m, t) => Action::Open(m, t),
        New(m) => Action::New(m),
        Search(s) => Action::Search(s),
        Draft(t, s) => Action::Draft(t, s),
        Rename(t, s) => Action::Rename(t, s),
        Delete(t) => Action::Delete(t),
        Send(t, p, m, s, true) => Action::Fresh(t, p, m, s),
        Send(t, p, m, s, false) => Action::Send(t, p, m, s),
        Retry(t, p, m) => Action::Retry(t, p, m),
        Test(p) => Action::Test(p),
        Stop => Action::Stop,
        Back => Action::Back,
        Handoff(t, s) => Action::Handoff(t, s),
        Edit(t, p, m, s) => Action::Edit(t, p, m, s),
        RequestCheck(f, folder) => Action::RequestCheck(f, folder),
        AnswerCheck(id, ok) => Action::AnswerCheck(id, ok),
        CloseFile => Action::CloseFile,
        Folder => Action::Folder,
        Read(p) => Action::Read(p),
        Attach => Action::Attach,
        Toggle(path, index, value) => Action::Toggle(path, index, value),
        Decide(t, b) => Action::Decide(t, b),
        Undo(t) => Action::Undo(t),
        Import => Action::PickImport,
        ConfirmImport(b) => Action::ConfirmImport(b),
    }
}
#[tauri::command]
fn editor_dirty(dirty: bool, bridge: State<'_, Bridge>) {
    bridge.dirty.store(dirty, Ordering::Release)
}
#[tauri::command]
fn dispatch(cmd: Command, bridge: State<'_, Bridge>) -> Result<(), String> {
    bridge
        .input
        .try_send(translate(cmd))
        .map_err(|_| "Mata is busy. Please try again.".into())
}
#[tauri::command]
async fn subscribe(events: Channel<Update>, bridge: State<'_, Bridge>) -> Result<(), String> {
    let rx = bridge
        .output
        .lock()
        .map_err(|_| "Session unavailable")?
        .take()
        .ok_or("Window already connected")?;
    tauri::async_runtime::spawn_blocking(move || {
        for update in rx {
            if events.send(update).is_err() {
                break;
            }
        }
    })
    .await
    .map_err(|_| "Display channel closed".to_string())
}
pub fn alert(s: &str) {
    rfd::MessageDialog::new()
        .set_title("Mata")
        .set_description(s)
        .show();
}
pub fn run(file: String) {
    let (input, actions) = sync_channel(64);
    let (updates, output) = sync_channel(3);
    let worker = thread::spawn(move || engine::run(file, actions, updates));
    #[cfg(debug_assertions)]
    if std::env::args().any(|a| a == "--visual-harness") {
        let printer = thread::spawn(move || {
            for v in output {
                if let Ok(line) = serde_json::to_string(&v) {
                    println!("{line}")
                }
            }
        });
        for line in std::io::stdin().lines().map_while(Result::ok) {
            if let Ok(cmd) = serde_json::from_str(&line)
                && input.send(translate(cmd)).is_err()
            {
                break;
            }
        }
        drop(input);
        let _ = worker.join();
        let _ = printer.join();
        return;
    }
    let result = tauri::Builder::default()
        .manage(Bridge {
            dirty: AtomicBool::new(false),
            input: input.clone(),
            output: Mutex::new(Some(output)),
        })
        .invoke_handler(tauri::generate_handler![subscribe, dispatch, editor_dirty])
        .build(tauri::generate_context!());
    match result {
        Ok(app) => app.run(|app, event| {
            if let tauri::RunEvent::WindowEvent {
                event: tauri::WindowEvent::CloseRequested { ref api, .. },
                ..
            } = event
                && app.state::<Bridge>().dirty.load(Ordering::Acquire)
                && rfd::MessageDialog::new()
                    .set_title("Unsaved files")
                    .set_description("Close Mata and discard all unsaved editor changes?")
                    .set_buttons(rfd::MessageButtons::YesNo)
                    .show()
                    != rfd::MessageDialogResult::Yes
            {
                api.prevent_close();
            }
            if let tauri::RunEvent::Exit = event {
                let state = app.state::<Bridge>();
                if let Ok(mut output) = state.output.lock() {
                    output.take();
                }
                let _ = state.input.try_send(Action::Quit);
            }
        }),
        Err(_) => alert("Could not launch Mata. Check your WebView2 installation."),
    }
    drop(input);
    let _ = worker.join();
}
