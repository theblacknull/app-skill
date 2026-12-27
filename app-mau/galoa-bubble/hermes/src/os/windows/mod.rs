//! Phần riêng của Windows.
mod api;
mod console;
mod net;
use super::{under, Hit};
use api::*;
pub use {console::{cols, echo, key, utf8, Con}, net::{Abort, Http}};
use crate::{proc, util::b64};
use std::{fs, os::windows::{io::{AsRawHandle, FromRawHandle}, process::CommandExt}, path::{Path, PathBuf}, process::{Child, Command, Stdio}, ptr::{null, null_mut}, time::Duration};

pub const SHELL: &str = "Windows, PowerShell";
pub const SHELL_RULE: &str = "Windows PowerShell 5.1 command (no && or ||; use ; and if($?))";
pub const ENTER: &str = "\r\n";
pub const EDITOR: &str = "notepad";
pub const GET_CLAUDE: &str = "chưa cài: irm https://claude.ai/install.ps1 | iex";
/// Đuôi của chương trình chạy được, theo thứ tự tìm (npx là .cmd).
pub const NAMES: &[&str] = &[".exe", ".cmd", ".bat"];

fn var(k: &str) -> PathBuf { PathBuf::from(std::env::var_os(k).unwrap_or_default()) }
fn system(f: &str) -> PathBuf { PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32").join(f) }
pub fn home() -> PathBuf { var("USERPROFILE") }
pub fn data_dir() -> PathBuf { var("APPDATA") }
pub fn tar() -> PathBuf { system("tar.exe") }
/// Không có số ngẫu nhiên an toàn thì dừng hẳn, không dùng tạm nguồn yếu.
pub fn random(b: &mut [u8]) { assert!(unsafe { BCryptGenRandom(null_mut(), b.as_mut_ptr(), b.len() as u32, 2) } == 0) }
/// DPAPI: chỉ đúng tài khoản Windows này mở được.
pub fn crypt(d: &mut [u8], open: bool) -> Option<Vec<u8>> { unsafe {
    let (i, mut o, z) = (BLOB { len: d.len() as u32, p: d.as_mut_ptr() }, BLOB { len: 0, p: null_mut() }, null_mut());
    if if open { CryptUnprotectData(&i, z, z, z, z, 1, &mut o) } else { CryptProtectData(&i, null(), z, z, z, 1, &mut o) } == 0 { return None }
    let r = std::slice::from_raw_parts(o.p, o.len as usize).to_vec();
    LocalFree(o.p as H);
    Some(r)
} }
/// Giờ máy lệch giờ UTC bao nhiêu mili giây ở thời điểm này.
pub fn offset(ms: i64) -> i64 { unsafe {
    let (f, mut u, mut l, mut g) = (((ms + 11_644_473_600_000) * 10_000) as u64, SYSTEMTIME::default(), SYSTEMTIME::default(), 0u64);
    if FileTimeToSystemTime(&f, &mut u) == 0 || SystemTimeToTzSpecificLocalTime(null_mut(), &u, &mut l) == 0 || SystemTimeToFileTime(&l, &mut g) == 0 { return 0 }
    (g as i64 - f as i64) / 10_000
} }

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
/// Nơi hay có công cụ dòng lệnh mà PATH của app thiếu.
pub fn tool_dirs() -> Vec<PathBuf> { [".local\\bin", "AppData\\Roaming\\npm", "AppData\\Local\\Microsoft\\WinGet\\Links", ".bun\\bin", "AppData\\Local\\pnpm", "scoop\\shims", "AppData\\Local\\Volta\\bin"].iter().map(|d| home().join(d)).collect() }
/// Chạy được thật không. Python giả của Microsoft Store chỉ mở cửa hàng nên phải bỏ qua.
pub fn real(p: &Path) -> bool { p.is_file() && !(p.to_string_lossy().contains("WindowsApps") && p.file_stem().is_some_and(|s| s.to_string_lossy().starts_with("py"))) }
/// Chữ không phải UTF-8 thì theo bảng mã của máy.
pub fn console_text(b: &[u8]) -> String { unsafe {
    let (cp, len) = (GetOEMCP(), b.len() as i32);
    let mut w = vec![0u16; MultiByteToWideChar(cp, 0, b.as_ptr(), len, null_mut(), 0).max(0) as usize];
    MultiByteToWideChar(cp, 0, b.as_ptr(), len, w.as_mut_ptr(), w.len() as i32);
    String::from_utf16_lossy(&w)
} }
/// Một đoạn PowerShell 5.1.
pub fn shell(code: &str) -> Command {
    let code = format!("$ProgressPreference='SilentlyContinue';[Console]::OutputEncoding=[Text.Encoding]::UTF8;$OutputEncoding=[Text.Encoding]::UTF8\n{code}\nif($LASTEXITCODE){{exit $LASTEXITCODE}}");
    let mut c = quiet(&system("WindowsPowerShell\\v1.0\\powershell.exe"));
    c.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-OutputFormat", "Text", "-EncodedCommand", &b64(&code.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>())]);
    c
}
/// Chạy lệnh rồi in `tag` và thư mục đang đứng, giữ nguyên mã thoát.
pub fn then_where(cmd: &str, tag: &str) -> String { format!("{cmd}\n$__c=$LASTEXITCODE; Write-Output \"{tag}$((Get-Location).ProviderPath)\"; $global:LASTEXITCODE=$__c") }
/// Chạy cổng nền ẩn khi đăng nhập Windows.
pub fn autostart(on: bool) -> bool {
    let run = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    let e = std::env::current_exe().unwrap_or_default().display().to_string();
    let c = format!("powershell -NoProfile -WindowStyle Hidden -Command \"Start-Process -WindowStyle Hidden '{}' 'gateway','run'\"", q(&e));
    let a: &[&str] = if on { &["add", run, "/v", "HermesGateway", "/d", &c, "/f"] } else { &["delete", run, "/v", "HermesGateway", "/f"] };
    Command::new("reg").args(a).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

/// Nơi hãng tự đặt CLI, và chỗ của nó bên trong phần mở rộng VS Code.
pub fn cli_places(name: &str) -> (Vec<PathBuf>, &'static str) {
    if name == "codex" { (under(&var("LOCALAPPDATA").join("OpenAI\\Codex\\bin"), "").into_iter().map(|d| d.join("codex.exe")).collect(), "bin\\windows-x86_64\\codex.exe") } else { (vec![], "resources\\native-binary\\claude.exe") }
}
/// Bản đi kèm app Claude trên máy.
pub fn cli_in_apps(name: &str) -> Vec<PathBuf> {
    if name != "claude" { return vec![] }
    let mut homes = vec![var("APPDATA")];
    homes.extend(under(&var("LOCALAPPDATA").join("Packages"), "Claude_").into_iter().map(|p| p.join("LocalCache\\Roaming")));
    homes.into_iter().flat_map(|h| under(&h.join("Claude\\claude-code"), "")).map(|d| d.join("claude.exe")).collect()
}
pub fn browsers() -> Vec<PathBuf> { let (x, p) = (var("ProgramFiles(x86)"), var("ProgramFiles")); vec![x.join("Microsoft\\Edge\\Application\\msedge.exe"), p.join("Microsoft\\Edge\\Application\\msedge.exe"), p.join("Google\\Chrome\\Application\\chrome.exe"), var("LOCALAPPDATA").join("Google\\Chrome\\Application\\chrome.exe")] }

// ---- Màn hình, tiếng, bộ nhớ tạm ----
fn q(s: &str) -> String { s.replace('\'', "''") }
fn run(code: &str, secs: u64) -> Result<String, String> { proc::shell(code, &std::env::temp_dir(), secs, &|| false).and_then(|(c, o)| if c == 0 { Ok(o) } else { Err(o) }) }
/// Thu nhỏ một ảnh, hoặc chụp màn hình khi `from` rỗng, thành JPEG ở `to`; trả về cỡ ảnh.
pub fn shrink(from: &str, max: u32, to: &Path) -> Result<(u32, u32), String> {
    let load = if from.is_empty() { "$b=[Windows.Forms.Screen]::PrimaryScreen.Bounds;$i=New-Object Drawing.Bitmap $b.Width,$b.Height;$g=[Drawing.Graphics]::FromImage($i);$g.CopyFromScreen($b.Location,[Drawing.Point]::Empty,$b.Size)".to_string() } else { format!("$i=[Drawing.Image]::FromFile('{}')", q(from)) };
    let s = run(&format!("Add-Type -AssemblyName System.Drawing,System.Windows.Forms;{load};$k=[Math]::Min(1,{max}/[Math]::Max($i.Width,$i.Height));$w=[int]($i.Width*$k);$h=[int]($i.Height*$k);$o=New-Object Drawing.Bitmap $i,$w,$h;$o.Save('{}',[Drawing.Imaging.ImageFormat]::Jpeg);\"$w $h\"", q(&to.display().to_string())), 40)?;
    let mut n = s.split_whitespace().filter_map(|x| x.parse().ok());
    Ok((n.next().ok_or(s.clone())?, n.next().ok_or(s.clone())?))
}
pub fn say_to_file(text: &str, to: &Path) -> Result<(), String> { run(&format!("Add-Type -AssemblyName System.Speech;$s=New-Object System.Speech.Synthesis.SpeechSynthesizer;$s.SetOutputToWaveFile('{}');$s.Speak([Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('{}')));$s.Dispose()", q(&to.display().to_string()), b64(text.as_bytes())), 120).map(|_| ()) }
pub fn paste_image(to: &Path) -> Result<(), String> { run(&format!("Add-Type -AssemblyName System.Windows.Forms,System.Drawing;$i=[Windows.Forms.Clipboard]::GetImage();if($i){{$i.Save('{}')}}", q(&to.display().to_string())), 20).map(|_| ()) }
pub fn copy_text(t: &str) -> Result<(), String> { run(&format!("Set-Clipboard -Value ([Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('{}')))", b64(t.as_bytes())), 20).map(|_| ()) }

#[repr(C)] #[derive(Clone, Copy)] struct INPUT { kind: u32, _p: u32, d: [u32; 8] }
#[link(name = "user32")] extern "system" { fn SendInput(n: u32, i: *const INPUT, cb: i32) -> u32; }
fn mouse(x: i32, y: i32, data: i32, flags: u32) { let i = INPUT { kind: 0, _p: 0, d: [x as u32, y as u32, data as u32, flags, 0, 0, 0, 0] }; unsafe { SendInput(1, &i, 40) }; }
fn press(vk: u16, ch: u16, flags: u32) { let i = INPUT { kind: 1, _p: 0, d: [vk as u32 | (ch as u32) << 16, flags, 0, 0, 0, 0, 0, 0] }; unsafe { SendInput(1, &i, 40) }; }
/// Đưa chuột tới điểm (`x`, `y`), tính bằng phần của màn hình từ 0 tới 1, rồi bấm hoặc cuộn.
pub fn point(x: f64, y: f64, what: Hit) -> Result<(), String> {
    mouse((x * 65535.0) as i32, (y * 65535.0) as i32, 0, 0x8001);
    std::thread::sleep(Duration::from_millis(60));
    let hit = |a: u32, b: u32| { mouse(0, 0, 0, a); mouse(0, 0, 0, b) };
    match what { Hit::Click => hit(2, 4), Hit::Double => { hit(2, 4); hit(2, 4) } Hit::Right => hit(8, 16), Hit::Scroll(up) => mouse(0, 0, if up { 480 } else { -480 }, 0x800), Hit::Move => {} }
    Ok(())
}
pub fn type_text(s: &str) -> Result<(), String> { for c in s.encode_utf16() { if c == 10 { press(13, 0, 0); press(13, 0, 2) } else { press(0, c, 4); press(0, c, 6) } } Ok(()) }
/// Bấm cùng lúc các phím theo tên, ví dụ ctrl, shift, s.
pub fn press_keys(k: &[&str]) -> Result<(), String> {
    let k: Vec<u16> = k.iter().map(|k| Some(match *k { "ctrl" => 17, "alt" => 18, "shift" => 16, "win" => 91, "enter" => 13, "tab" => 9, "esc" | "escape" => 27, "space" => 32, "backspace" => 8, "delete" => 46, "home" => 36, "end" => 35, "up" => 38, "down" => 40, "left" => 37, "right" => 39, "pageup" => 33, "pagedown" => 34, k if k.len() == 1 && k.as_bytes()[0].is_ascii_alphanumeric() => k.as_bytes()[0].to_ascii_uppercase() as u16, k if k.starts_with('f') => 111 + k[1..].parse::<u16>().ok().filter(|n| (1..=12).contains(n))?, _ => return None })).collect::<Option<_>>().ok_or("Unknown key")?;
    for v in &k { press(*v, 0, 0) }
    for v in k.iter().rev() { press(*v, 0, 2) }
    Ok(())
}

// ---- Ống cho mã Python ----
/// Ống có tên, từ chối máy khác. Luôn mở sẵn ống kế tiếp để lần gọi sau có chỗ nối.
pub struct Line { name: String, next: Option<fs::File> }
impl Line {
    pub fn open(id: &str) -> Result<(String, Line), String> { let name = format!(r"\\.\pipe\hermes-{id}"); let next = Some(pipe(&name)?); Ok((name.clone(), Line { name, next })) }
    /// Chờ một lần gọi.
    pub fn next(&mut self) -> Option<fs::File> {
        let c = self.next.take()?;
        unsafe { ConnectNamedPipe(c.as_raw_handle() as _, null_mut()); }
        self.next = pipe(&self.name).ok();
        Some(c)
    }
    pub fn poke(name: &str) { let _ = fs::File::open(name); }
}
fn pipe(name: &str) -> Result<fs::File, String> {
    let h = unsafe { CreateNamedPipeW(wide(name).as_ptr(), 3, 8, 255, 65536, 65536, 0, null_mut()) };
    if h as isize == -1 { return Err(std::io::Error::last_os_error().to_string()) }
    Ok(unsafe { fs::File::from_raw_handle(h as _) })
}
/// Đợi bên kia đọc hết.
pub fn flush(f: &fs::File) -> std::io::Result<()> { f.sync_all() }
pub const PY_CALL: &str = r#"import json, os, time
def _open(name):
    for i in range(500):
        try: return open(name, "r+b", buffering=0)
        except OSError:
            if i == 499: raise
            time.sleep(0.02)
"#;
#[cfg(test)]
mod tests { use super::*;
    #[test] fn local_time() { let o = offset(crate::util::now()); assert!(o.abs() <= 14 * 3_600_000 && o % 900_000 == 0, "{o}") }
}
