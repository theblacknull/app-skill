//! HTTP(S) qua chương trình `curl` của máy: TLS, chứng chỉ và proxy đều của hệ điều hành. Mọi thứ, kể cả khoá, đi qua ống vào nên không lộ trong danh sách tiến trình.
use crate::engine::net::{loopback, Url};
use std::{io::{BufRead, BufReader, Read, Write}, process::{Child, ChildStdout, Command, Stdio}, sync::{atomic::{AtomicBool, Ordering::SeqCst}, Arc, Mutex}};

/// Gọi từ luồng khác để ngắt một lượt đang chờ mạng.
#[derive(Clone, Default)]
pub struct Abort(Arc<(Mutex<Option<Child>>, AtomicBool)>);
impl Abort {
    pub fn cancel(&self) { self.0.1.store(true, SeqCst); self.fire(); }
    fn fire(&self) -> Option<i32> { let mut c = self.0.0.lock().unwrap_or_else(|e| e.into_inner()).take()?; let _ = c.kill(); c.wait().ok()?.code() }
    /// Chờ curl tự xong để biết mã lỗi.
    fn end(&self) -> i32 { let c = self.0.0.lock().unwrap_or_else(|e| e.into_inner()).take(); c.and_then(|mut c| c.wait().ok()?.code()).unwrap_or(-1) }
}
/// Một lượt hỏi đáp đang mở.
pub struct Http { pub status: u32, heads: Vec<(String, String)>, out: BufReader<ChildStdout>, abort: Abort }
impl Drop for Http { fn drop(&mut self) { self.abort.fire(); } }
/// Một dòng cấu hình của curl; giá trị trong ngoặc kép.
fn set(o: &mut Vec<u8>, k: &str, v: &[u8]) {
    o.extend(format!("{k} = \"").bytes());
    for c in v { match c { b'"' | b'\\' => o.extend([b'\\', *c]), b'\n' => o.extend(b"\\n"), b'\r' => o.extend(b"\\r"), b'\t' => o.extend(b"\\t"), 11 => o.extend(b"\\v"), c => o.push(*c) } }
    o.extend(b"\"\n");
}
impl Http {
    /// Gửi và chờ phần đầu của câu trả lời. Không tự chuyển hướng: khoá không được theo sang máy chủ khác.
    pub fn open(method: &str, p: &Url, headers: &[(&str, String)], body: &[u8], timeout_ms: i32, abort: &Abort) -> Result<Http, String> {
        let mut o = b"silent\ninclude\nno-buffer\ngloboff\ncompressed\ntlsv1.2\nsuppress-connect-headers\n".to_vec();
        set(&mut o, "url", format!("{}://{}:{}{}", if p.https { "https" } else { "http" }, p.host, p.port, p.path).as_bytes());
        set(&mut o, "proto", if p.https { b"=https" } else { b"=http" });
        if method == "HEAD" { o.extend(b"head\n") } else { set(&mut o, "request", method.as_bytes()) }
        o.extend(format!("connect-timeout = {}\nspeed-limit = 1\nspeed-time = {}\n", if loopback(&p.host) { 2 } else { 15 }, (timeout_ms / 1000).max(1)).bytes());
        let has = |k: &str| headers.iter().any(|h| h.0.eq_ignore_ascii_case(k));
        for (k, v) in headers { set(&mut o, "header", format!("{k}: {}", v.replace(['\r', '\n'], "")).as_bytes()) }
        for k in ["Expect", "Content-Type"] { if !has(k) { set(&mut o, "header", format!("{k}:").as_bytes()) } }
        if !has("User-Agent") { set(&mut o, "user-agent", crate::ID.as_bytes()) }
        if body.contains(&0) { return Err("Chưa gửi được dữ liệu nhị phân".into()) }
        if !body.is_empty() { set(&mut o, "data-raw", body) }
        let mut c = Command::new("curl").args(["-q", "-K", "-"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| "Máy chưa có curl. Hãy cài gói curl rồi thử lại.")?;
        let (mut give, out) = (c.stdin.take().unwrap(), c.stdout.take().unwrap());
        abort.fire();
        *abort.0.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(c);
        let mut r = Http { status: 0, heads: vec![], out: BufReader::new(out), abort: abort.clone() };
        let sent = give.write_all(&o);
        o.fill(0); // có thể chứa khoá
        drop(give);
        if abort.0.1.load(SeqCst) { return Err("Đã dừng".into()) }
        // Phần đầu; bỏ qua các câu trả lời tạm 1xx.
        while sent.is_ok() {
            let mut l = vec![];
            if r.out.read_until(b'\n', &mut l).unwrap_or(0) == 0 { break }
            let l = String::from_utf8_lossy(&l).trim_end().to_string();
            if l.starts_with("HTTP/") { r.status = l.split(' ').nth(1).and_then(|n| n.parse().ok()).unwrap_or(0); r.heads.clear() }
            else if l.is_empty() { if r.status >= 200 { return Ok(r) } }
            else if let Some((k, v)) = l.split_once(':') { r.heads.push((k.trim().into(), v.trim().into())) }
        }
        let code = abort.end();
        Err(if abort.0.1.load(SeqCst) { "Đã dừng".into() } else { match code { 6 => format!("Không tìm thấy máy chủ {}", p.host), 7 => format!("Không kết nối được tới {}", p.host), 28 => "Máy chủ không trả lời kịp".into(), 35 | 51 | 58 | 60 | 77 => "Chứng chỉ TLS không hợp lệ".into(), e => format!("Lỗi mạng {e}") } })
    }
    pub fn header(&self, k: &str) -> String { self.heads.iter().find(|h| h.0.eq_ignore_ascii_case(k)).map(|h| h.1.clone()).unwrap_or_default() }
    /// Đọc tiếp phần thân; 0 là hết.
    pub fn read(&mut self, b: &mut [u8]) -> Result<usize, String> {
        match self.out.read(b) { Ok(0) if self.abort.end() == 0 => Ok(0), Ok(n) if n > 0 => Ok(n), _ => Err("Kết nối bị ngắt giữa chừng".into()) }
    }
}
#[cfg(test)]
mod tests { use super::*;
    /// Máy chủ thử ngay trong bài: xem curl gửi đúng những gì được giao và đọc đúng câu trả lời.
    #[test] fn talks_to_a_server() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let t = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let (mut got, mut b) = (vec![], [0; 4096]);
            while !got.ends_with("cuối\t\"\\".as_bytes()) { let n = s.read(&mut b).unwrap(); if n == 0 { break } got.extend(&b[..n]) }
            s.write_all(b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 201 OK\r\nX-Thu: mot\r\nConnection: close\r\n\r\ndong 1\ndong 2").unwrap();
            String::from_utf8(got).unwrap()
        });
        let mut r = crate::engine::net::send("POST", &format!("http://127.0.0.1:{port}/a?b=1"), &[("X-Khoa", "bi\r\nmat".into())], "đầu\ncuối\t\"\\".as_bytes(), 5000, &Default::default()).unwrap();
        assert_eq!((r.status, &*r.header("x-thu"), r.line().unwrap(), r.line().unwrap(), r.line().unwrap()), (201, "mot", Some("dong 1".into()), Some("dong 2".into()), None));
        let got = t.join().unwrap();
        assert!(got.starts_with("POST /a?b=1 HTTP/1.1\r\n") && got.contains("X-Khoa: bimat\r\n") && got.ends_with("đầu\ncuối\t\"\\") && !got.contains("Expect") && !got.contains("Content-Type"), "{got}");
    }
}
