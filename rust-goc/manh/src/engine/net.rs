//! HTTP(S) đi ra bằng WinHTTP: TLS, chứng chỉ và proxy của chính Windows.
use crate::win::*;
use std::{ptr::{null, null_mut}, sync::{atomic::{AtomicBool, AtomicPtr, Ordering::SeqCst}, Arc, OnceLock}};

struct Session(H);
unsafe impl Send for Session {}
unsafe impl Sync for Session {}
fn session() -> H {
    static S: OnceLock<Session> = OnceLock::new();
    S.get_or_init(|| unsafe {
        let h = WinHttpOpen(wide(crate::ID).as_ptr(), 4, null(), null(), 0);
        // TLS 1.2 trở lên, tự giải nén gzip/deflate, HTTP/2.
        for (o, v) in [(84u32, 0x800u32 | 0x2000), (118, 3), (133, 1)] { WinHttpSetOption(h, o, &v as *const _ as _, 4); }
        Session(h)
    }).0
}
/// Đóng từ luồng khác để ngắt một lượt đang chờ mạng.
#[derive(Clone, Default)]
pub struct Abort(Arc<(AtomicPtr<std::ffi::c_void>, AtomicBool)>);
impl Abort {
    pub fn cancel(&self) { self.0.1.store(true, SeqCst); self.fire() }
    fn fire(&self) { let h = self.0.0.swap(null_mut(), SeqCst); if !h.is_null() { unsafe { WinHttpCloseHandle(h) }; } }
}

pub struct Resp { pub status: u32, req: H, conn: H, abort: Abort, buf: Vec<u8>, eof: bool }
impl Drop for Resp { fn drop(&mut self) { self.abort.fire(); unsafe { WinHttpCloseHandle(self.conn) }; } }
pub struct Url { pub https: bool, pub host: String, pub port: u16, pub path: String }
pub fn url(u: &str) -> Option<Url> {
    let (https, rest) = if let Some(r) = u.strip_prefix("https://") { (true, r) } else { (false, u.strip_prefix("http://")?) };
    let cut = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (auth, path) = rest.split_at(cut);
    let path = path.split('#').next().unwrap_or("");
    let (host, port) = match auth.rsplit_once(':') { Some((h, p)) if !p.ends_with(']') => (h, p.parse().ok()?), _ => (auth, if https { 443 } else { 80 }) };
    if host.is_empty() || host.contains('@') || u.chars().any(|c| c.is_control()) { return None }
    Some(Url { https, host: host.into(), port, path: if path.starts_with('/') { path.into() } else { format!("/{path}") } })
}
/// Máy này hoặc máy trong mạng nhà: ở đây http là bình thường, không cản người dùng.
fn near(h: &str) -> bool { loopback(h) || h.ends_with(".local") || h.parse::<std::net::Ipv4Addr>().is_ok_and(|a| a.is_private() || a.is_link_local()) }
pub fn loopback(host: &str) -> bool { matches!(host.trim_matches(['[', ']']), "localhost" | "::1") || host.parse::<std::net::Ipv4Addr>().is_ok_and(|a| a.is_loopback()) }

pub fn send(method: &str, u: &str, headers: &[(&str, String)], body: &[u8], timeout_ms: i32, abort: &Abort) -> Result<Resp, String> {
    let p = url(u).ok_or("Địa chỉ không hợp lệ")?;
    if !p.https && !near(&p.host) { return Err("Trang này không có https nên không an toàn".into()) }
    unsafe {
        let conn = WinHttpConnect(session(), wide(&p.host).as_ptr(), p.port, 0);
        if conn.is_null() { return Err(format!("Không nối được {}", p.host)) }
        let req = WinHttpOpenRequest(conn, wide(method).as_ptr(), wide(&p.path).as_ptr(), null(), null(), null_mut(), if p.https { 0x800000 } else { 0 });
        if req.is_null() { WinHttpCloseHandle(conn); return Err("Không tạo được yêu cầu".into()) }
        abort.fire();
        abort.0.0.store(req, SeqCst);
        let mut r = Resp { status: 0, req, conn, abort: abort.clone(), buf: vec![], eof: false };
        if abort.0.1.load(SeqCst) { return Err("Đã dừng".into()) }
        WinHttpSetTimeouts(req, 10_000, if loopback(&p.host) { 2000 } else { 15_000 }, 60_000, timeout_ms);
        // Không tự chuyển hướng: khoá không được theo sang máy chủ khác.
        WinHttpSetOption(req, 88, &0u32 as *const _ as _, 4);
        let h: String = headers.iter().map(|(k, v)| format!("{k}: {}\r\n", v.replace(['\r', '\n'], ""))).collect();
        let hw = wide(&h);
        let fail = |r: Resp| { let e = GetLastError(); drop(r); Err(match e { 12002 => "Máy chủ không trả lời kịp".into(), 12007 => format!("Không tìm thấy máy chủ {}", p.host), 12029 | 12030 => format!("Không kết nối được tới {}", p.host), 12175 => "Chứng chỉ TLS không hợp lệ".into(), e => format!("Lỗi mạng {e}") }) };
        if WinHttpSendRequest(req, if h.is_empty() { null() } else { hw.as_ptr() }, if h.is_empty() { 0 } else { u32::MAX }, body.as_ptr() as _, body.len() as u32, body.len() as u32, 0) == 0 { return fail(r) }
        if WinHttpReceiveResponse(req, null_mut()) == 0 { return fail(r) }
        let mut n = 4u32;
        WinHttpQueryHeaders(req, 19 | 0x20000000, null(), &mut r.status as *mut _ as _, &mut n, null_mut());
        Ok(r)
    }
}
impl Resp {
    pub fn header(&self, k: &str) -> String {
        unsafe {
            let (mut b, mut n) = (vec![0u16; 1024], 2048u32);
            if WinHttpQueryHeaders(self.req, 65535, wide(k).as_ptr(), b.as_mut_ptr() as _, &mut n, null_mut()) == 0 { return String::new() }
            b.truncate(n as usize / 2);
            String::from_utf16_lossy(&b)
        }
    }
    fn fill(&mut self) -> Result<usize, String> {
        let (at, mut got) = (self.buf.len(), 0u32);
        self.buf.resize(at + 8192, 0);
        let ok = !self.eof && unsafe { WinHttpReadData(self.req, self.buf.as_mut_ptr().add(at), 8192, &mut got) } != 0;
        self.buf.truncate(at + got as usize);
        if got == 0 { self.eof = true }
        if ok || self.eof && got == 0 && at == 0 { Ok(got as usize) } else { Err("Kết nối bị ngắt giữa chừng".into()) }
    }
    /// Một dòng của luồng trả về; None là hết.
    pub fn line(&mut self) -> Result<Option<String>, String> {
        let mut from = 0;
        loop {
            if let Some(i) = self.buf[from..].iter().position(|c| *c == b'\n') { let l: Vec<u8> = self.buf.drain(..=from + i).collect(); return Ok(Some(String::from_utf8_lossy(&l).trim_end().to_string())) }
            from = self.buf.len();
            if from > 32 << 20 { return Err("Trả lời sai dạng".into()) }
            if self.eof || self.fill()? == 0 { let l = std::mem::take(&mut self.buf); return Ok(if l.is_empty() { None } else { Some(String::from_utf8_lossy(&l).into_owned()) }) }
        }
    }
    pub fn text(&mut self, max: usize) -> String { String::from_utf8_lossy(&self.bytes(max)).into_owned() }
    pub fn bytes(&mut self, max: usize) -> Vec<u8> {
        while !self.eof && self.buf.len() < max { if self.fill().unwrap_or(0) == 0 { break } }
        self.buf.truncate(max);
        std::mem::take(&mut self.buf)
    }
}
#[cfg(test)]
mod tests { use super::*;
    #[test] fn https_only() { assert!(send("GET", "http://example.com/", &[], &[], 9, &Default::default()).is_err_and(|e| e.contains("https"))); assert!(loopback("127.0.0.1") && !loopback("127.0.0.1.evil.vn")); for (h, ok) in [("192.168.1.9", true), ("10.0.0.2", true), ("nas.local", true), ("8.8.8.8", false), ("192.168.1.9.evil.vn", false)] { assert_eq!(near(h), ok, "{h}") } }
    /// Mất mạng: trả lỗi, không treo. Tên miền `.invalid` không bao giờ có thật.
    #[test] fn survives_no_network() { let t = std::time::Instant::now(); assert!(send("GET", "https://khong-co.invalid/", &[], &[], 3000, &Default::default()).is_err() && t.elapsed().as_secs() < 15); }
    #[test] fn urls() {
        let u = url("https://a.b:8443/v1?x=1#y").unwrap(); assert_eq!((u.https, &*u.host, u.port, &*u.path), (true, "a.b", 8443, "/v1?x=1"));
        assert_eq!(url("http://x?q").unwrap().path, "/?q");
        for b in ["ftp://x", "https://", "http://u@h/", "http://h:abc/", "http://a\r\nb/"] { assert!(url(b).is_none(), "{b}") }
    }
}
