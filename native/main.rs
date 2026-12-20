#![windows_subsystem = "windows"]
mod db;
mod engine;
mod import;
mod provider;
mod window;
fn main() {
    let path = std::env::var_os("MATA_PROFILE")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
                .join("MataRust")
        });
    if std::fs::create_dir_all(&path).is_err() {
        window::alert("Cannot create Mata profile.");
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
        window::alert("Profile is locked or inaccessible.");
        return;
    };
    let Some(file) = path.join("history.sqlite3").to_str().map(String::from) else {
        window::alert("Invalid profile path");
        return;
    };
    window::run(file);
}
mod replace;
mod review;
mod source;
