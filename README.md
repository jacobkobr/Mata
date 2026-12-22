# Mata

Mata is a Windows desktop app for chatting with local models and working on code. It’s built in Rust and uses [llama.cpp](https://github.com/ggml-org/llama.cpp) for inference.

**Chat** lets you search conversations, branch from a reply, attach text files and compare responses from different models.

**Code** brings the editor, terminal, Git and coding agent into one workspace. A task can span multiple repositories. You can review changes across all of them in one diff and run tests before applying individual hunks.

## Getting started

Mata is in active development on Windows x64. [Build from source](#building-from-source), then choose how to run your model.

### Load a local model

Install llama.cpp with WinGet and launch Mata from the repository root.

```powershell
winget install ggml.llamacpp
.\target\release\mata.exe
```

Open **File → Manage models**. Choose **Import GGUF** for a file on disk or **Browse catalog** to download a model from Hugging Face. Set the context size and GPU layers, then select **Load**. Set GPU layers to `0` for CPU inference.

### Connect to a running server

If llama.cpp is already running, launch `.\target\release\mata.exe` directly. Mata defaults to `http://127.0.0.1:8081/v1` and the model alias `mata-local`. Open **File → Manage models → Server settings** to change the port, test the connection and select a model.

## Working with code

Open a project with **File → Open folder** or pass its path at launch.

```powershell
.\target\release\mata.exe --project "C:\path\to\project"
```

Choose a mode beside the prompt.

| Mode | Behavior |
| --- | --- |
| Ask | Answers questions using relevant files from the selected folders. |
| Plan | Produces a checklist without changing files. |
| Agent | Proposes edits for review. You choose which files and hunks to apply. |

For related repositories, such as an API and its client, open **File → Task folders**. Add the second folder to the workspace and select it for the task. You can reuse that selection for new tasks in the primary project.

Open the command palette with `Ctrl+Shift+P` and choose **Run tests**. With a proposal pending, Mata runs the approved command against a temporary copy of indexed text files and selected edits. Otherwise, it runs in the working tree.

> Only run commands in projects you trust. Tests, Git hooks and terminal commands run with your Windows account permissions, including when testing a temporary copy.

### Keyboard shortcuts

| Action | Shortcut |
| --- | --- |
| Switch between Chat and Code | `Ctrl+Tab` |
| Search conversations | `Ctrl+K` |
| Open the command palette | `Ctrl+Shift+P` |
| Open a file | `Ctrl+P` |
| Search project files | `Ctrl+Shift+F` |
| Show source control | `Ctrl+Shift+G` |
| Toggle the terminal | <kbd>Ctrl</kbd> + <kbd>&#96;</kbd> |

## Local data

Mata stores conversations and drafts in an unencrypted SQLite database at `%LOCALAPPDATA%\MataRust\history.sqlite3`. Set `MATA_PROFILE` to a different directory before launching Mata to use a separate profile.

To import conversations, choose **Import chats** in **Server settings** and select `chats.json`. The corresponding `messages.json` must be in the same directory.

## Building from source

The desktop application uses Rust and Tauri 2. Trunk compiles the Leptos interface to WebAssembly. The desktop build embeds the generated UI, including CodeMirror and xterm.js.

Install Git, Node.js 24, Rust with the MSVC toolchain, Visual Studio C++ Build Tools, the Windows SDK and WebView2. Run the following commands in PowerShell.

```powershell
git clone https://github.com/jacobkobr/Mata.git
Set-Location Mata

rustup target add wasm32-unknown-unknown
cargo install trunk --locked --version 0.22.2
cargo install wasm-bindgen-cli --locked --version 0.2.130
npm.cmd ci --prefix automation --ignore-scripts
cargo fetch --locked --target x86_64-pc-windows-msvc --target wasm32-unknown-unknown
```

Build the interface first, then the executable.

```powershell
Push-Location web
trunk build --release --locked
Pop-Location
cargo build --release --locked
```

For faster local builds, use `trunk build --locked` in `web` and `cargo build --locked --profile workbench` at the repository root. The development executable is `target\workbench\mata.exe`.

### Development checks

```powershell
cargo fmt --all --check
cargo clippy --locked -p mata-ui --target wasm32-unknown-unknown -- -D warnings
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --profile workbench
```

## License

[MIT](LICENSE). Third-party notices are available under **Help → Open-source licenses**.
