# Mata

Mata is a desktop AI workspace built in Rust for local chat and software development.

Chat and Code share a [llama.cpp](https://github.com/ggml-org/llama.cpp) backend. Connect to a running server or load a GGUF model and let Mata start the server locally.

## Features

- Search your chats, branch off an answer, drop in a text file or compare replies from two models.
- Import a GGUF or browse Hugging Face and download one from the app. You can adjust the context size, GPU layers and generation settings.
- Search across project folders, edit files side by side and run PowerShell terminals in tabs or splits.
- Use **File → Task folders** to include multiple projects in one coding task. Save the selection as the default for new tasks in the primary project.
- Ask questions about the code, plan a change or request an edit. Review the diff across folders, select individual changes and test them on a temporary copy before applying them.
- Review staged and unstaged changes in the Source Control sidebar. Stage individual hunks, commit, switch branches, fetch, pull and push.

## Running Mata

Mata is in active development and has been tested on Windows x64. After [building from source](#building), run the following command from the repository root in PowerShell.

```powershell
.\target\release\mata.exe
```

To run a model locally, install llama.cpp with WinGet (`winget install ggml.llamacpp`), then open **Manage models** and load a GGUF you've imported or downloaded. If you're running your own server, the default is `http://127.0.0.1:8081/v1` with the model alias `mata-local`.

Ctrl+Tab switches between Chat and Code. Ctrl+Shift+P opens the command palette. To open a project directly, run `.\target\release\mata.exe --project "C:\path\to\your\project"`.

Mata keeps chats and drafts in an unencrypted SQLite database under `%LOCALAPPDATA%\MataRust`. To import conversations, select `chats.json` with `messages.json` in the same directory.

## Trying out Code

If you don't want to try the agent on your own repo yet, this opens Mata with a fresh profile and a small Rust project under `target`. It's a local Git repo with no remote.

```powershell
node automation/desktop.mjs --demo
```

1. Hit Ctrl+Shift+P and pick **Run tests**. Review the command and choose **Run once**. The test fails because `double(3)` returns 5.
2. Open `src/lib.rs`, choose **Agent** and ask it to fix `doubles_three` by replacing `n + 2` with `n * 2`, leaving the test alone.
3. Review the diff, apply the change and run the test again. It should pass. There are two unrelated files in Source Control so you can check that the agent left them alone.

Only open projects you trust. Tests, Git hooks and terminal commands run with your Windows account permissions, even when you're testing a copy.

## Building

You'll need Git, Node.js 24, Rust with the MSVC toolchain, the Visual Studio C++ build tools, Windows SDK and WebView2. The first build downloads the dependencies.

```powershell
git clone https://github.com/jacobkobr/Mata.git
Set-Location Mata
rustup target add wasm32-unknown-unknown
cargo install trunk --locked --version 0.22.2
cargo install wasm-bindgen-cli --locked --version 0.2.130
npm.cmd ci --prefix automation --ignore-scripts
cargo fetch --locked --target x86_64-pc-windows-msvc --target wasm32-unknown-unknown
```

Build the UI first since the desktop app bundles it into the executable.

```powershell
Push-Location web
trunk build --release --locked
Pop-Location
cargo build --release --locked
```

For a quicker development build, leave off `--release` in the Trunk command and use `cargo build --locked --profile workbench`. That puts the app in `target\workbench`.

## Stack

The Rust backend uses Tauri 2 and SQLite. The interface is built with Leptos and compiled to WebAssembly. CodeMirror powers the editor and xterm.js renders the terminal.

## License

MIT, see [LICENSE](LICENSE). Third-party notices are under **Settings → About → Open-source licenses**.
