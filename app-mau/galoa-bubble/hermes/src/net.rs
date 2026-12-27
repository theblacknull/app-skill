//! HTTP(S) đi ra. Kết nối và TLS do lớp hệ điều hành lo, ở đây là luật an toàn và cách đọc câu trả lời.
use crate::os::Http;
pub use crate::os::Abort;

pub struct Resp { pub status: u32, http: Http, buf: Vec<u8>, eof: bool }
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
pub fn loopback(host: &str) -> bool { matches!(host.trim_matches(['[', ']']), "localhost" | "::1") || host.parse::<std::net::Ipv4Addr>().is_ok_and(|a| a.is_loopback()) }

pub fn send(method: &str, u: &str, headers: &[(&str, String)], body: &[u8], timeout_ms: i32, abort: &Abort) -> Result<Resp, String> {
    let p = url(u).ok_or("Địa chỉ không hợp lệ")?;
    let http = Http::open(method, &p, headers, body, timeout_ms, abort)?;
    Ok(Resp { status: http.status, http, buf: vec![], eof: false })
}
impl Resp {
    pub fn header(&self, k: &str) -> String { self.http.header(k) }
    fn fill(&mut self) -> Result<usize, String> {
        if self.eof { return Ok(0) }
        let at = self.buf.len();
        self.buf.resize(at + 8192, 0);
        let r = self.http.read(&mut self.buf[at..]);
        let got = *r.as_ref().unwrap_or(&0);
        self.buf.truncate(at + got);
        if got == 0 { self.eof = true }
        r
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
    #[test] fn urls() {
        let u = url("https://a.b:8443/v1?x=1#y").unwrap(); assert_eq!((u.https, &*u.host, u.port, &*u.path), (true, "a.b", 8443, "/v1?x=1"));
        assert_eq!(url("http://x?q").unwrap().path, "/?q");
        for b in ["ftp://x", "https://", "http://u@h/", "http://h:abc/", "http://a\r\nb/"] { assert!(url(b).is_none(), "{b}") }
    }
}
