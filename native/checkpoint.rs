use super::*;
use std::{
    io::{Read, Write},
    sync::atomic::{AtomicU16, Ordering},
    time::{Duration, Instant},
};
static PORT: AtomicU16 = AtomicU16::new(0);
#[derive(Default)]
pub struct Smoke(usize, Option<Instant>);
impl Smoke {
    pub fn step(&mut self, c: &[HWND], v: &View) {
        assert!(
            self.1.get_or_insert_with(Instant::now).elapsed() < Duration::from_secs(9),
            "stage {} {} {}",
            self.0,
            v.status,
            v.text
        );
        let click = |id| unsafe {
            PostMessageW(c[0], CLICK, id, 0);
        };
        match self.0 {
            0 if v.text.contains("Stopped") => {
                set(c[4], "cobalt");
                self.0 = 9;
                return;
            }
            0 if v.thread.0 != 0 => {
                capture(c[0], "launch");
                set(c[8], &PORT.load(Ordering::Relaxed).to_string());
                click(12)
            }
            1 if v.status.starts_with("Connected") => {
                set(c[11], "What color is this pigment?");
                click(13)
            }
            2 if v.text.contains("Cobalt") && v.busy => {
                capture(c[0], "stream");
                click(13)
            }
            3 if v.text.contains("Stopped") && !v.busy => click(16),
            4 if v.text.contains("blue") && !v.busy => unsafe { PostQuitMessage(0) },
            9 if v.list.len() == 1 && get(c[4]) == "cobalt" => {
                assert_eq!(v.text.matches("Complete").count(), 1);
                capture(c[0], "restart");
                click(2)
            }
            10 if v.mode == 1 => {
                capture(c[0], "code");
                click(27);
                unsafe {
                    SetWindowPos(c[0], null_mut(), 0, 0, 780, 570, SWP_NOMOVE | SWP_NOZORDER);
                }
            }
            11 if get(c[27]) == "Light" => {
                capture(c[0], "narrow");
                set(c[8], "0");
                click(12);
            }
            12 if v.status.contains("65535") => {
                capture(c[0], "invalid");
                unsafe { PostQuitMessage(0) }
            }
            _ => return,
        }
        self.0 += 1;
    }
}
fn capture(h: HWND, name: &str) {
    // Top-down 32bpp DIB, exactly width * height * 4 bytes. Restore
    // the previous bitmap before freeing the allocation and its memory DC.
    unsafe {
        let mut r = RECT::default();
        GetWindowRect(h, &mut r);
        r.right -= r.left;
        r.bottom -= r.top;
        let dc = CreateCompatibleDC(null_mut());
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = 40;
        info.bmiHeader.biWidth = r.right;
        info.bmiHeader.biHeight = -r.bottom;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        assert!(!bits.is_null());
        let old = SelectObject(dc, bitmap);
        SendMessageW(h, WM_PRINT, dc as usize, 0x1e);
        GdiFlush();
        let n = (r.right * r.bottom * 4) as usize;
        let mut data = Vec::from(*b"BM");
        data.extend(((54 + n) as u32).to_le_bytes());
        data.extend([0; 4]);
        data.extend(54u32.to_le_bytes());
        data.extend(std::slice::from_raw_parts(
            (&info.bmiHeader as *const BITMAPINFOHEADER).cast::<u8>(),
            40,
        ));
        data.extend(std::slice::from_raw_parts(bits.cast::<u8>(), n));
        std::fs::write(format!("target/{name}.bmp"), data).unwrap();
        SelectObject(dc, old);
        DeleteObject(bitmap);
        DeleteDC(dc);
    }
}
#[test]
fn desktop() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    PORT.store(port, Ordering::Relaxed);
    let server = std::thread::spawn(move || {
        for i in 0..3 {
            let (mut socket, _) = listener.accept().unwrap();
            let mut data = [0; 4096];
            assert!(socket.read(&mut data).unwrap() > 0);
            socket
                .write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n")
                .unwrap();
            if i == 0 {
                socket.write_all(br#"{"data":[{"id":"fixture"}]}"#).unwrap();
                continue;
            }
            socket
                .write_all(b"data: {\"choices\":[{\"delta\":{\"content\":\"Cobalt\"}}]}\n\n")
                .unwrap();
            if i == 1 {
                std::thread::sleep(Duration::from_millis(900));
                continue;
            }
            socket.write_all(b"data: {\"choices\":[{\"delta\":{\"content\":\" blue\"}}]}\n\ndata: [DONE]\n\n").unwrap();
        }
    });
    let path = format!("target/check-{port}-{}.sqlite", std::process::id());
    run(path.clone());
    run(path.clone());
    server.join().unwrap();
    let db = crate::db::Db::open(&path).unwrap();
    assert_eq!(db.history(0, "cobalt").unwrap().len(), 1);
    assert_eq!(
        db.sql("SELECT state FROM turns ORDER BY id").unwrap(),
        [["Stopped"], ["Complete"]]
    );
    drop(db);
    std::fs::remove_file(path).unwrap();
}
