//! Điều khiển trình duyệt Edge (hoặc Chrome) bằng CDP qua WebSocket tự viết. Dùng hồ sơ riêng, không đụng trình duyệt của người dùng.
use crate::{json::{parse, V}, os, store::*, util::*, vault};
use std::{fs, io::{Read, Write}, net::TcpStream, path::PathBuf, process::Child, sync::Mutex, time::{Duration, Instant}};

struct Tab { s: TcpStream, n: i64, own: Option<Child>, /** Cách trả lời hộp thoại kế tiếp và những gì nó đã nói. */ yes: Option<String>, said: Vec<String>, /** Mật khẩu đã gõ vào trang, để che khỏi mọi kết quả. */ hide: Vec<String>, /** Model đã chạy mã riêng trong trang này. */ own_code: bool }
static TAB: Mutex<Option<Tab>> = Mutex::new(None);
fn exe() -> Option<PathBuf> { os::browsers().into_iter().find(|p| p.is_file()) }
fn port() -> Option<u16> { read(home().join("browser").join("DevToolsActivePort")).lines().next()?.parse().ok() }
fn join(p: u16) -> Option<TcpStream> { let s = TcpStream::connect_timeout(&([127, 0, 0, 1], p).into(), Duration::from_millis(500)).ok()?; s.set_read_timeout(Some(Duration::from_secs(30))).ok()?; Some(s) }
fn page(p: u16) -> Option<String> {
    let mut s = join(p)?;
    write!(s, "GET /json/list HTTP/1.1\r\nHost: 127.0.0.1:{p}\r\nConnection: close\r\n\r\n").ok()?;
    let (mut b, mut c) = (vec![], [0u8; 4096]);
    loop {
        let n = s.read(&mut c).unwrap_or(0);
        b.extend_from_slice(&c[..n]);
        let t = String::from_utf8_lossy(&b).into_owned();
        if let Some((_, j)) = t.split_once("\r\n\r\n") { if let Some(v) = parse(j.trim()) { return v.list().iter().find(|x| x.s("type") == "page").map(|x| x.s("webSocketDebuggerUrl").split_once("/devtools").map_or(String::new(), |u| format!("/devtools{}", u.1))) } }
        if n == 0 { return None }
    }
}
impl Tab {
    fn open() -> Result<Tab, String> {
        let mut own = None;
        if port().and_then(page).is_none() {
            let d = home().join("browser");
            let _ = fs::create_dir_all(&d);
            let _ = fs::remove_file(d.join("DevToolsActivePort"));
            let mut c = std::process::Command::new(exe().ok_or("Edge or Chrome is not installed")?);
            c.args(["--remote-debugging-port=0", "--no-first-run", "--no-default-browser-check", "--disable-sync"]).arg(format!("--user-data-dir={}", d.display()));
            if config().b("browser_hidden") || std::env::var_os("HERMES_DEPTH").is_some_and(|d| d != "0") { c.arg("--headless=new"); }
            own = Some(c.arg("about:blank").spawn().map_err(|e| e.to_string())?);
        }
        let end = Instant::now() + Duration::from_secs(20);
        let (p, path) = loop { if let Some(x) = port().and_then(|p| Some((p, page(p)?))) { break x } if Instant::now() > end { return Err("The browser did not start".into()) } std::thread::sleep(Duration::from_millis(150)) };
        let mut s = join(p).ok_or("The browser is not answering")?;
        write!(s, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{p}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {}\r\nSec-WebSocket-Version: 13\r\n\r\n", b64(&random::<16>())).map_err(|e| e.to_string())?;
        let (mut h, mut c) = (vec![], [0u8]);
        while !h.ends_with(b"\r\n\r\n") { s.read_exact(&mut c).map_err(|e| e.to_string())?; h.push(c[0]); if h.len() > 8192 { return Err("Bad handshake".into()) } }
        if !h.starts_with(b"HTTP/1.1 101") { return Err("The browser refused the connection".into()) }
        let mut t = Tab { s, n: 0, own, yes: None, said: vec![], hide: vec![], own_code: false };
        t.call("Page.enable", obj! {})?;
        Ok(t)
    }
    fn frame(&mut self, op: u8, d: &[u8]) -> std::io::Result<()> {
        let mut o = vec![0x80 | op];
        match d.len() { n if n < 126 => o.push(0x80 | n as u8), n if n < 65536 => { o.push(0x80 | 126); o.extend((n as u16).to_be_bytes()) } n => { o.push(0x80 | 127); o.extend((n as u64).to_be_bytes()) } }
        let k = random::<4>();
        o.extend(k);
        o.extend(d.iter().enumerate().map(|(i, b)| b ^ k[i & 3]));
        self.s.write_all(&o)
    }
    fn message(&mut self) -> std::io::Result<Vec<u8>> {
        let mut out = vec![];
        loop {
            let mut h = [0u8; 2];
            self.s.read_exact(&mut h)?;
            let mut n = (h[1] & 127) as u64;
            if n == 126 { let mut b = [0; 2]; self.s.read_exact(&mut b)?; n = u16::from_be_bytes(b) as u64 } else if n == 127 { let mut b = [0; 8]; self.s.read_exact(&mut b)?; n = u64::from_be_bytes(b) }
            if n > 64 << 20 { return Err(std::io::ErrorKind::InvalidData.into()) }
            let mut d = vec![0; n as usize];
            self.s.read_exact(&mut d)?;
            match h[0] & 15 { 8 => return Err(std::io::ErrorKind::ConnectionAborted.into()), 9 => self.frame(10, &d)?, 10 => {} _ => { out.extend(d); if h[0] & 0x80 != 0 { return Ok(out) } } }
        }
    }
    fn call(&mut self, m: &str, p: V) -> Result<V, String> {
        self.n += 1;
        let id = self.n;
        self.frame(1, obj! { "id" => id, "method" => m, "params" => p }.dump().as_bytes()).map_err(|_| "GONE")?;
        let end = Instant::now() + Duration::from_secs(40);
        while Instant::now() < end {
            let b = self.message().map_err(|_| "GONE")?;
            let Some(v) = parse(&String::from_utf8_lossy(&b)) else { continue };
            // Hộp thoại của trang làm treo mọi lệnh sau, nên đóng ngay.
            if v.s("method") == "Page.javascriptDialogOpening" {
                let y = self.yes.take();
                self.said.push(format!("Dialog ({}, {}): {}", v.at("params.type").str(), if y.is_some() { "accepted" } else { "dismissed" }, clip(v.at("params.message").str(), 500)));
                let _ = self.frame(1, obj! { "id" => 0, "method" => "Page.handleJavaScriptDialog", "params" => obj! { "accept" => y.is_some(), "promptText" => y.unwrap_or_default() } }.dump().as_bytes());
            }
            if v.i("id") == id { return if v.has("error") { Err(v.at("error.message").str().into()) } else { Ok(v.get("result").clone()) } }
        }
        Err("The browser took too long".into())
    }
    fn js(&mut self, code: &str) -> Result<String, String> {
        let r = self.call("Runtime.evaluate", obj! { "expression" => code, "returnByValue" => true, "awaitPromise" => true, "userGesture" => true })?;
        if r.has("exceptionDetails") { return Err(clip(r.at("exceptionDetails.exception.description").str(), 500)) }
        let v = r.at("result.value");
        Ok(if v.is_null() { r.at("result.description").str().into() } else if v.str().is_empty() { v.dump() } else { v.str().into() })
    }
    fn settle(&mut self) { let end = Instant::now() + Duration::from_secs(12); std::thread::sleep(Duration::from_millis(350)); while Instant::now() < end && self.js("document.readyState").is_ok_and(|s| s != "complete") { std::thread::sleep(Duration::from_millis(200)) } }
    fn host(&mut self) -> Result<String, String> { let r = self.call("Page.getFrameTree", obj! {})?; vault::host(r.at("frameTree.frame.url").str()) }
    fn filled(&mut self, shown: bool) -> bool { !self.hide.is_empty() && self.js(if shown { "[...document.querySelectorAll('[data-hm-p]')].some(e=>e.type!='password'&&e.value)" } else { "[...document.querySelectorAll('input')].some(e=>(e.type=='password'||e.hasAttribute('data-hm-p'))&&e.value)" }).is_ok_and(|s| s == "true") }
    /// Gõ tài khoản đã cất vào trang. Người dùng đã đồng ý trước khi tới đây.
    fn login(&mut self, a: &V) -> Result<String, String> {
        let v = vault::find(a.s("text")).ok_or("No saved account with that id; use logins")?;
        let same = |t: &mut Tab| { let h = t.host()?; if vault::fits(&v, &h) { Ok(()) } else { Err(format!("That account belongs to {}, but this page is {h}", v.s("host"))) } };
        same(self)?;
        if self.own_code { return Err("You ran your own code in this page. Navigate to the sign-in page again, then use login.".into()) }
        let f = self.js(FORM)?;
        if f == "many" { return Err("This looks like a sign-up or change-password form; the person must do that".into()) }
        if f.is_empty() { return Err("No sign-in fields are visible here. Open the sign-in form first.".into()) }
        let pick = |k: &str| format!("(()=>{{const e=document.querySelector('[data-hm-{k}]');e.focus();e.select();return document.activeElement===e}})()");
        if f.contains('u') { if self.js(&pick("u"))? != "true" { return Err("Could not reach the user name field".into()) } self.call("Input.insertText", obj! { "text" => v.s("user") })?; }
        if f.contains('p') {
            let p = vault::secret(&v).ok_or("The saved password cannot be opened on this account")?;
            if self.js(&pick("p"))? != "true" { return Err("Could not reach the password field".into()) }
            same(self)?;
            if !self.hide.contains(&p) { self.hide.push(p.clone()) }
            self.call("Input.insertText", obj! { "text" => p })?;
        }
        if a.b("submit") { key(self, "Enter")? }
        Ok(match (&*f, a.b("submit")) { ("u", _) => "Filled the user name only; go to the password step, then use login again.", (_, true) => "Filled and submitted.", _ => "Filled. Submit the form when ready." }.into())
    }
    fn look(&mut self) -> Result<String, String> { self.js(LOOK) }
}
/// Chữ trên trang cùng danh sách chỗ bấm được, mỗi chỗ một số.
const LOOK: &str = r#"(()=>{let n=0,o=[];document.querySelectorAll('[data-hm]').forEach(e=>e.removeAttribute('data-hm'));
for(const e of document.querySelectorAll('a[href],button,input,textarea,select,[role=button],[role=link],[role=checkbox],[role=tab],[role=menuitem],[contenteditable=true],[onclick]')){const r=e.getBoundingClientRect();if(!r.width||!r.height||getComputedStyle(e).visibility=='hidden'||e.type=='hidden')continue;if(++n>150)break;e.setAttribute('data-hm',n);
const t=(e.getAttribute('aria-label')||e.innerText||e.placeholder||e.name||e.title||'').trim().replace(/\s+/g,' ').slice(0,80);o.push(`[${n}] ${e.tagName.toLowerCase()}${e.type?':'+e.type:''} ${t}${e.type!='password'&&e.value&&e.tagName!='BUTTON'?' = '+String(e.value).slice(0,60):''}`)}
return `${document.title}\n${location.href}\n\nText:\n${(document.body?.innerText||'').replace(/\n\s*\n+/g,'\n').slice(0,9000)}\n\nElements:\n${o.join('\n')}`})()"#;

/// Tìm ô tên và ô mật khẩu đang hiện; trả về "u", "p", "up", "many" hoặc trống.
const FORM: &str = r#"(()=>{document.querySelectorAll('[data-hm-u],[data-hm-p]').forEach(e=>{e.removeAttribute('data-hm-u');e.removeAttribute('data-hm-p')});
const see=e=>{const r=e.getBoundingClientRect();return r.width>0&&r.height>0&&getComputedStyle(e).visibility!='hidden'&&!e.disabled&&!e.readOnly};
const p=[...document.querySelectorAll('input[type=password]')].filter(see);if(p.length>1)return'many';
const w=e=>/user|mail|login|account|phone|ident/i.test([e.type,e.name,e.id,e.autocomplete].join(' '));
let u=[...((p[0]&&p[0].form)||document).querySelectorAll('input')].filter(e=>see(e)&&/^(text|email|tel)$/.test(e.type));
if(p[0]){u=u.filter(e=>e.compareDocumentPosition(p[0])&4);u=u.filter(w).pop()||u.pop();p[0].setAttribute('data-hm-p','')}else u=u.find(w);
if(u)u.setAttribute('data-hm-u','');return(u?'u':'')+(p[0]?'p':'')})()"#;

pub enum Seen { Text(String), Shot(String) }
pub fn tool(a: &V) -> Result<Seen, String> {
    let mut g = TAB.lock().unwrap_or_else(|e| e.into_inner());
    if a.s("action") == "close" { close(&mut g); return Ok(Seen::Text("Closed".into())) }
    for again in [true, false] {
        if g.is_none() { *g = Some(Tab::open()?) }
        match act(g.as_mut().unwrap(), a) { Err(e) if e == "GONE" => { *g = None; if !again { return Err("The browser was closed".into()) } } r => { let h = g.as_ref().map(|t| t.hide.clone()).unwrap_or_default(); let mask = |s: String| h.iter().fold(s, |s, p| s.replace(p.as_str(), "•••")); return match r { Ok(Seen::Text(s)) => Ok(Seen::Text(mask(s))), Err(e) => Err(mask(e)), r => r } } }
    }
    unreachable!()
}
fn close(g: &mut Option<Tab>) { if let Some(mut t) = g.take() { if let Some(mut c) = t.own.take() { let _ = t.call("Browser.close", obj! {}); for _ in 0..20 { if !matches!(c.try_wait(), Ok(None)) { return } std::thread::sleep(Duration::from_millis(100)) } let _ = c.kill(); } } }
pub fn quit() { if let Ok(mut g) = TAB.lock() { close(&mut g) } }
fn act(t: &mut Tab, a: &V) -> Result<Seen, String> {
    let at = |s: &str| format!("(()=>{{const e=document.querySelector('[data-hm=\"{}\"]');if(!e)throw new Error('No element with that ref; take a snapshot again');e.scrollIntoView({{block:'center'}});{s}}})()", a.i("ref"));
    match a.s("action") {
        "navigate" => {
            let u = a.s("url");
            let u = if u.contains("://") { u.to_string() } else { format!("https://{u}") };
            if !u.starts_with("http://") && !u.starts_with("https://") { return Err("Only http(s) addresses".into()) }
            let r = t.call("Page.navigate", obj! { "url" => u })?;
            if r.has("errorText") { return Err(r.s("errorText").into()) }
            if r.has("loaderId") { t.own_code = false }
            t.settle();
        }
        "snapshot" | "" => {}
        "dialog" => { t.yes = Some(a.s("text").into()); return Ok(Seen::Text("The next dialog will be accepted. Now do the step that opens it.".into())) }
        "logins" => { let h = t.host()?; let l: Vec<String> = vault::all().iter().filter(|v| vault::fits(v, &h)).map(|v| format!("{} {}", v.s("id"), v.s("user"))).collect(); return Ok(Seen::Text(if l.is_empty() { format!("No saved account for {h}. The person can add one in a terminal: hermes vault add {h}") } else { format!("Saved for {h}:\n{}\nUse action login with text = the acc_ id.", l.join("\n")) })) }
        "login" => { let s = t.login(a)?; t.settle(); return Ok(Seen::Text(format!("{s}\n\n{}", t.look()?))) }
        // Còn mật khẩu trong ô thì không cho đọc trang bằng mã.
        "cdp" | "eval" if t.filled(false) => return Err("A saved password is in this page. Submit the form or navigate away first.".into()),
        "screenshot" if t.filled(true) => return Err("The page shows a saved password as plain text. Hide it first.".into()),
        "cdp" => { t.own_code = true; let p = parse(a.s("params")).unwrap_or_else(|| obj! {}); return t.call(a.s("text"), p).map(|v| Seen::Text(cut(&v.dump(), 30_000).into())) }
        "click" => { t.js(&at("e.click();return 1"))?; t.settle() }
        "type" => {
            t.js(&at("e.focus();if('value' in e)e.select&&e.select();else getSelection().selectAllChildren(e);return 1"))?;
            t.call("Input.insertText", obj! { "text" => a.s("text") })?;
            if a.b("submit") { key(t, "Enter")? }
            t.settle();
        }
        "press" => { key(t, a.s("text"))?; t.settle() }
        "scroll" => { t.js(&format!("scrollBy(0,innerHeight*{})", if a.s("text") == "up" { "-0.8" } else { "0.8" }))?; }
        "back" => { t.js("history.back()")?; t.settle() }
        "eval" => { t.own_code = true; return t.js(a.s("text")).map(|s| Seen::Text(cut(&s, 30_000).into())) }
        "screenshot" => return Ok(Seen::Shot(t.call("Page.captureScreenshot", obj! { "format" => "jpeg", "quality" => 70 })?.s("data").into())),
        x => return Err(format!("Unknown action '{x}'")),
    }
    let l = t.look()?;
    let d = std::mem::take(&mut t.said).join("\n");
    Ok(Seen::Text(if d.is_empty() { l } else { format!("{d}\n\n{l}") }))
}
fn key(t: &mut Tab, k: &str) -> Result<(), String> {
    let (vk, text) = match k { "Enter" => (13, "\r"), "Tab" => (9, ""), "Escape" => (27, ""), "Backspace" => (8, ""), "ArrowDown" => (40, ""), "ArrowUp" => (38, ""), "ArrowLeft" => (37, ""), "ArrowRight" => (39, ""), "PageDown" => (34, ""), "PageUp" => (33, ""), _ => return Err("Keys: Enter Tab Escape Backspace ArrowUp ArrowDown ArrowLeft ArrowRight PageUp PageDown".into()) };
    for ty in ["keyDown", "keyUp"] { let mut p = obj! { "type" => ty, "key" => k, "code" => k, "windowsVirtualKeyCode" => vk }; if !text.is_empty() && ty == "keyDown" { p.set("text", text); } t.call("Input.dispatchKeyEvent", p)?; }
    Ok(())
}

// ---- Màn hình máy tính ----
static SIZE: Mutex<(f64, f64)> = Mutex::new((0.0, 0.0));
/// Thu nhỏ một ảnh, hoặc chụp màn hình khi `from` rỗng; trả JPEG và cỡ ảnh.
fn shrink(from: &str, max: u32) -> Result<(Vec<u8>, f64, f64), String> {
    let to = std::env::temp_dir().join(format!("hermes-{}.jpg", uuid()));
    let r = os::shrink(from, max, &to);
    let b = fs::read(&to);
    let _ = fs::remove_file(&to);
    let (b, r) = (b.map_err(|_| format!("Cannot read the picture. {}", r.as_ref().err().map_or(String::new(), |e| clip(e, 200))))?, r?);
    Ok((b, r.0 as f64, r.1 as f64))
}
/// Ảnh để model xem: (base64, kiểu).
/// Như `picture`, thêm PDF.
pub fn attachment(p: &std::path::Path) -> Result<(String, &'static str), String> { let b = fs::read(p).map_err(|e| e.to_string())?; if b.starts_with(b"%PDF") { Ok((b64(&b), "application/pdf")) } else { picture(p) } }
pub fn picture(p: &std::path::Path) -> Result<(String, &'static str), String> {
    let b = fs::read(p).map_err(|e| e.to_string())?;
    let kind = if b.starts_with(b"\x89PNG") { "image/png" } else if b.starts_with(b"\xff\xd8") { "image/jpeg" } else if b.starts_with(b"GIF8") { "image/gif" } else if b.get(8..12) == Some(b"WEBP") { "image/webp" } else { "" };
    if !kind.is_empty() && b.len() < 1_200_000 { return Ok((b64(&b), kind)) }
    if kind == "image/webp" { return Err("This WebP picture is too large".into()) }
    shrink(&p.display().to_string(), 1568).map(|x| (b64(&x.0), "image/jpeg"))
}
pub fn screen(a: &V) -> Result<Seen, String> {
    let act = a.s("action");
    if matches!(act, "capture" | "") { let (b, w, h) = shrink("", 1366)?; *SIZE.lock().unwrap() = (w, h); return Ok(Seen::Shot(b64(&b))) }
    if matches!(act, "click" | "double_click" | "right_click" | "move" | "scroll") {
        let (w, h) = *SIZE.lock().unwrap();
        if w == 0.0 { return Err("Capture the screen first; x and y are pixels of that picture".into()) }
        let (x, y) = (a.n("x").unwrap_or(0.0), a.n("y").unwrap_or(0.0));
        if x < 0.0 || y < 0.0 || x > w || y > h { return Err("x, y are outside the picture".into()) }
        os::point(x / w, y / h, match act { "click" => os::Hit::Click, "double_click" => os::Hit::Double, "right_click" => os::Hit::Right, "scroll" => os::Hit::Scroll(a.s("text") == "up"), _ => os::Hit::Move })?;
    } else if act == "type" { os::type_text(a.s("text"))?
    } else if act == "key" { os::press_keys(&a.s("text").to_lowercase().split('+').map(str::trim).collect::<Vec<_>>())?
    } else { return Err(format!("Unknown action '{act}'")) }
    std::thread::sleep(Duration::from_millis(500));
    screen(&obj! { "action" => "capture" })
}
