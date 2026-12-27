//! Plugin Poster: tải về khi bật, và chỉ cho AI biết công cụ của nó. Mọi cách tìm mẫu, tải mẫu, thiết kế nằm trong plugin (`bin\poster.exe` và skill), không nằm ở đây.
//! Ở đây chỉ còn phiên `photocraft-cli serve` cho bảng sửa ảnh; nó chỉ đọc và ghi được trong thư mục `Pictures\Galoa`.
use crate::{ear::{download, gunzip, sha256}, json::{parse, V}, obj};
use std::{env, fs, io::{BufRead, BufReader, Write}, os::windows::process::CommandExt, path::{Path, PathBuf}, sync::atomic::{AtomicBool, Ordering::SeqCst}, process::{Child, ChildStdin, ChildStdout, Command, Stdio}};

/// Plugin ở github.com/theblacknull/poster. Chương trình ghim đúng một bản và so mã băm; skill và kho mẫu thì plugin tự lấy bản mới nhất.
const FROM: &str = "https://raw.githubusercontent.com/theblacknull/poster/";
const PIN: &str = "5b1d7dd74d7e21f90e9ae42905066601752f45d0";
const EXE: (u64, &str) = (48007862, "739de207e7809e59e3d85e244a6ee94ed337923d74ae2055ba3c688ca2008022");
const TOOL: (u64, &str) = (1720320, "b6bf17917dbf0814d8cc4bdbb94bf00008332214611983c8040487a91beb564d");
const DLL: (u64, &str) = (124544, "d5e4d9a3e835fa679450145d6a7d94e36573a509317111904d9b3712c30d9066");
pub fn base() -> PathBuf { crate::config::dir().join("plugin").join("poster") }
/// Chương trình làm ảnh của plugin; None là chưa tải.
pub fn cli() -> Option<PathBuf> { tool()?; Some(base().join("bin").join("photocraft-cli.exe")).filter(|p| p.is_file()) }
/// Công cụ của plugin; bản cũ hơn bản app này cần thì coi như chưa có.
fn tool() -> Option<PathBuf> { Some(base().join("bin").join("poster.exe")).filter(|p| p.is_file() && fs::read_to_string(base().join("bin").join("ban.txt")).is_ok_and(|v| v == PIN)) }
/// Tải plugin về. Chương trình ghi sau cùng nên có nó là đã đủ.
pub fn fetch(stop: &AtomicBool, say: &dyn Fn(u32)) -> Result<(), String> {
    let bin = base().join("bin");
    let e = |_| "Chưa tải được plugin làm ảnh. Kiểm tra mạng, lần chat sau sẽ tải tiếp.".to_string();
    fs::create_dir_all(&bin).map_err(|x| x.to_string())?;
    if cli().is_some() { return Ok(()) }
    let get = |f: &str, (size, hash): (u64, &str)| -> Result<Vec<u8>, String> {
        let part = bin.join(format!("{f}.part"));
        download(&format!("{FROM}{PIN}/bin/{f}"), &part, size, stop, &|n| if size == EXE.0 { say((n * 100 / size) as u32) }).map_err(e)?;
        if stop.load(SeqCst) { return Err(String::new()) }
        let b = fs::read(&part).map_err(|x| x.to_string())?;
        let _ = fs::remove_file(part);
        if sha256(&b) == hash { Ok(b) } else { Err(e(String::new())) }
    };
    let dll = bin.join("vcruntime140.dll");
    if !dll.is_file() { fs::write(dll, get("vcruntime140.dll", DLL)?).map_err(|x| x.to_string())? }
    let big = bin.join("photocraft-cli.exe");
    if !big.is_file() {
        let exe = gunzip(&get("photocraft-cli.exe.gz", EXE)?).ok_or_else(|| e(String::new()))?;
        let tmp = bin.join("photocraft-cli.tmp");
        fs::write(&tmp, exe).and_then(|_| fs::rename(tmp, big)).map_err(|x| x.to_string())?;
    }
    let (new, to) = (bin.join("poster.tmp"), bin.join("poster.exe"));
    fs::write(&new, get("poster.exe", TOOL)?).map_err(|x| x.to_string())?;
    // Skill và mục lục đi cùng công cụ: bỏ bản cũ để công cụ mới lấy lại.
    for f in ["skills/poster/SKILL.md", "tu-lieu/index.json"] { let _ = fs::remove_file(base().join(f)); }
    // Bản cũ có thể đang chạy: đổi tên nó đi rồi mới đặt bản mới vào.
    let _ = fs::rename(&to, bin.join("poster.old"));
    fs::rename(new, to).map_err(|x| x.to_string())?;
    // Ghi mã phiên bản sau cùng: thiếu dòng này thì lần sau tải lại.
    fs::write(bin.join("ban.txt"), PIN).map_err(|x| x.to_string())
}
/// Nơi cất ảnh làm ra.
/// Chép ảnh người dùng gửi vào thư mục ảnh của plugin; trùng tên mà khác ảnh thì thêm số.
pub fn bring(f: &str) -> Option<String> {
    let (p, d) = (std::path::Path::new(f), home());
    if p.parent() == Some(&d) { return Some(f.into()) }
    fs::create_dir_all(&d).ok()?;
    let b = fs::read(p).ok()?;
    let (stem, ext) = (p.file_stem()?.to_string_lossy(), p.extension()?.to_string_lossy());
    for i in 1.. {
        let to = d.join(if i == 1 { format!("{stem}.{ext}") } else { format!("{stem}-{i}.{ext}") });
        if !to.exists() { fs::write(&to, &b).ok()?; return Some(to.display().to_string()) }
        if fs::read(&to).is_ok_and(|x| x == b) { return Some(to.display().to_string()) }
    }
    None
}
pub fn home() -> PathBuf { crate::install::pictures().unwrap_or_else(env::temp_dir).join("Galoa") }
/// Tham số cho Claude biết các công cụ; rỗng khi tắt hoặc chưa tải plugin.
pub fn args(on: bool) -> Vec<String> {
    if !on { return vec![] }
    let (Some(_), Some(me)) = (cli(), tool()) else { return vec![] };
    let c = obj! { "mcpServers" => obj! { "anh" => obj! { "command" => me.to_string_lossy().into_owned() } } };
    vec!["--mcp-config".into(), c.dump(), "--allowedTools".into(), "mcp__anh".into()]
}

pub struct Craft { child: Child, stdin: ChildStdin, out: BufReader<ChildStdout>, n: i32 }
impl Drop for Craft { fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); } }
impl Craft {
    pub fn start() -> Result<Craft, String> {
        let dir = home();
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut child = Command::new(cli().ok_or("PhotoCraft is not installed")?).arg("serve").arg("--automation-read-root").arg(&dir).arg("--automation-write-root").arg(&dir)
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(0x0800_0000).spawn().map_err(|e| e.to_string())?;
        let (stdin, out) = (child.stdin.take().ok_or("stdin")?, BufReader::new(child.stdout.take().ok_or("stdout")?));
        Ok(Craft { child, stdin, out, n: 0 })
    }
    /// Đóng ảnh cũ, mở ảnh `name` trong thư mục ảnh.
    pub fn open(&mut self, name: &str) -> Result<(), String> { while self.call("doc.close", obj! {}).is_ok() {} self.call("doc.open", obj! { "path" => name }).map(|_| ()) }
    /// Hình của ảnh đang mở. Đi qua một tệp BMP tạm nên không cần giải nén; tên bắt đầu bằng ~$ thì OneDrive bỏ qua.
    pub fn picture(&mut self) -> Result<Pic, String> {
        let n = format!("~$galoa-{}.bmp", self.child.id());
        let p = home().join(&n);
        self.call("doc.save", obj! { "path" => n })?;
        let b = fs::read(&p).map_err(|e| e.to_string())?;
        let _ = fs::remove_file(p);
        bmp(&b).ok_or("bad picture".into())
    }
    pub fn call(&mut self, method: &str, params: V) -> Result<V, String> {
        self.n += 1;
        writeln!(self.stdin, "{}", obj! { "id" => self.n, "method" => method, "params" => params }.dump()).and_then(|_| self.stdin.flush()).map_err(|e| e.to_string())?;
        let mut l = String::new();
        self.out.read_line(&mut l).map_err(|e| e.to_string())?;
        let v = parse(&l).ok_or("PhotoCraft stopped")?;
        if v.b("ok") { Ok(v.get("result").clone()) } else { let e = v.get("error"); Err(if e.str().is_empty() { e.dump() } else { e.str().into() }) }
    }
}
/// Dòng đầu của kết quả `execute`; khung chat đọc nó để biết ảnh nằm đâu.
pub const SAVED: &str = "SAVED ";
/// Tên ảnh từ một đường dẫn, bỏ thư mục và đuôi.
pub fn tidy(f: &str) -> String { Path::new(f).file_stem().unwrap_or_default().to_string_lossy().into_owned() }
/// Điểm ảnh BGRA.
#[derive(Debug, PartialEq)] pub struct Pic { pub px: Vec<u32>, pub w: u32, pub h: u32 }
impl Pic {
    /// Thu về cạnh dài nhất `most` bằng cách lấy trung bình từng ô.
    pub fn shrink(self, most: u32) -> Pic {
        let k = self.w.max(self.h) as f32 / most as f32;
        if k <= 1.0 { return self }
        let (w, h) = (((self.w as f32 / k) as u32).max(1), ((self.h as f32 / k) as u32).max(1));
        let at = |i: u32, n: u32, all: u32| (i as u64 * all as u64 / n as u64) as u32;
        let mut px = Vec::with_capacity((w * h) as usize);
        for y in 0..h { for x in 0..w {
            let (mut s, mut c) = ([0u32; 3], 0);
            for sy in at(y, h, self.h)..at(y + 1, h, self.h) { for sx in at(x, w, self.w)..at(x + 1, w, self.w) { let v = self.px[(sy * self.w + sx) as usize]; for i in 0..3 { s[i] += v >> (i * 8) & 255 } c += 1 } }
            px.push(0xff00_0000 | s[2] / c << 16 | s[1] / c << 8 | s[0] / c);
        } }
        Pic { px, w, h }
    }
}
/// Đọc BMP không nén 24 hoặc 32 bit.
fn bmp(b: &[u8]) -> Option<Pic> {
    let n = |i: usize| b.get(i..i + 4).map(|x| i32::from_le_bytes(x.try_into().unwrap()));
    if !b.starts_with(b"BM") { return None }
    let (at, w, h, bits) = (n(10)? as usize, n(18)?, n(22)?, n(26)? as u32 >> 16);
    if !(1..=30000).contains(&w) || h == 0 || h.unsigned_abs() > 30000 || !matches!(bits, 24 | 32) { return None }
    let (w, k, up) = (w as usize, bits as usize / 8, h > 0);
    let (h, row) = (h.unsigned_abs() as usize, (w * k + 3) / 4 * 4);
    if b.len() < at + row * h { return None }
    let mut o = Vec::with_capacity(w * h);
    for y in 0..h {
        let r = &b[at + row * if up { h - 1 - y } else { y }..][..w * k];
        o.extend(r.chunks_exact(k).map(|p| {
            // Chỗ trong suốt thì hiện trên nền xám đậm.
            let a = if k == 4 { p[3] as u32 } else { 255 };
            let m = |c: u8| (c as u32 * a + 0x30 * (255 - a)) / 255;
            0xff00_0000 | m(p[2]) << 16 | m(p[1]) << 8 | m(p[0])
        }));
    }
    Some(Pic { px: o, w: w as u32, h: h as u32 })
}

#[cfg(test)]
mod tests { use super::*;
    #[test] fn reads_bmp() {
        let mut b = b"BM".to_vec();
        for x in [70u32, 0, 54, 40, 2, 2, 24 << 16 | 1, 0, 16, 0, 0, 0, 0] { b.extend(x.to_le_bytes()) }
        b.extend([1, 2, 3, 4, 5, 6, 0, 0, 7, 8, 9, 10, 11, 12, 0, 0]);
        let p = bmp(&b).unwrap();
        assert_eq!((&p.px[..], p.w, p.h), (&[0xff090807, 0xff0c0b0a, 0xff030201, 0xff060504][..], 2, 2));
        assert_eq!(p.shrink(1).px, [0xff070605]);
        assert_eq!(bmp(&b[..60]), None);
    }
}
