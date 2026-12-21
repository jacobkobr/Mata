# Mata

Desktop app for chatting with local models and working on code. This is the Rust rebuild of Mata. The original Electron app is still on [master](https://github.com/jacobkobr/Mata/tree/master).

Chat and Code can use the same model through llama.cpp. If you've already got a server running you can point Mata at it, or you can pick a GGUF and have Mata start the server for you.

## Features

- Search your chats, branch off an answer, drop in a text file or compare replies from two models.
- Import a GGUF or browse Hugging Face and download one from the app. You can adjust the context size, GPU layers and generation settings.
- Open a folder in Code, search across files, edit two files in a split view and run PowerShell terminals in separate tabs or splits.
- Ask questions about a project, put together a plan or have the agent propose changes. You can pick which parts of the diff to apply and run tests against a copy first.
- Review staged and unstaged changes in the Source Control sidebar. Stage individual hunks, commit, switch branches, fetch, pull and push.

## Running it

This branch is still a work in progress. So far it's been tested on Windows x64. Once you've [built it](#building), run this from the repo folder in PowerShell.

```powershell
.\target\release\mata.exe
```

For a local model you'll need [llama.cpp](https://github.com/ggml-org/llama.cpp). Install it with WinGet (`winget install ggml.llamacpp`), then open **Manage models** and load a GGUF you've imported or downloaded. If you're running your own server, the default is `http://127.0.0.1:8081/v1` with the model alias `mata-local`.

Ctrl+Tab switches between Chat and Code. Ctrl+Shift+P opens the command palette. To open a project directly, run `.\target\release\mata.exe --project "C:\path\to\your\project"`.

Mata keeps chats and drafts in an unencrypted SQLite database under `%LOCALAPPDATA%\MataRust`. The old app's files are separate. You can import old conversations from `chats.json` if you still have `messages.json` beside it.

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
git clone --branch rewrite/rust https://github.com/jacobkobr/Mata.git Mata-Rust
Set-Location Mata-Rust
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

Rust, Tauri 2, Leptos, SQLite, CodeMirror and xterm.js. There's also an experimental OpenCode integration. The default agent works without it.

## License

MIT, see [LICENSE](LICENSE). Third-party notices are under **Settings → About → Open-source licenses**.
