//! Chỗ đặt app trên Linux: exe ở ~/.local/share, một mục trong danh sách ứng dụng để tìm và mở.
use super::under;
use crate::{os::unix::install::{icon, swap}, ID, NAME};
use std::{fs, io, path::{Path, PathBuf}, process::{Command, Stdio}};

fn share() -> PathBuf { under("XDG_DATA_HOME", ".local/share") }
fn dir() -> PathBuf { share().join(ID) }
fn entry() -> PathBuf { share().join("applications").join(format!("{ID}.desktop")) }
pub fn exe() -> PathBuf { dir().join(ID) }
pub fn put(b: &[u8]) -> Result<(), String> {
    swap(&exe(), b, 0o755)?;
    swap(&dir().join("icon.png"), icon(), 0o644)?;
    let e = exe().display().to_string().replace('\\', "\\\\").replace(['"', '`', '$'], "");
    swap(&entry(), format!("[Desktop Entry]\nType=Application\nName={NAME}\nExec=\"{e}\"\nIcon={}\nTerminal=false\nCategories=Utility;\nStartupWMClass={ID}\nActions=remove;\n\n[Desktop Action remove]\nName=Uninstall\nName[vi]=Gỡ cài đặt\nName[ru]=Удалить\nName[zh]=卸载\nExec=\"{e}\" --uninstall\n", dir().join("icon.png").display()).as_bytes(), 0o644)
}
pub fn open() -> io::Result<()> { Command::new(exe()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(|_| ()) }
pub fn clear() { let _ = fs::remove_file(entry()); for f in [exe(), dir().join("icon.png")] { let _ = fs::remove_file(f); } let _ = fs::remove_dir(dir()); }
pub fn pack(b: &[u8], to: &Path) -> Result<(), String> { swap(&to.join(ID), b, 0o755) }
/// Bảng báo của máy; `ask` thì có nút đồng ý. Không có công cụ nào thì ghi ra cửa sổ lệnh và coi như không đồng ý.
pub fn say(s: &str, ask: bool) -> bool {
    for (c, a) in [("zenity", [if ask { "--question" } else { "--error" }, "--no-markup", "--title", NAME, "--text", s]), ("kdialog", ["--title", NAME, if ask { "--yesno" } else { "--error" }, s, "", ""])] {
        if let Ok(r) = Command::new(c).args(a.iter().filter(|x| !x.is_empty())).stderr(Stdio::null()).status() { return r.success() }
    }
    eprintln!("{s}");
    false
}
