//! Chạy chương trình khác: nhóm tiến trình, tìm lệnh, lấy kết quả có giới hạn.
use crate::{os, util::*};
pub use crate::os::{quiet, Job};
use std::{io::Read, path::{Path, PathBuf}, process::{Command, Stdio}, sync::mpsc, time::{Duration, Instant}};

/// Tìm chương trình trong PATH và ở những nơi hay cài công cụ.
pub fn which(name: &str) -> Option<PathBuf> {
    let p = Path::new(name);
    let names = |d: PathBuf| if p.extension().is_some() { vec![d.join(p)] } else { os::NAMES.iter().map(|e| d.join(format!("{name}{e}"))).collect() };
    if p.is_absolute() { return names(PathBuf::new()).into_iter().find(|f| f.is_file()) }
    let mut dirs: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).filter(|d| d.is_absolute()).collect();
    dirs.extend(os::tool_dirs());
    dirs.into_iter().flat_map(names).find(|f| os::real(f))
}

/// Chạy tới khi xong, hết giờ hoặc bị dừng; giữ phần đầu và phần cuối của kết quả dài.
pub fn capture(mut c: Command, limit: Duration, stop: &dyn Fn() -> bool) -> Result<(i32, String), String> {
    let job = Job::new();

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
        if stop() { break (-1, "Stopped by the person") }
        if start.elapsed() > limit { break (-1, "Timed out") }
        if let Ok(b) = rx.recv_timeout(Duration::from_millis(40)) { add(b) }
    };
    job.kill();
    let _ = ch.wait();
    while let Ok(b) = rx.recv_timeout(Duration::from_millis(500)) { add(b) }
    let mut o = console_text(&head);
    if lost > 0 { o += &format!("\n[… {lost} bytes left out …]\n") }
    o += &console_text(&tail);
    if !why.is_empty() { return Err(format!("{why}\n{o}")) }
    Ok((code, o))
}
/// Chính chương trình này, để mở thêm tiến trình phụ. Nằm trong exe khác tên thì thêm cờ để nó biết phải chạy phần Hermes.
pub fn me() -> Command {
    let e = std::env::current_exe().unwrap_or_else(|_| "hermes".into());
    let mine = named(&e);
    let mut c = quiet(&e);
    if !mine { c.arg("--hermes"); }
    c
}
pub fn named(e: &Path) -> bool { e.file_stem().is_some_and(|s| s.to_string_lossy().to_lowercase().starts_with("hermes")) }
/// Chạy một đoạn lệnh bằng vỏ lệnh của máy: PowerShell 5.1 hoặc sh.
pub fn shell(code: &str, cwd: &Path, secs: u64, stop: &dyn Fn() -> bool) -> Result<(i32, String), String> {
    let mut c = os::shell(code);
    c.current_dir(cwd).stdin(Stdio::null());
    capture(c, Duration::from_secs(secs), stop)
}
