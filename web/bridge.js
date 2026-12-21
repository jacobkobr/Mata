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
  window.mataDispatch = value => invoke("dispatch", {cmd: JSON.parse(value)}).catch(failed);
}

window.mataNotices = async () => {
  const file = await fetch('./vendor/THIRD_PARTY.txt')
  if (!file.ok) throw Error('Missing local notice file')
  return file.text()
}
