//! Chạy lệnh và sửa tệp ở máy khác: máy chủ qua `ssh` có sẵn của Windows, hoặc một container Docker.
use crate::{proc::*, store::config, util::*};
use std::{io::{Read, Write}, process::{Command, Stdio}, time::{Duration, Instant}};

#[derive(Clone, PartialEq, Debug)] pub struct Remote { ssh: bool, name: String, port: String }
/// Nơi đang đặt trong cấu hình; None là máy này.
pub fn here() -> Option<Remote> { of(config().s("remote")) }
pub fn of(s: &str) -> Option<Remote> {
    let (k, n) = s.trim().split_once(' ')?;
    let n = n.trim();
    // Tên không được thành tham số khác của ssh hay docker.
    if n.is_empty() || n.starts_with('-') || !n.chars().all(|c| c.is_ascii_alphanumeric() || "-_.@:[]".contains(c)) { return None }
    let (n, p) = match n.rsplit_once(':') { Some((h, p)) if k == "ssh" && !p.is_empty() && p.bytes().all(|c| c.is_ascii_digit()) && !h.ends_with(':') => (h, p), _ => (n, "") };
    matches!(k, "ssh" | "docker").then(|| Remote { ssh: k == "ssh", name: n.into(), port: p.into() })
}
/// Bọc chữ cho sh.
pub fn q(s: &str) -> String { format!("'{}'", s.replace('\'', r"'\''")) }
impl Remote {
    pub fn label(&self) -> String { format!("{} {}", if self.ssh { "ssh" } else { "docker" }, self.name) }
    pub fn command(&self, script: &str, secs: u64) -> Result<Command, String> {
        let s = b64(script.as_bytes());
        // Windows giới hạn độ dài một dòng lệnh.
        if s.len() > 28_000 { return Err("The command is too long; write it to a file first".into()) }
        let wrap = format!("s=$(echo {s}|base64 -d);T=;{}if command -v bash >/dev/null 2>&1;then exec $T bash -c \"$s\";else exec $T sh -c \"$s\";fi", if secs > 0 { format!("timeout 1 true 2>/dev/null&&T=\"timeout {secs}\";") } else { String::new() });
        let mut c;
        if self.ssh {
            c = quiet(&which("ssh").ok_or("ssh is not installed on this computer")?);
            if let Some(f) = std::env::var_os("HERMES_SSH_CONFIG") { c.arg("-F").arg(f); }
            c.args(["-T", "-o", "BatchMode=yes", "-o", "ConnectTimeout=10", "-o", "ServerAliveInterval=15"]);
            if !self.port.is_empty() { c.args(["-p", &self.port]); }
            c.args([&self.name, "--"]).arg(format!("sh -c '{wrap}'"));
        } else {
            c = quiet(&which("docker").ok_or("Docker is not installed on this computer")?);
            c.args(["exec", "-i", &self.name, "sh", "-c", &wrap]);
        }
        Ok(c)
    }
    pub fn run(&self, script: &str, secs: u64, stop: &dyn Fn() -> bool) -> Result<(i32, String), String> {
        let mut c = self.command(script, secs)?;
        c.stdin(Stdio::null());
        capture(c, Duration::from_secs(secs + 15), stop).map(|(k, o)| (k, if k == 255 && self.ssh { self.hint(&o) } else { o }))
    }
    fn hint(&self, o: &str) -> String { if o.trim().is_empty() { return format!("Could not connect to {}", self.label()) } let n = format!("{}{}", self.name, if self.port.is_empty() { String::new() } else { format!(" -p {}", self.port) }); if o.contains("Host key verification") || o.contains("Permission denied") { format!("{o}\n[The person must first run once in their own terminal: ssh {n} , accept the host key, and set up key sign-in (no password prompt).]") } else { o.into() } }
    /// Gửi và nhận nguyên byte, dùng cho tệp.
    pub fn raw(&self, script: &str, input: &[u8], stop: &dyn Fn() -> bool) -> Result<Vec<u8>, String> {
        let mut ch = self.command(script, 0)?.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
        let job = Job::new();
        job.add(&ch);
        let (mut i, o, mut e) = (ch.stdin.take().unwrap(), ch.stdout.take().unwrap(), ch.stderr.take().unwrap());
        std::thread::scope(|s| {
            s.spawn(move || { let _ = i.write_all(input); });
            let o = s.spawn(move || { let mut b = vec![]; let _ = o.take((32 << 20) + 1).read_to_end(&mut b); b });
            let e = s.spawn(move || { let mut b = vec![]; let _ = e.read_to_end(&mut b); console_text(&b) });
            let end = Instant::now() + Duration::from_secs(120);
            let code = loop {
                if let Ok(Some(c)) = ch.try_wait() { break c.code().unwrap_or(-1) }
                if o.is_finished() && e.is_finished() || stop() || Instant::now() > end { std::thread::sleep(Duration::from_millis(100)); if let Ok(Some(c)) = ch.try_wait() { break c.code().unwrap_or(-1) } job.kill(); let _ = ch.wait(); break -1 }
                std::thread::sleep(Duration::from_millis(20));
            };
            let (o, e) = (o.join().unwrap_or_default(), e.join().unwrap_or_default());
            if o.len() > 32 << 20 { return Err("Larger than 32 MB; read part of it with terminal".into()) }
            if code == 0 { Ok(o) } else { Err(if e.trim().is_empty() && !(self.ssh && code == 255) { format!("Failed on {} (code {code})", self.label()) } else { self.hint(e.trim()) }) }
        })
    }
}
#[cfg(test)]
mod tests { use super::*;
    #[test] fn names() {
        assert_eq!(of("ssh me@h.vn:2222").unwrap(), Remote { ssh: true, name: "me@h.vn".into(), port: "2222".into() });
        assert_eq!(of("docker web-1").unwrap().label(), "docker web-1");
        for b in ["", "off", "ssh -oProxyCommand=x", "docker a b", "ssh a;b", "ftp x", "ssh $(x)"] { assert!(of(b).is_none(), "{b}") }
        assert_eq!(q("a'b"), r"'a'\''b'");
    }
}
