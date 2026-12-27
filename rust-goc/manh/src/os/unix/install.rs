//! App này cũng là bộ cài: mở ở bất kỳ đâu thì tự chép vào máy, tạo lối tắt rồi chạy. Chỉ cho người dùng này, không cần mật khẩu quản trị. Chỗ đặt tệp của từng hệ nằm ở `place`.
use super::{flock, kill, write_mode, FRONT_SIGNAL};
use crate::{os::{data_dir, place}, ui::lang, ID, NAME};
use std::{env, fs, io::{Read, Seek, Write}, os::{fd::AsRawFd, unix::fs::PermissionsExt}, path::{Path, PathBuf}, process::Command, thread::sleep, time::Duration};

/// Khoá giữ tới khi tiến trình tắt, kể cả tắt đột ngột. Trong tệp có số của tiến trình đang giữ.
fn lock(what: &str) -> Option<fs::File> {
    let d = data_dir();
    fs::create_dir_all(&d).ok()?;
    let mut f = fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(d.join(what)).ok()?;
    if unsafe { flock(f.as_raw_fd(), 2 | 4) } != 0 { return None }
    let _ = f.set_len(0); let _ = f.rewind(); let _ = write!(f, "{}", std::process::id());
    Some(f)
}
/// Giữ khoá suốt đời app. false nếu bản khác đang giữ.
fn hold(what: &str) -> bool { lock(what).map(std::mem::forget).is_some() }
fn running() -> Option<i32> { if lock("run.lock").is_some() { return None } let mut s = String::new(); fs::File::open(data_dir().join("run.lock")).ok()?.read_to_string(&mut s).ok()?; s.trim().parse().ok().filter(|p| *p > 1) }
/// Tắt hẳn bản đang chạy: bảo nó đóng, chờ tắt xong, treo thì tắt hộ.
fn close() -> bool {
    for i in 0..80 { let Some(p) = running() else { return true }; if i % 10 == 0 { unsafe { kill(p, if i < 50 { 15 } else { 9 }) }; } sleep(Duration::from_millis(100)) }
    running().is_none()
}
/// Đổi tên đè lên bản cũ: bản đang chạy không bị hỏng, mất điện giữa chừng vẫn còn bản cũ.
pub fn swap(to: &Path, b: &[u8], mode: u32) -> Result<(), String> {
    let say = |e: std::io::Error| lang::with(lang::NO_COPY, &format!("{e}\n{}", to.display()));
    if let Some(d) = to.parent() { fs::create_dir_all(d).map_err(say)? }
    let new = to.with_extension("moi");
    write_mode(&new, b, mode).map_err(say)?;
    fs::set_permissions(&new, fs::Permissions::from_mode(mode)).map_err(say)?;
    fs::rename(&new, to).map_err(say)
}
/// Ảnh lớn nhất trong icon.ico, đã sẵn dạng PNG.
pub fn icon() -> &'static [u8] {
    let b: &[u8] = include_bytes!("../../../assets/icon.ico");
    let n = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) as usize;
    (0..b[4] as usize).map(|i| 6 + i * 16).max_by_key(|e| if b[*e] == 0 { 256 } else { b[*e] as usize }).map_or(&[], |e| &b[n(e + 12)..n(e + 12) + n(e + 8)])
}
fn same(a: &Path, b: &Path) -> bool { matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b) }
fn install(me: &Path) -> Result<(), String> {
    if !close() { return Err(lang::with(lang::STUCK, NAME)) }
    place::put(&fs::read(me).map_err(|e| e.to_string())?)?;
    place::open().map_err(|e| e.to_string())
}
/// Nút "Gỡ cài đặt" trong app gọi hàm này sau khi đã tự hỏi lại người dùng. Bản chạy tại chỗ thì không có gì để gỡ.
pub fn remove() { let e = place::exe(); if env::current_exe().is_ok_and(|m| same(&m, &e)) { let _ = Command::new(e).args(["--uninstall", "--yes"]).spawn(); } }
/// Mở gói vừa tải về rồi chạy bản mới trong đó.
pub fn open_pack(p: &Path) -> bool {
    let d = p.with_extension("mo");
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).is_ok() && Command::new("tar").arg("-xf").arg(p).arg("-C").arg(&d).status().is_ok_and(|s| s.success()) && find(&d, 0).is_some_and(|e| Command::new(e).spawn().is_ok())
}
fn find(d: &Path, depth: u32) -> Option<PathBuf> { fs::read_dir(d).ok()?.flatten().map(|e| e.path()).find_map(|p| if p.is_dir() && depth < 5 { find(&p, depth + 1) } else { (p.is_file() && p.file_name()? == ID).then_some(p) }) }
/// true nếu lần chạy này chỉ để cài hoặc gỡ. `--portable` chạy ngay tại chỗ, `--pack <thư mục>` tạo gói để phát hành.
pub fn handle() -> bool {
    let has = |a: &str| env::args().any(|x| x == a);
    if has("--portable") { return !close() || !hold("run.lock") }
    let r = env::current_exe().map_err(|e| e.to_string()).and_then(|me| {
        if has("--pack") { return place::pack(&fs::read(&me).map_err(|e| e.to_string())?, Path::new(&env::args().next_back().unwrap_or_default())).map(|_| true) }
        if has("--uninstall") {
            if !has("--yes") && !place::say(&lang::with(lang::SURE, NAME), true) { return Ok(true) }
            close();
            place::clear();
            let _ = fs::remove_dir_all(data_dir());
            return Ok(true);
        }
        if same(&me, &place::exe()) { if hold("run.lock") { return Ok(false) } if let Some(p) = running() { unsafe { kill(p, FRONT_SIGNAL) }; } return Ok(true) }
        if !hold("setup.lock") { return Ok(true) } // bấm bộ cài hai lần
        install(&me).map(|_| true)
    });
    r.unwrap_or_else(|e| { place::say(&e, false); true })
}
