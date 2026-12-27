//! Phần riêng của Windows.
mod api;
mod audio;
mod echo;
mod install;
mod paint;
mod picture;
mod window;
use api::*;
pub use {audio::{Mic, Speaker}, echo::Echo, install::{pictures, remove}, paint::{Gfx, Lay, Target}, picture::picture, window::{copy, focus_main, open, run, wake, Edit}};
use std::{ffi::OsStr, fs, os::windows::{io::AsRawHandle, process::CommandExt}, path::{Path, PathBuf}, process::Command, ptr::{null, null_mut}, sync::Arc};

fn var(k: &str) -> PathBuf { PathBuf::from(std::env::var_os(k).unwrap_or_default()) }
pub fn home() -> PathBuf { var("USERPROFILE") }
pub fn data_dir() -> PathBuf { var("APPDATA").join("galoa-bubble") }
pub fn curl() -> PathBuf { var("SystemRoot").join(r"System32\curl.exe") }
/// Lệnh chạy không hiện cửa sổ đen.
pub fn quiet(exe: impl AsRef<OsStr>) -> Command { let mut c = Command::new(exe); c.creation_flags(0x0800_0000); c }
/// Lệnh cần người dùng nhìn thấy: mở trong cửa sổ riêng.
pub fn shown(c: &mut Command) -> &mut Command { c.creation_flags(0x10) }
/// Cách cài chính thức của từng CLI.
pub fn get_cli(name: &str) -> Command {
    if name == "codex" { let mut c = Command::new("cmd"); c.args(["/c", "start", "https://developers.openai.com/codex/cli"]); return c }
    let mut c = Command::new("powershell");
    c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", "irm https://claude.ai/install.ps1 | iex; & \"$env:USERPROFILE\\.local\\bin\\claude.exe\" auth login"]);
    c
}
pub fn sha256(b: &[u8]) -> String {
    let mut o = [0u8; 32];
    let ok = unsafe { BCryptHash(0x41, null(), 0, b.as_ptr(), b.len() as u32, o.as_mut_ptr(), 32) } == 0;
    if ok { o.iter().map(|x| format!("{x:02x}")).collect() } else { String::new() }
}
/// Tệp mô hình ánh xạ vào bộ nhớ: Windows nạp phần đang dùng và tự bỏ khi thiếu RAM.
pub struct Map { p: *const u8, n: usize }
unsafe impl Send for Map {}
unsafe impl Sync for Map {}
impl Map {
    pub fn open(p: &Path) -> Result<Arc<Map>, String> {
        let f = fs::File::open(p).map_err(|e| e.to_string())?;
        let n = f.metadata().map_err(|e| e.to_string())?.len() as usize;
        unsafe {
            let m = CreateFileMappingW(f.as_raw_handle().cast(), null_mut(), 2, 0, 0, null());
            let v = if m.is_null() { m } else { MapViewOfFile(m, 4, 0, 0, 0) };
            if !m.is_null() { CloseHandle(m); }
            if v.is_null() { Err("không đọc được tệp giọng đọc".into()) } else { Ok(Arc::new(Map { p: v.cast(), n })) }
        }
    }
    pub fn all(&self) -> &[u8] { unsafe { std::slice::from_raw_parts(self.p, self.n) } }
}
impl Drop for Map { fn drop(&mut self) { unsafe { UnmapViewOfFile(self.p as H); } } }
