//! Chạy chương trình khác: nhóm tiến trình, tìm lệnh, lấy kết quả có giới hạn.
use crate::win::*;
use std::{io::Read, os::windows::{io::AsRawHandle, process::CommandExt}, path::{Path, PathBuf}, process::{Child, Command, Stdio}, ptr::{null, null_mut}, sync::mpsc, time::{Duration, Instant}};

/// Nhóm tiến trình: đóng nhóm là cả cây tiến trình con tắt theo.
pub struct Job(H);
unsafe impl Send for Job {}
unsafe impl Sync for Job {}
impl Job {
    pub fn new() -> Job { unsafe {
        let j = CreateJobObjectW(null_mut(), null());
        let l = JOBLIMIT { flags: 0x2000, ..Default::default() };
        SetInformationJobObject(j, 9, &l as *const _ as _, size_of::<JOBLIMIT>() as u32);
        Job(j)
    } }
    pub fn add(&self, c: &Child) { unsafe { AssignProcessToJobObject(self.0, c.as_raw_handle() as H) }; }
    pub fn kill(&self) { unsafe { TerminateJobObject(self.0, 1) }; }
}
impl Drop for Job { fn drop(&mut self) { unsafe { CloseHandle(self.0) }; } }

/// Tìm chương trình trong PATH (.exe trước, rồi .cmd/.bat như npx).
pub fn which(name: &str) -> Option<PathBuf> {
    let p = Path::new(name);
    let names = |d: PathBuf| if p.extension().is_some() { vec![d.join(p)] } else { ["exe", "cmd", "bat"].iter().map(|e| d.join(format!("{name}.{e}"))).collect() };
    if p.is_absolute() { return names(PathBuf::new()).into_iter().find(|f| f.is_file()) }
    let user = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default();
    let mut dirs: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).filter(|d| d.is_absolute()).collect();
    dirs.extend([user.join(".local\\bin"), user.join("AppData\\Roaming\\npm"), user.join("AppData\\Local\\Microsoft\\WinGet\\Links"), user.join(".bun\\bin"), user.join("AppData\\Local\\pnpm"), user.join("scoop\\shims"), user.join("AppData\\Local\\Volta\\bin")]);
    dirs.into_iter().flat_map(names).find(|f| f.is_file())
}
pub fn quiet(exe: &Path) -> Command { let mut c = Command::new(exe); c.creation_flags(0x0800_0000); c }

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
/// Chữ của chương trình dòng lệnh: UTF-8, không phải thì theo bảng mã của máy.
fn console_text(b: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(b) { return s.into() }
    unsafe { let mut o = vec![0u16; b.len()]; let n = MultiByteToWideChar(GetOEMCP(), 0, b.as_ptr(), b.len() as i32, o.as_mut_ptr(), o.len() as i32); String::from_utf16_lossy(&o[..n.max(0) as usize]) }
}
#[cfg(test)]
mod tests { use super::*;
    #[test] fn runs_and_stops() {
        let cmd = |a: &str| { let mut c = quiet(&which("cmd").unwrap()); c.args(["/d", "/c", a]); c };
        assert_eq!(capture(cmd("echo xin& exit 3"), Duration::from_secs(9), &|| false).unwrap(), (3, "xin\r\n".into()));
        let t = Instant::now();
        assert!(capture(cmd("ping -n 30 127.0.0.1"), Duration::from_millis(300), &|| false).is_err() && t.elapsed().as_secs() < 5);
    }
}
