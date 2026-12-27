//! Exe này cũng là bộ cài: mở ở bất kỳ đâu thì tự chép vào máy, tạo lối tắt rồi chạy. Chỉ cho người dùng này, không cần quyền quản trị.
use super::{api::*, paint::{f, free}};
use std::{env, ffi::c_void, fs, os::windows::process::CommandExt, path::{Path, PathBuf}, process::Command, ptr::null_mut, thread::sleep, time::Duration};

const NAME: &str = "Galoa Bubble";
const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\GaloaBubble";
const HKCU: isize = 0x80000001u32 as i32 as isize;
const PROGRAMS: GUID = GUID(0xA77F5D77, 0x2E2B, 0x44C3, [0xA6, 0xA2, 0xAB, 0xA6, 0x01, 0x05, 0x4A, 0x51]);
const DESKTOP: GUID = GUID(0xB4BFCC3A, 0xDB2C, 0x424C, [0xB0, 0x29, 0x7F, 0xE9, 0x9A, 0x87, 0xC6, 0x41]);
const LOCAL: GUID = GUID(0xF1B32785, 0x6FBA, 0x4FCF, [0x9D, 0x55, 0x7B, 0x8E, 0x7F, 0x15, 0x70, 0x91]);

fn folder(id: GUID) -> Option<PathBuf> { unsafe { let mut p = null_mut(); let ok = SHGetKnownFolderPath(&id, 0, null_mut(), &mut p) == 0; let s = unwide(p); CoTaskMemFree(p as H); ok.then(|| s.into()) } }
/// Thư mục Ảnh của người dùng, kể cả khi đã dời sang ổ khác hay OneDrive.
pub fn pictures() -> Option<PathBuf> { folder(GUID(0x33E28130, 0x4E1E, 0x4676, [0x83, 0x5A, 0x98, 0x39, 0x5C, 0x3B, 0xC3, 0xBB])) }
pub fn downloads() -> Option<PathBuf> { folder(GUID(0x374DE290, 0x123F, 0x4565, [0x91, 0x64, 0x39, 0xC4, 0x92, 0x5E, 0x46, 0x7B])) }
/// Mở bản đã cài để hỏi gỡ; bản chạy tại chỗ thì không có gì để gỡ.
pub fn remove() { if let Ok(d) = dir() { let e = d.join("galoa-bubble.exe"); if env::current_exe().is_ok_and(|m| matches!((m.canonicalize(), e.canonicalize()), (Ok(a), Ok(b)) if a == b)) { let _ = Command::new(e).arg("--uninstall").spawn(); } } }
fn dir() -> Result<PathBuf, String> { Ok(folder(LOCAL).ok_or("Không tìm thấy thư mục AppData")?.join("Programs").join(NAME)) }
fn links() -> Vec<PathBuf> { [PROGRAMS, DESKTOP].into_iter().filter_map(folder).map(|d| d.join("Galoa Bubble.lnk")).collect() }
unsafe fn shortcut(exe: &Path, lnk: &Path) {
    const T: [u8; 8] = [0xC0, 0, 0, 0, 0, 0, 0, 0x46];
    type S = unsafe extern "system" fn(H, P) -> i32;
    let (mut l, mut p): (H, H) = (null_mut(), null_mut());
    if CoCreateInstance(&GUID(0x00021401, 0, 0, T), null_mut(), 1, &GUID(0x000214F9, 0, 0, T), &mut l) != 0 { return }
    f::<S>(l, 20)(l, wide(exe).as_ptr());
    f::<S>(l, 9)(l, wide(exe.parent().unwrap_or(exe)).as_ptr());
    f::<S>(l, 7)(l, wide(NAME).as_ptr());
    if f::<unsafe extern "system" fn(H, *const GUID, *mut H) -> i32>(l, 0)(l, &GUID(0x0000010B, 0, 0, T), &mut p) == 0 { f::<unsafe extern "system" fn(H, P, i32) -> i32>(p, 6)(p, wide(lnk).as_ptr(), 1); free(p) }
    free(l);
    // Báo cho Windows để biểu tượng hiện và đổi ngay, không đợi khởi động lại.
    for e in [0x2, 0x2000] { SHChangeNotify(e, 0x5, wide(lnk).as_ptr().cast(), null_mut()) }
}
pub fn running() -> Option<H> { let h = unsafe { FindWindowW(wide("GaloaBubble").as_ptr(), null_mut()) }; (!h.is_null()).then_some(h) }
#[repr(C)] struct Entry { size: u32, usage: u32, id: u32, heap: usize, module: u32, threads: u32, parent: u32, pri: i32, flags: u32, exe: [u16; 260] }
#[link(name = "kernel32")] extern "system" { fn CreateToolhelp32Snapshot(f: u32, id: u32) -> H; fn Process32FirstW(s: H, e: *mut Entry) -> i32; fn Process32NextW(s: H, e: *mut Entry) -> i32; fn OpenProcess(a: u32, i: i32, id: u32) -> H; fn TerminateProcess(h: H, c: u32) -> i32; fn WaitForSingleObject(h: H, ms: u32) -> u32; fn CreateMutexW(a: H, own: i32, n: P) -> H; }
/// Các chương trình đang chạy mang tên này, trừ chính mình.
fn alive(name: &str) -> Vec<u32> {
    let mut o = vec![];
    unsafe {
        let s = CreateToolhelp32Snapshot(2, 0);
        if s as isize == -1 { return o }
        let mut e = std::mem::zeroed::<Entry>();
        e.size = std::mem::size_of::<Entry>() as u32;
        let mut ok = Process32FirstW(s, &mut e);
        while ok != 0 { if e.id != std::process::id() && unwide(e.exe.as_ptr()).eq_ignore_ascii_case(name) { o.push(e.id) } ok = Process32NextW(s, &mut e); }
        CloseHandle(s);
    }
    o
}
/// Chờ các chương trình tên này tự tắt trong `ms`, quá hạn thì tắt hẳn. false nếu còn cái không tắt được.
fn stop(name: &str, ms: u32) -> bool {
    for id in alive(name) { unsafe {
        let h = OpenProcess(0x10_0001, 0, id);
        if h.is_null() { continue }
        if WaitForSingleObject(h, ms) != 0 { TerminateProcess(h, 0); WaitForSingleObject(h, 3000); }
        CloseHandle(h);
    } }
    alive(name).is_empty()
}
/// Tắt hẳn bản đang chạy: bảo nó đóng, chờ tắt xong, treo thì tắt hộ.
fn close() -> bool { shut(); stop("galoa-bubble.exe", 2000) }
fn shut() { for i in 0..50 { let Some(h) = running() else { return }; if i % 10 == 0 { unsafe { PostMessageW(h, 0x10, 0, 0); } } sleep(Duration::from_millis(100)) } }

/// Chỗ đặt lệnh `hermes`: thư mục này có sẵn trong PATH của Windows 10 trở lên.
fn command() -> Option<PathBuf> { folder(LOCAL).map(|d| d.join(r"Microsoft\WindowsApps")).filter(|d| d.is_dir()).map(|d| d.join("hermes.exe")) }
/// Lệnh trùng tên của chương trình khác thì không đụng vào.
fn ours(h: &Path) -> bool { let w: Vec<u8> = KEY.bytes().collect(); fs::read(h).is_ok_and(|b| b.windows(w.len()).any(|x| x == w)) }
fn console(b: &mut [u8]) -> bool { let Some(p) = b.get(0x3C..0x40).map(|x| u32::from_le_bytes(x.try_into().unwrap()) as usize) else { return false }; if b.get(p..p + 4) != Some(b"PE\0\0") || b.get(p + 0x5C) != Some(&2) { return false } b[p + 0x5C] = 3; true }
/// Thay exe kể cả khi bản cũ còn đang chạy: Windows cho đổi tên chứ không cho ghi đè. Bản cũ hơn nữa còn bị giữ thì dùng tên khác; hỏng giữa chừng thì trả bản cũ về chỗ.
fn swap(to: &Path, b: &[u8]) -> std::io::Result<()> {
    let new = to.with_extension("new");
    fs::write(&new, b)?;
    let olds = OLD.map(|x| to.with_extension(x));
    for o in &olds { let _ = fs::remove_file(o); }
    let old = olds.iter().find(|o| !o.exists()).unwrap_or(&olds[0]);
    let had = to.exists();
    if had { fs::rename(to, old)? }
    if let Err(e) = fs::rename(&new, to) { if had { let _ = fs::rename(old, to); } return Err(e) }
    let _ = fs::remove_file(old);
    Ok(())
}
const OLD: [&str; 4] = ["old", "old1", "old2", "old3"];

fn install(me: &Path, d: &Path) -> Result<(), String> {
    let exe = d.join("galoa-bubble.exe");
    fs::create_dir_all(d).map_err(|e| e.to_string())?;
    let off = close();
    // Bản cũ chạy bằng quyền quản trị thì không tắt hộ được. Cài tiếp thì bản mới sẽ nhường cho bản cũ, nên phải báo.
    if !off || running().is_some() { return Err("Galoa Bubble đang chạy và không tự tắt được.\nHãy thoát nó (rê chuột lên quả cầu, bấm dấu x) rồi mở lại bộ cài.".into()) }
    let mut b = fs::read(me).map_err(|e| e.to_string())?;
    let mut r = swap(&exe, &b);
    for _ in 0..20 { if r.is_ok() { break } sleep(Duration::from_millis(150)); r = swap(&exe, &b) }
    r.map_err(|e| format!("Không chép được tệp: {e}\n{}", exe.display()))?;
    // Lệnh `hermes` là chính exe này, chỉ khác một số ở đầu tệp để Windows coi là chương trình dòng lệnh.
    if let Some(h) = command().filter(|h| !h.exists() || ours(h)) { if console(&mut b) { let _ = swap(&h, &b); } }
    // Tệp tải từ mạng mang dấu riêng; người dùng đã tự mở nó nên bản đã cài không cần hỏi lại mỗi lần.
    let _ = fs::remove_file(format!("{}:Zone.Identifier", exe.display()));
    let size = (b.len() / 1024) as u32;
    unsafe {
        for l in links() { shortcut(&exe, &l) }
        let set = |k: &str, t: u32, p: *const c_void, n: usize| { RegSetKeyValueW(HKCU, wide(KEY).as_ptr(), wide(k).as_ptr(), t, p, n as u32); };
        let e = exe.display().to_string();
        for (k, v) in [("DisplayName", NAME), ("DisplayVersion", env!("CARGO_PKG_VERSION")), ("Publisher", "Galoa"), ("DisplayIcon", &e), ("InstallLocation", &d.display().to_string()), ("UninstallString", &format!("\"{e}\" --uninstall"))] { let w = wide(v); set(k, 1, w.as_ptr().cast(), w.len() * 2) }
        for (k, v) in [("NoModify", 1u32), ("NoRepair", 1), ("EstimatedSize", size)] { set(k, 4, (&v as *const u32).cast(), 4) }
    }
    let _ = fs::write(exe.with_extension("open"), "");
    // Lỡ cài bằng quyền quản trị thì mở qua Explorer để app chạy quyền thường, lần sau còn cập nhật được.
    let mut run = if unsafe { IsUserAnAdmin() } != 0 { let mut c = Command::new("explorer.exe"); c.arg(&exe); c } else { Command::new(&exe) };
    run.current_dir(d).spawn().map(|_| ()).map_err(|e| e.to_string())
}
/// true ở lần chạy đầu ngay sau khi cài.
pub fn fresh() -> bool { env::current_exe().is_ok_and(|e| fs::remove_file(e.with_extension("open")).is_ok()) }
fn uninstall(d: &Path) -> Result<(), String> {
    if unsafe { MessageBoxW(null_mut(), wide("Gỡ Galoa Bubble khỏi máy này?").as_ptr(), wide(NAME).as_ptr(), 0x5_0124) } != 6 { return Ok(()) }
    close();
    for l in links() { let _ = fs::remove_file(l); }
    if let Some(h) = command().filter(|h| ours(h)) { let _ = Command::new(&h).args(["gateway", "uninstall"]).creation_flags(0x0800_0000).status(); let _ = fs::remove_file(&h); for x in OLD { let _ = fs::remove_file(h.with_extension(x)); } }
    let _ = fs::remove_dir_all(crate::engine::ear::home());
    let _ = fs::remove_dir_all(crate::engine::say::home());
    let _ = fs::remove_dir_all(crate::engine::photo::base());
    unsafe { RegDeleteTreeW(HKCU, wide(KEY).as_ptr()); }
    // Exe đang chạy không tự xoá được nên nhờ cmd; chỉ xoá đúng tệp của mình.
    let d = d.display();
    Command::new("cmd").raw_arg(format!("/d /c ping -n 3 127.0.0.1 >nul & del /f /q \"{d}\\galoa-bubble.exe\" \"{d}\\galoa-bubble.old*\" & rmdir \"{d}\"")).current_dir(env::temp_dir()).creation_flags(0x0800_0000).spawn().map(|_| ()).map_err(|e| e.to_string())
}
/// Mở hai lần liền nhau thì chỉ bản đầu được chạy. Khoá giữ tới khi app tắt.
fn twice() -> bool { unsafe { CreateMutexW(null_mut(), 0, wide("GaloaBubble.one").as_ptr()); } std::io::Error::last_os_error().raw_os_error() == Some(183) }
/// true nếu lần chạy này chỉ để cài hoặc gỡ. `--portable` chạy ngay tại chỗ.
pub fn handle() -> bool {
    let has = |a: &str| env::args().any(|x| x == a);
    if has("--portable") { return false }
    let r = dir().and_then(|d| {
        let me = env::current_exe().map_err(|e| e.to_string())?;
        if has("--uninstall") { return uninstall(&d).map(|_| true) }
        let same = |a: &Path, b: &Path| matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b);
        if me.parent().is_some_and(|p| same(p, &d)) { return Ok(running().is_some() || twice()) }
        install(&me, &d).map(|_| true)
    });
    r.unwrap_or_else(|e| { unsafe { MessageBoxW(null_mut(), wide(e).as_ptr(), wide(NAME).as_ptr(), 0x10); } true })
}
#[cfg(test)]
mod tests { use super::*;
    /// Bản cũ treo, không chịu đóng: vẫn phải tắt hẳn trước khi cài.
    #[test] fn stops_a_stuck_one() {
        let n = format!("galoa-thu-{}.exe", std::process::id());
        let p = env::temp_dir().join(&n);
        fs::copy(r"C:\Windows\System32\ping.exe", &p).unwrap();
        let mut two: Vec<_> = (0..2).map(|_| Command::new(&p).args(["-n", "60", "127.0.0.1"]).creation_flags(0x0800_0000).stdout(std::process::Stdio::null()).spawn().unwrap()).collect();
        assert_eq!(alive(&n).len(), 2);
        assert!(stop(&n, 100) && alive(&n).is_empty());
        for c in &mut two { c.wait().unwrap(); }
        fs::remove_file(p).unwrap();
    }
    /// Cài đè: thay được tệp, và bản cũ hơn còn bị giữ cũng không làm hỏng lần cập nhật sau.
    #[test] fn puts_the_new_one_over_the_old() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = env::temp_dir().join(format!("galoa-swap-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let exe = d.join("a.exe");
        swap(&exe, b"1").unwrap(); swap(&exe, b"2").unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"2");
        fs::write(d.join("a.old"), b"0").unwrap();
        let held = fs::OpenOptions::new().read(true).share_mode(1).open(d.join("a.old")).unwrap();
        swap(&exe, b"3").unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"3");
        drop(held); swap(&exe, b"4").unwrap();
        assert_eq!(fs::read_dir(&d).unwrap().count(), 1);
        fs::remove_dir_all(&d).unwrap();
    }
}
