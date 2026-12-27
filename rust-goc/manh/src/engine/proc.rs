//! Chạy chương trình khác: nhóm tiến trình, tìm lệnh, lấy kết quả có giới hạn.
use crate::os::{self, Job};
#[allow(unused_imports)] pub use crate::os::quiet;
use std::{io::Read, path::{Path, PathBuf}, process::{Command, Stdio}, sync::mpsc, time::{Duration, Instant}};

/// Tìm chương trình trong PATH rồi ở những nơi hay cài công cụ.
pub fn which(name: &str) -> Option<PathBuf> {
    let p = Path::new(name);
    let names = |d: PathBuf| -> Vec<PathBuf> { if p.extension().is_some() { vec![d.join(p)] } else { os::NAMES.iter().map(|e| d.join(format!("{name}{e}"))).collect() } };
    if p.is_absolute() { return names(PathBuf::new()).into_iter().find(|f| f.is_file()) }
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path).filter(|d| d.is_absolute()).chain(os::tool_dirs()).flat_map(names).find(|f| f.is_file())
}

/// Chạy tới khi xong, hết giờ hoặc bị dừng; giữ phần đầu và phần cuối của kết quả dài.
pub fn capture(mut c: Command, limit: Duration, stop: &dyn Fn() -> bool) -> Result<(i32, String), String> {
    let job = Job::new();
    os::group(&mut c);
    let mut ch = c.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    job.add(&ch);
    let (tx, rx) = mpsc::channel();
    let pump = |mut r: Box<dyn Read + Send>, tx: mpsc::Sender<Vec<u8>>| std::thread::spawn(move || { let mut b = [0u8; 8192]; while let Ok(n) = r.read(&mut b) { if n == 0 || tx.send(b[..n].to_vec()).is_err() { break } } });
    pump(Box::new(ch.stdout.take().unwrap()), tx.clone());
    pump(Box::new(ch.stderr.take().unwrap()), tx);
    let (start, mut head, mut tail, mut lost) = (Instant::now(), Vec::<u8>::new(), Vec::<u8>::new(), 0usize);
    let mut add = |b: Vec<u8>| { let room = 12_000usize.saturating_sub(head.len()).min(b.len()); head.extend_from_slice(&b[..room]); tail.extend_from_slice(&b[room..]); if tail.len() > 40_000 { let cut = tail.len() - 18_000; lost += cut; tail.drain(..cut); } };
    let (code, why) = loop {
        while let Ok(b) = rx.try_recv() { add(b) }
        if let Ok(Some(s)) = ch.try_wait() { break (s.code().unwrap_or(-1), "") }
        if stop() { break (-1, "Đã dừng") }
        if start.elapsed() > limit { break (-1, "Quá giờ") }
        if let Ok(b) = rx.recv_timeout(Duration::from_millis(40)) { add(b) }
    };
    job.kill();
    let _ = ch.wait();
    while let Ok(b) = rx.recv_timeout(Duration::from_millis(500)) { add(b) }
    let mut o = console_text(&head);
    if lost > 0 { o += &format!("\n[… bỏ bớt {lost} byte …]\n") }
    o += &console_text(&tail);
    if !why.is_empty() { return Err(format!("{why}\n{o}")) }
    Ok((code, o))
}
fn console_text(b: &[u8]) -> String { std::str::from_utf8(b).map_or_else(|_| os::console_text(b), Into::into) }
#[cfg(test)]
mod tests { use super::*;
    #[test] fn runs_and_stops() {
        let (sh, args, say, end, long) = if cfg!(windows) { ("cmd", vec!["/d", "/c"], "echo xin& exit 3", "xin\r\n", "ping -n 30 127.0.0.1") } else { ("sh", vec!["-c"], "echo xin; exit 3", "xin\n", "sleep 30 & sleep 30") };
        let cmd = |a: &str| { let mut c = quiet(&which(sh).unwrap()); c.args(&args).arg(a); c };
        assert_eq!(capture(cmd(say), Duration::from_secs(9), &|| false).unwrap(), (3, end.into()));
        let t = Instant::now();
        assert!(capture(cmd(long), Duration::from_millis(300), &|| false).is_err() && t.elapsed().as_secs() < 5);
    }
}
