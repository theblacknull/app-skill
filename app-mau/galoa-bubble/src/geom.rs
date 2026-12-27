//! Khung, phông, màu, nét SVG và các biểu tượng.
#[repr(C)] #[derive(Clone, Copy, Default, PartialEq, Debug)] pub struct R { pub x: f32, pub y: f32, pub r: f32, pub b: f32 }
pub fn rc(x: f32, y: f32, w: f32, h: f32) -> R { R { x, y, r: x + w, b: y + h } }
impl R {
    pub fn has(&self, p: (f32, f32)) -> bool { p.0 >= self.x && p.0 < self.r && p.1 >= self.y && p.1 < self.b }
    pub fn w(&self) -> f32 { self.r - self.x }
    pub fn h(&self) -> f32 { self.b - self.y }
    pub fn pad(&self, n: f32) -> R { R { x: self.x + n, y: self.y + n, r: self.r - n, b: self.b - n } }
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)] pub struct Font { pub size: u16, pub face: u8 } // face: 0 chữ, 1 chữ hơi đậm, 2 chữ G trên quả cầu
pub fn text(size: u16) -> Font { Font { size, face: 0 } }
pub fn med(size: u16) -> Font { Font { size, face: 1 } }

/// Bốn bộ giao diện. Mã vẽ luôn dùng màu của bộ đầu (cột đầu); bộ khác thì đổi sang cột của nó ngay trước khi vẽ.
const TINTS: [[u32; 4]; 19] = [
    // aurora, ember, mono, snow
    [0x0e0e0e, 0x1a1210, 0x1c2026, 0xffffff], // nền khung
    [0x282828, 0x33241f, 0x303640, 0xf0f1f4], // thẻ, ô nhập
    [0x1b1b1b, 0x241915, 0x242931, 0xffffff], // ô trong thẻ
    [0x323232, 0x4a332b, 0x3f4753, 0xdcdfe5], // viền
    [0x3a3a3a, 0x4a332a, 0x434b58, 0xe2e4e9], // chuột ở trên
    [0xffffff, 0xfff3ea, 0xf3f6fa, 0x1c1d21], // chữ
    [0xa6a6a6, 0xc2a497, 0xa5afbd, 0x6b7078], // chữ phụ
    [0x121212, 0x23130d, 0x161a20, 0xffffff], // chữ trên nút sáng
    [0xff5667, 0xff6b5e, 0xff6472, 0xd92d43],
    [0x1f1f1f, 0x2a1d18, 0x272d35, 0xf0f1f4], // tin của bot
    [0x3d3d3d, 0x7a3b2a, 0x46505f, 0xd9e6ff], // tin của mình
    [0x7a7a7a, 0x9a7b6e, 0x7f8a99, 0x8b9099],
    [0x8a8a8a, 0xa08477, 0x8791a0, 0x9a9fa8],
    [0xe1e1e1, 0xe8d6ca, 0xd5dbe4, 0x3b3d44],
    [0x6a6a6a, 0x7d6054, 0x6b7584, 0xb4b8c0],
    [0x454545, 0x5b4036, 0x515b69, 0xd3d6dd],
    [0x4e4e4e, 0x5f443a, 0x576170, 0xc6cad2], // công tắc tắt
    [0x505050, 0x5f443a, 0x576170, 0xc6cad2],
    [0x33181c, 0x4a1d18, 0x40242c, 0xfde7ea],
];
static THEME: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
pub fn theme() -> usize { THEME.load(std::sync::atomic::Ordering::Relaxed) }
pub fn set_theme(i: usize) { THEME.store(i, std::sync::atomic::Ordering::Relaxed) }
/// Màu `c` trong bộ giao diện `i`; phần độ trong giữ nguyên.
pub fn tint(c: u32, i: usize) -> u32 { TINTS.iter().find(|t| t[0] == c & 0xff_ffff).map_or(c, |t| c & 0xff00_0000 | t[i]) }

/// 0xRRGGBB, hoặc 0xAARRGGBB nếu cần trong suốt.
pub fn rgba(c: u32) -> [f32; 4] { let a = c >> 24; [(c >> 16 & 255) as f32 / 255.0, (c >> 8 & 255) as f32 / 255.0, (c & 255) as f32 / 255.0, if a == 0 { 1.0 } else { a as f32 / 255.0 }] }
const ICONS: &str = "plus|M5 12h14M12 5v14
up|M5 12l7-7 7 7M12 19V5
x|M18 6 6 18M6 6l12 12
check|M20 6 9 17l-5-5
down|M6 9l6 6 6-6
mic|M12 19v3M19 10v2a7 7 0 0 1-14 0v-2M9 5a3 3 0 0 1 6 0v7a3 3 0 0 1-6 0z
left|M15 18l-6-6 6-6
right|M9 18l6-6-6-6
audio|M2 10v3M6 6v11M10 3v18M14 8v7M18 5v13M22 10v3
minus|M5 12h14
undo|M9 14 4 9l5-5M4 9h10.5a5.5 5.5 0 0 1 0 11H11
out|M15 3h6v6M10 14 21 3M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6
trash|M3 6h18M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2M10 11v6M14 11v6
save|M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4M7 10l5 5 5-5M12 15V3
type|M4 7V4h16v3M9 20h6M12 4v16
copy|M10 8h10a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H10a2 2 0 0 1-2-2V10a2 2 0 0 1 2-2zM4 16a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h10a2 2 0 0 1 2 2
front|M12 2 2 7l10 5 10-5-10-5zM2 12l10 5 10-5M2 17l10 5 10-5
image|M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2zM7 9a2 2 0 1 0 4 0a2 2 0 1 0-4 0M21 15l-3.1-3.1a2 2 0 0 0-2.8 0L6 21
history|M3 12a9 9 0 1 0 9 -9a9.75 9.75 0 0 0 -6.74 2.74L3 8M3 3v5h5M12 7v5l4 2
file|M15 2H6a2 2 0 0 0 -2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2 -2V7zM14 2v4a2 2 0 0 0 2 2h4
gear|M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2zM9 12a3 3 0 1 0 6 0a3 3 0 1 0-6 0";
/// Nét SVG (khung 24x24) của một biểu tượng.
pub fn icon_path(name: &str) -> &'static str { ICONS.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix('|')).unwrap_or("") }
/// Các lệnh của một đường SVG, đã đổi hết sang toạ độ tuyệt đối.
#[derive(Debug, PartialEq)] pub enum Cmd { Move(f32, f32), Line(f32, f32), Curve([f32; 6]), Arc([f32; 7]), Close }
pub fn svg(d: &str) -> Vec<Cmd> {
    let b = d.as_bytes();
    let (mut i, mut c, mut p, mut home, mut o) = (0, b' ', (0f32, 0f32), (0f32, 0f32), vec![]);
    loop {
        while i < b.len() && matches!(b[i], b' ' | b',' | b'\n') { i += 1 }
        if i >= b.len() { return o }
        if b[i].is_ascii_alphabetic() { c = b[i]; i += 1; if c | 32 == b'z' { o.push(Cmd::Close); p = home; continue } }
        let need = match c | 32 { b'm' | b'l' => 2, b'h' | b'v' => 1, b'c' => 6, b'a' => 7, _ => return o };
        let mut n = [0f32; 7];
        for v in &mut n[..need] {
            while i < b.len() && matches!(b[i], b' ' | b',' | b'\n') { i += 1 }
            let (s, mut dot) = (i, false);
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'-' && i == s || b[i] == b'.' && !dot) { dot |= b[i] == b'.'; i += 1 }
            let Ok(x) = d[s..i].parse() else { return o };
            *v = x;
        }
        let q = if c.is_ascii_lowercase() { p } else { (0.0, 0.0) };
        match c | 32 {
            b'm' => { p = (n[0] + q.0, n[1] + q.1); home = p; o.push(Cmd::Move(p.0, p.1)); c = if c == b'm' { b'l' } else { b'L' } }
            b'l' => { p = (n[0] + q.0, n[1] + q.1); o.push(Cmd::Line(p.0, p.1)) }
            b'h' => { p.0 = n[0] + q.0; o.push(Cmd::Line(p.0, p.1)) }
            b'v' => { p.1 = n[0] + q.1; o.push(Cmd::Line(p.0, p.1)) }
            b'c' => { p = (n[4] + q.0, n[5] + q.1); o.push(Cmd::Curve([n[0] + q.0, n[1] + q.1, n[2] + q.0, n[3] + q.1, p.0, p.1])) }
            _ => { p = (n[5] + q.0, n[6] + q.1); o.push(Cmd::Arc([n[0], n[1], n[2], n[3], n[4], p.0, p.1])) }
        }
    }
}
