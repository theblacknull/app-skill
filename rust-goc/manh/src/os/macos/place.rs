//! Chỗ đặt app trên macOS: gói `.app` trong ~/Applications, nên Spotlight và Launchpad tìm được.
use super::objc::*;
use crate::{os::unix::{home, install::{icon, swap}}, ID, NAME};
use std::{env, fs, io, path::{Path, PathBuf}, process::Command, ptr::{null, null_mut}};

/// Người dùng đã tự kéo app vào /Applications thì chạy và cập nhật ngay tại đó.
fn bundle() -> PathBuf {
    let all = Path::new("/Applications").join(format!("{NAME}.app"));
    if env::current_exe().is_ok_and(|e| e.starts_with(&all)) { all } else { home().join("Applications").join(format!("{NAME}.app")) }
}
fn inner(b: &Path) -> PathBuf { b.join("Contents/MacOS").join(ID) }
pub fn exe() -> PathBuf { inner(&bundle()) }
fn write(to: &Path, b: &[u8]) -> Result<(), String> {
    let v = env!("CARGO_PKG_VERSION");
    let name = NAME.replace('&', "&amp;").replace('<', "&lt;");
    swap(&to.join("Contents/Info.plist"), format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>\n<key>CFBundleExecutable</key><string>{ID}</string>\n<key>CFBundleIdentifier</key><string>app.{ID}</string>\n<key>CFBundleName</key><string>{name}</string>\n<key>CFBundleDisplayName</key><string>{name}</string>\n<key>CFBundleIconFile</key><string>icon</string>\n<key>CFBundlePackageType</key><string>APPL</string>\n<key>CFBundleShortVersionString</key><string>{v}</string>\n<key>CFBundleVersion</key><string>{v}</string>\n<key>LSMinimumSystemVersion</key><string>11.0</string>\n<key>NSHighResolutionCapable</key><true/>\n</dict></plist>\n").as_bytes(), 0o644)?;
    // icns: một vỏ mỏng quanh ảnh PNG 256.
    let p = icon();
    let mut i = b"icns".to_vec();
    i.extend((p.len() as u32 + 16).to_be_bytes()); i.extend(b"ic08"); i.extend((p.len() as u32 + 8).to_be_bytes()); i.extend(p);
    swap(&to.join("Contents/Resources/icon.icns"), &i, 0o644)?;
    swap(&inner(to), b, 0o755)
}
pub fn put(b: &[u8]) -> Result<(), String> { write(&bundle(), b) }
pub fn pack(b: &[u8], to: &Path) -> Result<(), String> { write(&to.join(format!("{NAME}.app")), b) }
pub fn open() -> io::Result<()> { Command::new("/usr/bin/open").arg("-n").arg(bundle()).status().map(|_| ()) }
pub fn clear() { super::forget(); let _ = fs::remove_dir_all(bundle()); }
/// Bảng báo của máy; `ask` thì có nút đồng ý.
pub fn say(s: &str, ask: bool) -> bool {
    use crate::ui::lang::{t, CANCEL, UNINSTALL};
    unsafe {
        let mut r = 3usize;
        let (yes, no) = if ask { (cfstr(t(UNINSTALL)), cfstr(t(CANCEL))) } else { (null_mut(), null_mut()) };
        CFUserNotificationDisplayAlert(0.0, if ask { 1 } else { 0 }, null(), null(), null(), cfstr(NAME), cfstr(s), yes, no, null(), &mut r) == 0 && r & 3 == 0
    }
}
