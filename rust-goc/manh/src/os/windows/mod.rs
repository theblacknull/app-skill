//! Phần riêng của Windows.
mod api;
mod install;
mod net;
mod window;
use api::*;
pub use {install::{handle, open_pack, remove}, net::{Abort, Http}, window::{run, system, wake, Edit}};
use std::{fs, io, os::windows::{io::AsRawHandle, process::CommandExt}, path::{Path, PathBuf}, process::{Child, Command}, ptr::{null, null_mut}};

/// Đuôi tên file trên GitHub Releases dành cho hệ này, và tên khi tải về máy.
pub const PACK: &str = "-Setup.exe";
pub const SETUP: &str = "Setup.exe";

pub fn data_dir() -> PathBuf { PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join(crate::ID) }
pub fn write_private(p: &Path, b: &[u8]) -> io::Result<()> { fs::write(p, b) }
/// Ánh xạ cả tệp vào bộ nhớ tới khi thoát: Windows chỉ nạp phần được đọc tới và dùng chung với app khác.
pub fn map_file(p: &Path) -> Option<&'static [u8]> {
    let f = fs::File::open(p).ok()?;
    let n = f.metadata().ok()?.len() as usize;
    unsafe {
        let m = CreateFileMappingW(f.as_raw_handle() as H, null_mut(), 2, 0, 0, null());
        if m.is_null() { return None }
        let v = MapViewOfFile(m, 4, 0, 0, 0) as *const u8;
        CloseHandle(m);
        (!v.is_null()).then(|| std::slice::from_raw_parts(v, n))
    }
}
/// Phông thứ `i` (chữ chính, chữ Trung, ký hiệu, emoji), xếp theo thứ tự nên dùng.
pub fn font_files(bold: bool, i: usize) -> Vec<PathBuf> {
    let n = [["segoeui.ttf", "msyh.ttc", "seguisym.ttf", "seguiemj.ttf"], ["seguisb.ttf", "msyhbd.ttc", "seguisym.ttf", "seguiemj.ttf"]][bold as usize][i];
    vec![PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("Fonts").join(n)]
}
/// DPAPI: chỉ tài khoản Windows này mở được.
pub fn crypt(d: &mut [u8], open: bool) -> Option<Vec<u8>> {
    unsafe {
        let (i, mut o, z) = (BLOB { len: d.len() as u32, p: d.as_mut_ptr() }, BLOB { len: 0, p: null_mut() }, null_mut());
        if if open { CryptUnprotectData(&i, z, z, z, z, 1, &mut o) } else { CryptProtectData(&i, null(), z, z, z, 1, &mut o) } == 0 { return None }
        let s = std::slice::from_raw_parts_mut(o.p, o.len as usize);
        let r = s.to_vec();
        for x in s { std::ptr::write_volatile(x, 0) }
        LocalFree(o.p as H);
        Some(r)
    }
}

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
/// Lệnh chạy không hiện cửa sổ đen.
pub fn quiet(exe: &Path) -> Command { let mut c = Command::new(exe); c.creation_flags(0x0800_0000); c }
pub fn group(_: &mut Command) {}
/// Đuôi của chương trình chạy được, theo thứ tự tìm.
pub const NAMES: &[&str] = &[".exe", ".cmd", ".bat"];
/// Nơi hay có công cụ dòng lệnh mà PATH của app thiếu.
pub fn tool_dirs() -> Vec<PathBuf> { let u = std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_default(); [".local\\bin", "AppData\\Roaming\\npm", "AppData\\Local\\Microsoft\\WinGet\\Links", ".bun\\bin", "AppData\\Local\\pnpm", "scoop\\shims", "AppData\\Local\\Volta\\bin"].iter().map(|d| u.join(d)).collect() }
/// Chữ của chương trình dòng lệnh không phải UTF-8: theo bảng mã của máy.
pub fn console_text(b: &[u8]) -> String { unsafe { let mut o = vec![0u16; b.len()]; let n = MultiByteToWideChar(GetOEMCP(), 0, b.as_ptr(), b.len() as i32, o.as_mut_ptr(), o.len() as i32); String::from_utf16_lossy(&o[..n.max(0) as usize]) } }
