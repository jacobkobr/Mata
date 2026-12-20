//! Win32 boundary. All HWNDs belong to this thread. Control messages with
//! borrowed buffers are synchronous and never retain pointers across calls.
use windows_sys::Win32::{Foundation::*,Graphics::Gdi::*,System::LibraryLoader::GetModuleHandleW,UI::{WindowsAndMessaging::*,Input::KeyboardAndMouse::*,Controls::Dialogs::*}};
use crate::engine::{self,Action::*,Thread,View};
use std::{ptr::{null,null_mut},sync::mpsc::sync_channel};
fn w(s:&str)->Vec<u16>{s.encode_utf16().chain([0]).collect()}
pub fn alert(s:&str){unsafe{MessageBoxW(null_mut(),w(s).as_ptr(),w("Mata").as_ptr(),MB_ICONWARNING);}}
fn get(h:HWND)->String{unsafe{
 let mut s=vec![0;GetWindowTextLengthW(h) as usize+1];
 let n=GetWindowTextW(h,s.as_mut_ptr(),s.len() as i32);
 String::from_utf16_lossy(&s[..n as usize])
}}
fn set(h:HWND,s:&str){unsafe{SetWindowTextW(h,w(s).as_ptr());}}
const CLICK:u32=WM_APP+1;
unsafe extern "system" fn proc(h:HWND,msg:u32,a:usize,b:isize)->isize{
 // Only Windows invokes this callback with the registered class's parameters.
 unsafe{
 match msg{
 WM_COMMAND=>{if a>>16==0||a>>16==1{PostMessageW(h,CLICK,a&65535,0);}0},
 WM_CLOSE=>{PostQuitMessage(0);0},
 WM_GETMINMAXINFO=>{(*(b as *mut MINMAXINFO)).ptMinTrackSize=POINT{x:760,y:550};0},
 WM_CTLCOLORSTATIC|WM_CTLCOLOREDIT|WM_CTLCOLORLISTBOX=>{
 let dc=a as HDC;
 let bg=if matches!(GetDlgCtrlID(b as HWND),8|9|10|11|15|16){0xffffff}else{0xf6f9fa};
 SetTextColor(dc,if GetDlgCtrlID(b as HWND)==14{0x526332}else{0x302b26});
 SetBkColor(dc,bg);SetDCBrushColor(dc,bg);GetStockObject(DC_BRUSH) as isize
 },
 _=>DefWindowProcW(h,msg,a,b)
 }
 }}
fn layout(c:&[HWND],x:i32,y:i32){
 let left=218+(x-1020).max(0)/2;
 let width=(x-246).min(774);
 let place=|n:usize,a,b,d,e|unsafe{MoveWindow(c[n],a,b,d,e,1);};
 place(1,16,16,86,34);place(2,104,16,86,34);
 place(3,16,64,174,34);place(4,16,110,174,30);place(5,16,150,174,y-260);
 place(6,16,y-92,174,30);place(7,16,y-54,86,32);place(17,104,y-54,86,32);
 place(18,left,24,118,28);place(8,left+118,20,66,30);place(12,left+192,18,70,32);
 place(9,left+274,20,width-274,320);
 place(10,left,79,width,y-295);
 place(14,left,y-206,width,42);
 place(11,left,y-158,width,90);
 place(13,left+width-110,y-56,110,36);place(15,left,y-56,104,36);place(16,left+112,y-56,90,36);
}
fn choose(h:HWND)->Option<std::path::PathBuf>{
 let mut name=[0u16;4096];
 unsafe{
 let mut o:OPENFILENAMEW=std::mem::zeroed();
 o.lStructSize=std::mem::size_of_val(&o) as u32;o.hwndOwner=h;o.lpstrFile=name.as_mut_ptr();o.nMaxFile=name.len() as u32;
 o.Flags=OFN_FILEMUSTEXIST|OFN_NOCHANGEDIR|OFN_PATHMUSTEXIST;
 if GetOpenFileNameW(&mut o)==0{return None}
 }
 Some(String::from_utf16(&name[..name.iter().position(|x|*x==0)?]).ok()?.into())
}
pub fn run(path:String){
 // Strings passed to creation are copied by Windows. Controls are destroyed
 // before releasing the shared font and class brush.
 unsafe{
 let instance=GetModuleHandleW(null());
 let class=w("MataDesktop");
 let brush=CreateSolidBrush(0xf6f9fa);
 let wc=WNDCLASSW{lpfnWndProc:Some(proc),hInstance:instance,lpszClassName:class.as_ptr(),hCursor:LoadCursorW(null_mut(),IDC_ARROW),hbrBackground:brush,..Default::default()};
 RegisterClassW(&wc);
 let h=CreateWindowExW(0,class.as_ptr(),w("Mata").as_ptr(),WS_OVERLAPPEDWINDOW|WS_CLIPCHILDREN,CW_USEDEFAULT,CW_USEDEFAULT,1040,760,null_mut(),null_mut(),instance,null());
 if h.is_null(){alert("Window creation failed");return}
 let font=CreateFontW(-17,0,0,0,400,0,0,0,1,0,0,5,0,w("Segoe UI").as_ptr());
 let mut c=vec![h];
 let edit=ES_AUTOHSCROLL as u32|WS_BORDER;
 let multi=(ES_MULTILINE|ES_AUTOVSCROLL|ES_WANTRETURN) as u32|WS_VSCROLL;
 for (kind,label,style) in [
 ("BUTTON","Chat",0),("BUTTON","Code",0),("BUTTON","+   New chat",0),("EDIT","",edit),
 ("LISTBOX","",WS_VSCROLL|LBS_NOTIFY as u32|LBS_NOINTEGRALHEIGHT as u32),
 ("EDIT","",edit),("BUTTON","Rename",0),("EDIT","",edit),("COMBOBOX","",CBS_DROPDOWN as u32|CBS_AUTOHSCROLL as u32|WS_VSCROLL),
 ("EDIT","",multi|ES_READONLY as u32),("EDIT","",multi|WS_BORDER),("BUTTON","Test",0),("BUTTON","Send",0),("STATIC","",0x80),
 ("BUTTON","+   File",0),("BUTTON","Retry",0),("BUTTON","Delete",0),("STATIC","127.0.0.1  :",0)]{
 let ctrl=CreateWindowExW(0,w(kind).as_ptr(),w(label).as_ptr(),WS_CHILD|WS_VISIBLE|WS_TABSTOP|style,0,0,1,1,h,c.len() as HMENU,instance,null());
 SendMessageW(ctrl,WM_SETFONT,font as usize,1);
 if kind=="EDIT"{SendMessageW(ctrl,0xc5,2*1024*1024,0);SendMessageW(ctrl,0xd3,3,0x000a000a);}
 c.push(ctrl);
 }
 for (i,s) in [(4,"Search messages"),(6,"Session title"),(11,"Message   ·   Ctrl + Enter to send")]{SendMessageW(c[i],0x1501,1,w(s).as_ptr() as isize);}
 let (tx,rx)=sync_channel(32);let (out,views)=sync_channel(3);
 let worker=std::thread::spawn(move||engine::run(path,rx,out));
 ShowWindow(h,SW_SHOW);SetTimer(h,1,25,None);
 let mut v=View::default();let mut msg=MSG::default();
 let mut size=(0,0);let mut previous=String::new();let mut search=String::new();
 let mut remembered=[Thread(0);2];
 #[cfg(test)] let mut smoke=checkpoint::Smoke::default();while GetMessageW(&mut msg,null_mut(),0,0)>0{
 let mut action=None;
 if msg.message==WM_TIMER&&msg.hwnd==h{
 let mut r=RECT::default();GetClientRect(h,&mut r);
 if size!=(r.right,r.bottom){size=(r.right,r.bottom);layout(&c,r.right,r.bottom)}
 while let Ok(result)=views.try_recv(){
 let next=match result{Ok(n)=>n,Err(e)=>{alert(&e);PostQuitMessage(0);break}};
 if next.accepted.as_ref().is_some_and(|s|*s==get(c[11])){set(c[11],"");previous.clear();}
 if next.restore{
 remembered[next.mode as usize]=next.thread;
 set(c[11],&next.draft);previous.clone_from(&next.draft);
 set(c[4],"");search.clear();
 set(c[3],if next.mode==0{"+   New chat"}else{"+   New task"});
 set(h,if next.mode==0{"Mata   /   Chat"}else{"Mata   /   Code"});
 SetFocus(c[11]);
 }
 if v.list!=next.list||next.restore{
 SendMessageW(c[5],LB_RESETCONTENT,0,0);
 for (i,(t,title)) in next.list.iter().enumerate(){
 SendMessageW(c[5],LB_ADDSTRING,0,w(&if title.chars().count()>17{format!("{}…",title.chars().take(16).collect::<String>())}else{title.clone()}).as_ptr() as isize);
 if *t==next.thread{SendMessageW(c[5],LB_SETCURSEL,i,0);set(c[6],title);}
 }}
 if v.port.is_empty(){set(c[8],&next.port)}
 if next.models!=v.models{
 SendMessageW(c[9],CB_RESETCONTENT,0,0);
 for name in &next.models{SendMessageW(c[9],CB_ADDSTRING,0,w(name).as_ptr() as isize);}
 SendMessageW(c[9],CB_SETCURSEL,0,0);
 }
 if v.text!=next.text{
 set(c[10],&next.text);SendMessageW(c[10],0xb1,usize::MAX,-1);SendMessageW(c[10],0xb6,0,100000);
 }
 set(c[13],if next.busy{"Stop"}else{"Send"});
 set(c[14],&next.status);
 v=next;
 }
 #[cfg(test)] smoke.step(&c,&v);let draft=get(c[11]);
 if draft!=previous&&tx.try_send(Draft(v.thread,draft.clone())).is_ok(){previous=draft}
 let query=get(c[4]);
 if search!=query&&tx.try_send(Search(query.clone())).is_ok(){search=query}
 }else if msg.message==CLICK||msg.message==WM_KEYDOWN&&GetKeyState(VK_CONTROL as i32)<0&&matches!(msg.wParam,13|9){
 let button=if msg.message==CLICK{msg.wParam}else if msg.wParam==9{2-v.mode as usize}else{13};
 let t=v.thread;
 action=match button{
 1|2=>Some(Open(button as i32-1,remembered[button-1])),
 3=>Some(New(v.mode)),
 5=>v.list.get(SendMessageW(c[5],LB_GETCURSEL,0,0) as usize).map(|r|Open(v.mode,r.0)),
 7=>Some(Rename(t,get(c[6]))),
 12=>Some(Test(get(c[8]))),
 13 if v.busy=>Some(Stop),
 13=>Some(Send(t,get(c[8]),get(c[9]),get(c[11]))),
 15=>{if let Some(path)=choose(h){
 match crate::source::read(&path){
 Ok(text)=>set(c[11],&format!("{}\r\n\r\n--- {} ---\r\n{}",get(c[11]),path.file_name().unwrap_or_default().to_string_lossy(),text.replace("\r\n","\n").replace('\n',"\r\n"))),
 Err(e)=>alert(&e)
 }
 }None},
 16=>Some(Retry(t,get(c[8]),get(c[9]))),
 17 if MessageBoxW(h,w("Delete this session and all its messages?").as_ptr(),w("Mata").as_ptr(),MB_YESNO|MB_DEFBUTTON2)==IDYES=>Some(Delete(t)),
 _=>None
 };
 }else if IsDialogMessageW(h,&msg)==0{TranslateMessage(&msg);DispatchMessageW(&msg);}
 if let Some(a)=action{
 let s=get(c[11]);
 if s!=previous{let _=tx.try_send(Draft(v.thread,s.clone()));previous=s;}
 if tx.try_send(a).is_err(){alert("Busy. Try again.")}
 }
 }
 let _=tx.try_send(Draft(v.thread,get(c[11])));let _=tx.try_send(Quit);drop(tx);while views.recv().is_ok(){} let _=worker.join();
 DestroyWindow(h);DeleteObject(font);UnregisterClassW(class.as_ptr(),instance);DeleteObject(brush);
 }}


#[cfg(test)] #[path="checkpoint.rs"] mod checkpoint;
