#![windows_subsystem = "windows"]
mod agent;
mod catalog;
mod checks;
mod db;
mod desktop;
mod engine;
mod files;
mod gguf;
mod git;
mod import;
mod library;
mod opencode;
mod project;
mod provider;
mod search;
fn main() {
    let path = std::env::var_os("MATA_PROFILE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
                .join("MataRust")
        });
    if std::fs::create_dir_all(&path).is_err() {
        desktop::alert("Cannot create Mata profile.");
        return;
    }
    let Ok(_lock) = std::os::windows::fs::OpenOptionsExt::share_mode(
        std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false),
        0,
    )
    .open(path.join("session.lock")) else {
        desktop::alert("Profile is locked or inaccessible.");
        return;
    };
    let Some(file) = path.join("history.sqlite3").to_str().map(String::from) else {
        desktop::alert("Invalid profile path");
        return;
    };
    desktop::run(file);
}
mod replace;
mod review;
mod source;
mod terminal;
