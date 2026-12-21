// Suppress WebView menus without stopping session, file or editor handlers.
window.addEventListener('contextmenu', event => event.preventDefault(), {capture: true})

// The Playwright harness supplies the same two bindings before page load.
window.mataEditorDirty = dirty => {
  if (window.__TAURI__) window.__TAURI__.core.invoke("editor_dirty",{dirty})
}
if (window.__TAURI__) {
  const { invoke, Channel } = window.__TAURI__.core;
  let receive;
  const failed = error => receive(JSON.stringify({Err: String(error)}));
  window.mataConnect = callback => {
    receive = callback;
    const events = new Channel();
    events.onmessage = data => receive(JSON.stringify(data));
    invoke("subscribe", {events}).catch(failed);
  };
  // Concurrent WebView requests can reach the native queue out of order.
  // Wait only for each enqueue, never for the underlying task to finish.
  let queued = Promise.resolve();
  window.mataDispatch = value => {
    const cmd = JSON.parse(value);
    queued = queued.then(() => invoke("dispatch", {cmd})).catch(failed);
  };
}

window.mataNotices = async () => {
  const file = await fetch('./vendor/THIRD_PARTY.txt')
  if (!file.ok) throw Error('Missing local notice file')
  return file.text()
}

// The native close request still passes through the unsaved-files guard.
if (window.__TAURI__) {
  const appWindow = window.__TAURI__.window.getCurrentWindow()
  const syncFrame = async () => {
    const maximized = await appWindow.isMaximized()
    document.documentElement.classList.toggle('maximized',maximized)
    const button = document.getElementById('maximize')
    if (button) {
      button.title = maximized ? 'Restore down' : 'Maximize'
      button.setAttribute('aria-label',button.title)
    }
  }
  window.addEventListener('resize',syncFrame)
  window.addEventListener('load',syncFrame)
  document.addEventListener('click',async event=>{
    const action = event.target.closest('.window-controls button')?.id
    if (action === 'minimize') await appWindow.minimize()
    if (action === 'maximize') { await appWindow.toggleMaximize(); await syncFrame() }
    if (action === 'close-window') await appWindow.close()
  })
} else {
  document.documentElement.classList.add('web-preview')
}
