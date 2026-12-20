//! Win32 boundary. All HWNDs belong to this thread. Control messages with
//! borrowed buffers are synchronous and never retain pointers across calls.
use crate::engine::{self, Action::*, Thread, View};
use std::{
    ptr::{null, null_mut},
    sync::mpsc::sync_channel,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::Dialogs::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn alert(s: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            w(s).as_ptr(),
            w("Mata").as_ptr(),
            MB_ICONWARNING,
        );
    }
}
fn get(h: HWND) -> String {
    unsafe {
        let mut s = vec![0; GetWindowTextLengthW(h) as usize + 1];
        let n = GetWindowTextW(h, s.as_mut_ptr(), s.len() as i32);
        String::from_utf16_lossy(&s[..n as usize])
    }
}
fn set(h: HWND, s: &str) {
    unsafe {
        SetWindowTextW(h, w(s).as_ptr());
    }
}
const CLICK: u32 = WM_APP + 1;
unsafe extern "system" fn proc(h: HWND, msg: u32, a: usize, b: isize) -> isize {
    // Only Windows invokes this callback with the registered class's parameters.
    unsafe {
        let dark = GetWindowLongPtrW(h, GWLP_USERDATA) != 0;
        let paper = if dark { 0x252321 } else { 0xf6f9fa };
        let ink = if dark { 0xe7eeef } else { 0x302b26 };
        match msg {
            WM_ERASEBKGND => {
                let mut rect = RECT::default();
                GetClientRect(h, &mut rect);
                let fill = CreateSolidBrush(paper);
                FillRect(a as HDC, &rect, fill);
                DeleteObject(fill);
                1
            }
            WM_COMMAND => {
                if a >> 16 == 0 || a >> 16 == 1 {
                    PostMessageW(h, CLICK, a & 65535, 0);
                }
                0
            }
            WM_DRAWITEM => {
                let item = &*(b as *const windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT);
                let dc = item.hDC;
                let mut rect = item.rcItem;
                let selected = item.CtlID == 13
                    || item.CtlID == 1 && get(h).ends_with("Chat")
                    || item.CtlID == 2 && get(h).ends_with("Code");
                let color = if item.itemState & 1 != 0 {
                    0x584c31
                } else if selected {
                    0x525b25
                } else if dark {
                    0x423d37
                } else {
                    0xe6eceb
                };
                let fill = CreateSolidBrush(color);
                FillRect(dc, &rect, fill);
                DeleteObject(fill);
                SetTextColor(
                    dc,
                    if selected || item.itemState & 1 != 0 {
                        0xffffff
                    } else {
                        ink
                    },
                );
                SetBkMode(dc, TRANSPARENT as i32);
                DrawTextW(
                    dc,
                    w(&get(item.hwndItem)).as_ptr(),
                    -1,
                    &mut rect,
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                );
                if item.itemState & 16 != 0 {
                    DrawFocusRect(dc, &rect);
                }
                1
            }
            WM_CLOSE => {
                PostQuitMessage(0);
                0
            }
            WM_GETMINMAXINFO => {
                (*(b as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 760, y: 550 };
                0
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORLISTBOX => {
                let dc = a as HDC;
                let bg = if msg == WM_CTLCOLOREDIT || matches!(GetDlgCtrlID(b as HWND), 5 | 10) {
                    if dark { 0x302d2a } else { 0xffffff }
                } else {
                    paper
                };
                SetTextColor(
                    dc,
                    if GetDlgCtrlID(b as HWND) == 14 {
                        if dark { 0xc3e7a0 } else { 0x526332 }
                    } else {
                        ink
                    },
                );
                SetBkColor(dc, bg);
                SetDCBrushColor(dc, bg);
                GetStockObject(DC_BRUSH) as isize
            }
            _ => DefWindowProcW(h, msg, a, b),
        }
    }
}
fn layout(c: &[HWND], x: i32, y: i32) {
    let left = 218 + (x - 1020).max(0) / 2;
    let width = (x - 246).min(774);
    let place = |n: usize, a, b, d, e| unsafe {
        MoveWindow(c[n], a, b, d, e, 1);
    };
    place(1, 16, 16, 86, 34);
    place(2, 104, 16, 86, 34);
    place(3, 16, 64, 174, 34);
    place(21, 16, 112, 174, 24);
    place(4, 16, 138, 174, 30);
    place(5, 16, 180, 174, y - 362);
    place(25, 16, y - 164, 102, 32);
    place(26, 122, y - 164, 68, 32);
    place(22, 16, y - 119, 174, 24);
    place(6, 16, y - 92, 174, 30);
    place(7, 16, y - 54, 86, 32);
    place(17, 104, y - 54, 86, 32);
    place(18, left, 24, 118, 28);
    place(8, left + 118, 20, 66, 30);
    place(12, left + 192, 18, 70, 32);
    place(9, left + 274, 20, width - 356, 320);
    place(27, left + width - 72, 18, 72, 32);
    place(10, left, 79, width, y - 295);
    place(14, left, y - 206, width, 42);
    place(11, left, y - 158, width, 90);
    place(24, left + width - 222, y - 56, 105, 36);
    place(23, left + 212, y - 56, 125, 36);
    place(19, left + 212, y - 56, 98, 36);
    place(20, left + 314, y - 56, 76, 36);
    place(13, left + width - 110, y - 56, 110, 36);
    place(15, left, y - 56, 104, 36);
    place(16, left + 112, y - 56, 90, 36);
}
fn choose(h: HWND) -> Option<std::path::PathBuf> {
    let mut name = [0u16; 4096];
    unsafe {
        let mut o: OPENFILENAMEW = std::mem::zeroed();
        o.lStructSize = std::mem::size_of_val(&o) as u32;
        o.hwndOwner = h;
        o.lpstrFile = name.as_mut_ptr();
        o.nMaxFile = name.len() as u32;
        o.Flags = OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST;
        if GetOpenFileNameW(&mut o) == 0 {
            return None;
        }
    }
    Some(
        String::from_utf16(&name[..name.iter().position(|x| *x == 0)?])
            .ok()?
            .into(),
    )
}
pub fn run(path: String) {
    // Strings passed to creation are copied by Windows. Controls are destroyed
    // before releasing the shared font and class brush.
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = w("MataDesktop");
        let brush = CreateSolidBrush(0xf6f9fa);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: brush,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let h = CreateWindowExW(
            0,
            class.as_ptr(),
            w("Mata").as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1040,
            760,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if h.is_null() {
            alert("Window creation failed");
            return;
        }
        let font = CreateFontW(
            -17,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            w("Segoe UI").as_ptr(),
        );
        let mut c = vec![h];
        let edit = ES_AUTOHSCROLL as u32 | WS_BORDER;
        let multi = (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32 | WS_VSCROLL;
        for (kind, label, style) in [
            ("BUTTON", "Chat", 0),
            ("BUTTON", "Code", 0),
            ("BUTTON", "+   New chat", 0),
            ("EDIT", "", edit),
            (
                "LISTBOX",
                "",
                WS_VSCROLL | LBS_NOTIFY as u32 | LBS_NOINTEGRALHEIGHT as u32,
            ),
            ("EDIT", "", edit),
            ("BUTTON", "Rename", 0),
            ("EDIT", "", edit),
            (
                "COMBOBOX",
                "",
                CBS_DROPDOWN as u32 | CBS_AUTOHSCROLL as u32 | WS_VSCROLL,
            ),
            ("EDIT", "", multi | ES_READONLY as u32),
            ("EDIT", "", multi | WS_BORDER),
            ("BUTTON", "Test", 0),
            ("BUTTON", "Send", 0),
            ("STATIC", "", 0x80),
            ("BUTTON", "+   File", 0),
            ("BUTTON", "Retry", 0),
            ("BUTTON", "Delete", 0),
            ("STATIC", "127.0.0.1  :", 0),
            ("BUTTON", "Propose", 0),
            ("BUTTON", "Undo", 0),
            ("STATIC", "Search history", 0),
            ("STATIC", "Session title", 0),
            ("BUTTON", "Import chats", 0),
            ("BUTTON", "Fresh send", 0),
            ("BUTTON", "To Code", 0),
            ("BUTTON", "Back", 0),
            ("BUTTON", "Dark", 0),
        ] {
            let ctrl = CreateWindowExW(
                0,
                w(kind).as_ptr(),
                w(label).as_ptr(),
                WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | style
                    | if kind == "BUTTON" {
                        BS_OWNERDRAW as u32
                    } else {
                        0
                    },
                0,
                0,
                1,
                1,
                h,
                c.len() as HMENU,
                instance,
                null(),
            );
            SendMessageW(ctrl, WM_SETFONT, font as usize, 1);
            if kind == "EDIT" {
                SendMessageW(ctrl, 0xc5, 2 * 1024 * 1024, 0);
                SendMessageW(ctrl, 0xd3, 3, 0x000a000a);
            }
            c.push(ctrl);
        }
        for (i, s) in [
            (4, "Search messages"),
            (6, "Session title"),
            (11, "Message   ·   Ctrl + Enter to send"),
        ] {
            SendMessageW(c[i], 0x1501, 1, w(s).as_ptr() as isize);
        }
        let (tx, rx) = sync_channel(32);
        let (out, views) = sync_channel(3);
        let worker = std::thread::spawn(move || engine::run(path, rx, out));
        ShowWindow(c[19], SW_HIDE);
        ShowWindow(c[20], SW_HIDE);
        ShowWindow(h, SW_SHOW);
        SetTimer(h, 1, 25, None);
        let mut v = View::default();
        let mut msg = MSG::default();
        let mut size = (0, 0);
        let mut previous = String::new();
        let mut search = String::new();
        let mut scroll = std::collections::BTreeMap::new();
        let mut remembered = [Thread(0); 2];
        #[cfg(test)]
        let mut smoke = checkpoint::Smoke::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            let mut action = None;
            if msg.message == WM_TIMER && msg.hwnd == h {
                let mut r = RECT::default();
                GetClientRect(h, &mut r);
                if size != (r.right, r.bottom) {
                    size = (r.right, r.bottom);
                    layout(&c, r.right, r.bottom);
                    ShowWindow(
                        c[24],
                        if v.mode == 0 && !v.busy && r.right >= 825 {
                            SW_SHOWNA
                        } else {
                            SW_HIDE
                        },
                    );
                }
                while let Ok(result) = views.try_recv() {
                    let next = match result {
                        Ok(n) => n,
                        Err(e) => {
                            alert(&e);
                            PostQuitMessage(0);
                            break;
                        }
                    };
                    if next.accepted.as_ref().is_some_and(|s| *s == get(c[11])) {
                        set(c[11], "");
                        previous.clear();
                    }
                    if next.restore {
                        remembered[next.mode as usize] = next.thread;
                        set(c[11], &next.draft);
                        previous.clone_from(&next.draft);
                        set(c[4], "");
                        search.clear();
                        set(
                            c[3],
                            if next.mode == 0 {
                                "+   New chat"
                            } else {
                                "+   New task"
                            },
                        );
                        set(
                            h,
                            if next.mode == 0 {
                                "Mata   /   Chat"
                            } else {
                                "Mata   /   Code"
                            },
                        );
                        InvalidateRect(c[1], null(), 1);
                        InvalidateRect(c[2], null(), 1);
                        SetFocus(c[11]);
                    }
                    if v.list != next.list || next.restore {
                        SendMessageW(c[5], LB_RESETCONTENT, 0, 0);
                        for (i, (t, title)) in next.list.iter().enumerate() {
                            SendMessageW(
                                c[5],
                                LB_ADDSTRING,
                                0,
                                w(&if title.chars().count() > 17 {
                                    format!("{}…", title.chars().take(16).collect::<String>())
                                } else {
                                    title.clone()
                                })
                                .as_ptr() as isize,
                            );
                            if *t == next.thread {
                                SendMessageW(c[5], LB_SETCURSEL, i, 0);
                                set(c[6], title);
                            }
                        }
                    }
                    if v.port.is_empty() {
                        set(c[8], &next.port)
                    }
                    if next.models != v.models {
                        SendMessageW(c[9], CB_RESETCONTENT, 0, 0);
                        for name in &next.models {
                            SendMessageW(c[9], CB_ADDSTRING, 0, w(name).as_ptr() as isize);
                        }
                        SendMessageW(c[9], CB_SETCURSEL, 0, 0);
                    }
                    if v.text != next.text || next.restore {
                        let mut info = SCROLLINFO {
                            cbSize: std::mem::size_of::<SCROLLINFO>() as u32,
                            fMask: SIF_ALL,
                            ..Default::default()
                        };
                        let reading = GetScrollInfo(c[10], SB_VERT, &mut info) != 0
                            && info.nPos + (info.nPage as i32) < info.nMax;
                        let line = SendMessageW(c[10], 0xce, 0, 0);
                        scroll.insert(v.thread.0, if reading { line } else { 100000 });
                        let target = scroll.get(&next.thread.0).copied().unwrap_or(100000);

                        set(c[10], &next.text);
                        // EM_LINESCROLL counts from the first line after SetWindowText.
                        SendMessageW(c[10], 0xb1, usize::MAX, -1);
                        SendMessageW(c[10], 0xb6, 0, target);
                    }
                    ShowWindow(
                        c[24],
                        if next.mode == 0 && !next.busy && size.0 >= 825 {
                            SW_SHOWNA
                        } else {
                            SW_HIDE
                        },
                    );
                    set(c[25], if next.mode == 0 { "To Code" } else { "To Chat" });
                    ShowWindow(
                        c[26],
                        if next.origin.is_some() {
                            SW_SHOWNA
                        } else {
                            SW_HIDE
                        },
                    );
                    ShowWindow(c[23], if next.mode == 0 { SW_SHOWNA } else { SW_HIDE });
                    if let Some(message) = &next.import_notice {
                        let yes = MessageBoxW(
                            h,
                            w(message).as_ptr(),
                            w("Import preview").as_ptr(),
                            MB_YESNO | MB_DEFBUTTON2,
                        ) == IDYES;
                        if tx.try_send(ConfirmImport(yes)).is_err() {
                            alert("Busy. Try importing again.")
                        }
                    }
                    ShowWindow(c[19], if next.mode == 1 { SW_SHOWNA } else { SW_HIDE });
                    ShowWindow(c[20], if next.undo { SW_SHOWNA } else { SW_HIDE });
                    set(
                        c[19],
                        if next.preview.is_some() {
                            "Review"
                        } else {
                            "Propose"
                        },
                    );
                    set(
                        c[2],
                        if next.mode == 0 && next.status.contains("in Code") {
                            "Code •"
                        } else {
                            "Code"
                        },
                    );
                    set(c[13], if next.busy { "Stop" } else { "Send" });
                    set(c[14], &next.status);
                    v = next;
                }
                #[cfg(test)]
                smoke.step(&c, &v);
                let draft = get(c[11]);
                if draft != previous && tx.try_send(Draft(v.thread, draft.clone())).is_ok() {
                    previous = draft
                }
                let query = get(c[4]);
                if search != query && tx.try_send(Search(query.clone())).is_ok() {
                    search = query
                }
            } else if msg.message == CLICK
                || msg.message == WM_KEYDOWN
                    && GetKeyState(VK_CONTROL as i32) < 0
                    && matches!(msg.wParam, 13 | 9)
            {
                let button = if msg.message == CLICK {
                    msg.wParam
                } else if msg.wParam == 9 {
                    2 - v.mode as usize
                } else {
                    13
                };
                let t = v.thread;
                action = match button {
 1|2=>Some(Open(button as i32-1,remembered[button-1])),
 3=>Some(New(v.mode)),
 5=>v.list.get(SendMessageW(c[5],LB_GETCURSEL,0,0) as usize).map(|r|Open(v.mode,r.0)),
 7=>Some(Rename(t,get(c[6]))),
 23 if MessageBoxW(h,w("Choose the legacy chats.json file to preview it and the adjacent messages.json.").as_ptr(),w("Import chats").as_ptr(),MB_OKCANCEL)==IDOK=>choose(h).map(Import),
 24 if MessageBoxW(h,w("Send only the current draft? Earlier messages stay visible but are excluded from this request and future follow-ups.").as_ptr(),w("Fresh send").as_ptr(),MB_YESNO|MB_DEFBUTTON2)==IDYES=>Some(Fresh(t,get(c[8]),get(c[9]),get(c[11]))),
 25=>{
 let mut start=0u32;let mut end=0u32;
 // EM_GETSEL writes UTF-16 offsets to these two local variables synchronously.
 SendMessageW(c[10],0xb0,(&mut start as *mut u32) as usize,(&mut end as *mut u32) as isize);
 let units=get(c[10]).encode_utf16().skip(start as usize).take(end.saturating_sub(start) as usize).collect::<Vec<_>>();
 let selection=String::from_utf16_lossy(&units);
 if selection.trim().is_empty()||selection.len()>16384{alert("Select up to 16 KiB of transcript text to copy to an unsent draft.");None}
 else if MessageBoxW(h,w("Copy only the selection into a new local draft? Review it there before sending.").as_ptr(),w("Transfer selection").as_ptr(),MB_YESNO|MB_DEFBUTTON2)==IDYES{Some(Handoff(t,selection))}else{None}
 },
 26=>Some(Back),
 27=>{
 let dark=GetWindowLongPtrW(h,GWLP_USERDATA)==0;
 SetWindowLongPtrW(h,GWLP_USERDATA,isize::from(dark));
 set(c[27],if dark{"Light"}else{"Dark"});
 RedrawWindow(h,null(),null_mut(),RDW_INVALIDATE|RDW_ALLCHILDREN|RDW_ERASE);
 None},
 12=>Some(Test(get(c[8]))),
 13 if v.busy=>Some(Stop),
 13=>Some(Send(t,get(c[8]),get(c[9]),get(c[11]))),
 15=>{if let Some(path)=choose(h){
 match crate::source::read(&path){
 Ok(text)=>set(c[11],&format!("{}\r\n\r\n--- {} ---\r\n{}",get(c[11]),path.file_name().unwrap_or_default().to_string_lossy(),text.replace("\r\n","\n").replace('\n',"\r\n"))),
 Err(e)=>alert(&e)
 }
 }None},
 19 if v.preview.is_some()=>v.preview.as_ref().map(|diff|Decide(t,MessageBoxW(h,w(diff).as_ptr(),w("Review one edit").as_ptr(),MB_YESNO|MB_DEFBUTTON2)==IDYES)),
 19 if !v.busy=>choose(h).and_then(|path|{
 let notice=format!("Send the full text of {} with this task and completed session history to {} on 127.0.0.1:{}? The proposal will require review.",path.display(),get(c[9]),get(c[8]));
 (MessageBoxW(h,w(&notice).as_ptr(),w("Propose one edit").as_ptr(),MB_YESNO|MB_DEFBUTTON2)==IDYES).then(||Propose(t,get(c[8]),get(c[9]),get(c[11]),path))
 }),
 20 if MessageBoxW(h,w("Undo the last applied change if the file still matches?").as_ptr(),w("Undo").as_ptr(),MB_YESNO|MB_DEFBUTTON2)==IDYES=>Some(Undo(t)),
 16=>Some(Retry(t,get(c[8]),get(c[9]))),
 17 if MessageBoxW(h,w("Delete this session and all its messages?").as_ptr(),w("Mata").as_ptr(),MB_YESNO|MB_DEFBUTTON2)==IDYES=>Some(Delete(t)),
 _=>None
 };
            } else if IsDialogMessageW(h, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if let Some(a) = action {
                let s = get(c[11]);
                if s != previous {
                    let _ = tx.try_send(Draft(v.thread, s.clone()));
                    previous = s;
                }
                if tx.try_send(a).is_err() {
                    alert("Busy. Try again.")
                }
            }
        }
        let _ = tx.try_send(Draft(v.thread, get(c[11])));
        let _ = tx.try_send(Quit);
        drop(tx);
        while views.recv().is_ok() {}
        let _ = worker.join();
        DestroyWindow(h);
        DeleteObject(font);
        UnregisterClassW(class.as_ptr(), instance);
        DeleteObject(brush);
    }
}

#[cfg(test)]
#[path = "checkpoint.rs"]
mod checkpoint;
