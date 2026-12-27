//! Phần giống nhau giữa macOS và Linux.
pub mod edit;
pub mod install;
mod net;
pub mod stage;
pub use {edit::Edit, install::{handle, open_pack, remove}, net::{Abort, Http}};
use std::{ffi::{c_int, c_void}, fs, io::{self, Write}, os::{fd::AsRawFd, unix::{fs::OpenOptionsExt, process::CommandExt}}, path::{Path, PathBuf}, process::{Child, Command}, sync::atomic::{AtomicI32, Ordering::SeqCst}};

extern "C" {
    fn mmap(a: *mut c_void, n: usize, prot: c_int, flags: c_int, fd: c_int, off: i64) -> *mut c_void;
    fn kill(pid: i32, sig: c_int) -> c_int;
    fn flock(fd: c_int, op: c_int) -> c_int;
    fn signal(sig: c_int, f: usize) -> usize;
    fn pipe(p: *mut c_int) -> c_int;
    fn write(fd: c_int, b: *const c_void, n: usize) -> isize;
    fn read(fd: c_int, b: *mut c_void, n: usize) -> isize;
    fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
}
pub const SETUP: &str = "goi-moi";
pub fn home() -> PathBuf { PathBuf::from(std::env::var_os("HOME").unwrap_or_default()) }
/// Tệp chỉ chủ máy đọc được.
pub fn write_mode(p: &Path, b: &[u8], mode: u32) -> io::Result<()> { let _ = fs::remove_file(p); fs::OpenOptions::new().write(true).create_new(true).mode(mode).open(p)?.write_all(b) }
pub fn write_private(p: &Path, b: &[u8]) -> io::Result<()> { write_mode(p, b, 0o600) }
/// Ánh xạ cả tệp vào bộ nhớ tới khi thoát: máy chỉ nạp phần được đọc tới và dùng chung với app khác.
pub fn map_file(p: &Path) -> Option<&'static [u8]> {
    let f = fs::File::open(p).ok()?;
    let n = f.metadata().ok().filter(|m| m.is_file())?.len() as usize;
    unsafe { let v = mmap(std::ptr::null_mut(), n, 1, 2, f.as_raw_fd(), 0); (n > 0 && v as isize != -1).then(|| std::slice::from_raw_parts(v as *const u8, n)) }
}

/// Nhóm tiến trình: đóng nhóm là cả cây tiến trình con tắt theo. Lệnh phải qua `group` trước khi chạy.
pub struct Job(AtomicI32);
impl Job {
    pub fn new() -> Job { Job(AtomicI32::new(0)) }
    pub fn add(&self, c: &Child) { self.0.store(c.id() as i32, SeqCst) }
    pub fn kill(&self) { let p = self.0.swap(0, SeqCst); if p > 0 { unsafe { kill(-p, 9) }; } }
}
impl Drop for Job { fn drop(&mut self) { self.kill() } }
pub fn quiet(exe: &Path) -> Command { Command::new(exe) }
pub fn group(c: &mut Command) { c.process_group(0); }
pub const NAMES: &[&str] = &[""];
/// App mở từ màn hình chính không có PATH của cửa sổ lệnh, nên phải tự tìm thêm.
pub fn tool_dirs() -> Vec<PathBuf> { [".local/bin", ".bun/bin", ".npm-global/bin", ".cargo/bin", ".volta/bin"].iter().map(|d| home().join(d)).chain(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"].map(PathBuf::from)).collect() }
pub fn console_text(b: &[u8]) -> String { String::from_utf8_lossy(b).into_owned() }

/// Ống báo tin về luồng giao diện: 1 có kết quả mới, 2 tắt app, 3 đưa cửa sổ lên trước. Ghi vào ống an toàn cả từ luồng khác lẫn từ tín hiệu của hệ điều hành.
static PIPE: [AtomicI32; 2] = [AtomicI32::new(-1), AtomicI32::new(-1)];
pub const WAKE: u8 = 1;
pub const QUIT: u8 = 2;
pub const FRONT: u8 = 3;
fn tell(v: u8) { let fd = PIPE[1].load(SeqCst); if fd >= 0 { unsafe { write(fd, &v as *const u8 as _, 1) }; } }
/// Luồng khác báo có tin mới.
pub fn wake() { tell(WAKE) }
extern "C" fn on_signal(s: c_int) { tell(if s == 15 || s == 2 { QUIT } else { FRONT }) }
const FRONT_SIGNAL: c_int = if cfg!(target_os = "linux") { 10 } else { 30 };
/// Mở ống và nhận tín hiệu tắt app. Trả về đầu đọc.
pub fn listen() -> i32 { unsafe {
    let mut p = [0; 2];
    pipe(p.as_mut_ptr());
    for fd in p { fcntl(fd, 2, 1); } // chương trình con không giữ ống
    let full: c_int = if cfg!(target_os = "linux") { 0x800 } else { 4 };
    fcntl(p[1], 4, full); // ống đầy thì bỏ qua, không treo
    PIPE[1].store(p[1], SeqCst);
    PIPE[0].store(p[0], SeqCst);
    for s in [2, 15, FRONT_SIGNAL] { signal(s, on_signal as *const () as usize); }
    p[0]
} }
/// Chờ rồi lấy tin trong ống.
pub fn heard(fd: i32) -> Vec<u8> { let mut b = [0; 256]; let n = unsafe { read(fd, b.as_mut_ptr() as _, 256) }; b[..n.max(0) as usize].to_vec() }
