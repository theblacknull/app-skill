//! Khung, cỡ chữ, nét SVG và các biểu tượng.
#[repr(C)] #[derive(Clone, Copy, Default, PartialEq, Debug)] pub struct R { pub x: f32, pub y: f32, pub r: f32, pub b: f32 }
pub fn rc(x: f32, y: f32, w: f32, h: f32) -> R { R { x, y, r: x + w, b: y + h } }
impl R {
    pub fn has(&self, p: (f32, f32)) -> bool { p.0 >= self.x && p.0 < self.r && p.1 >= self.y && p.1 < self.b }
    pub fn w(&self) -> f32 { self.r - self.x }
    pub fn h(&self) -> f32 { self.b - self.y }
    pub fn pad(&self, n: f32) -> R { R { x: self.x + n, y: self.y + n, r: self.r - n, b: self.b - n } }
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)] pub struct Font { pub size: u16, pub face: u8 } // face: 0 thường, 1 đậm vừa
pub fn text(size: u16) -> Font { Font { size, face: 0 } }
pub fn med(size: u16) -> Font { Font { size, face: 1 } }

const ICONS: &str = "plus|M5 12h14M12 5v14
up|M5 12l7-7 7 7M12 19V5
x|M18 6 6 18M6 6l12 12
check|M20 6 9 17l-5-5
down|M6 9l6 6 6-6
pick|M8 15l4 4 4-4M8 9l4-4 4 4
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
/// Đổi đường SVG thành các đoạn thẳng.
pub fn lines(d: &[Cmd]) -> Vec<((f32, f32), (f32, f32))> {
    let (mut o, mut p, mut home) = (vec![], (0f32, 0f32), (0f32, 0f32));
    for c in d {
        match *c {
            Cmd::Move(x, y) => { p = (x, y); home = p }
            Cmd::Line(x, y) => { o.push((p, (x, y))); p = (x, y) }
            Cmd::Close => { o.push((p, home)); p = home }
            Cmd::Curve(v) => { let a = p; for i in 1..=12 { let t = i as f32 / 12.0; let u = 1.0 - t; let k = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t]; let q = (k[0] * a.0 + k[1] * v[0] + k[2] * v[2] + k[3] * v[4], k[0] * a.1 + k[1] * v[1] + k[2] * v[3] + k[3] * v[5]); o.push((p, q)); p = q } }
            Cmd::Arc([rx, ry, turn, large, sweep, x, y]) => {
                // Tìm tâm cung theo cách trong chuẩn SVG, rồi chia theo góc.
                let (sin, cos) = turn.to_radians().sin_cos();
                let (mx, my) = ((p.0 - x) * 0.5, (p.1 - y) * 0.5);
                let (a, b) = (cos * mx + sin * my, cos * my - sin * mx);
                let grow = ((a / rx).powi(2) + (b / ry).powi(2)).sqrt().max(1.0);
                let (rx, ry) = (rx.abs() * grow, ry.abs() * grow);
                let low = (rx * b).powi(2) + (ry * a).powi(2);
                if low == 0.0 || !low.is_finite() { o.push((p, (x, y))); p = (x, y); continue }
                let k = (((rx * ry).powi(2) - low) / low).max(0.0).sqrt() * if (large != 0.0) == (sweep != 0.0) { -1.0 } else { 1.0 };
                let (u, v) = (k * rx * b / ry, -k * ry * a / rx);
                let (cx, cy) = (cos * u - sin * v + (p.0 + x) * 0.5, sin * u + cos * v + (p.1 + y) * 0.5);
                let from = ((b - v) / ry).atan2((a - u) / rx);
                let mut by = ((-b - v) / ry).atan2((-a - u) / rx) - from;
                let full = std::f32::consts::TAU;
                if sweep != 0.0 && by < 0.0 { by += full } else if sweep == 0.0 && by > 0.0 { by -= full }
                let n = (by.abs() * 5.0).ceil().max(1.0) as i32;
                for i in 1..=n { let (s, c) = (from + by * i as f32 / n as f32).sin_cos(); let q = if i == n { (x, y) } else { (cx + cos * rx * c - sin * ry * s, cy + sin * rx * c + cos * ry * s) }; o.push((p, q)); p = q }
            }
        }
    }
    o
}
#[cfg(test)]
mod tests { use super::*;
    #[test] fn arcs_are_round() { for d in ["M2 12a10 10 0 1 0 20 0a10 10 0 1 0-20 0", "M12 2a10 10 0 0 1 0 20"] { let l = lines(&svg(d)); assert!(l.len() > 12 && l.iter().all(|e| ((e.1.0 - 12.0).hypot(e.1.1 - 12.0) - 10.0).abs() < 0.01), "{d}") } }
    #[test] fn reads_svg() { assert_eq!(svg("M1 2h3v-1l1 1z"), [Cmd::Move(1.0, 2.0), Cmd::Line(4.0, 2.0), Cmd::Line(4.0, 1.0), Cmd::Line(5.0, 2.0), Cmd::Close]) }
    #[test] fn icons_are_whole() { for l in ICONS.lines() { let n = l.split('|').next().unwrap(); assert!(svg(icon_path(n)).len() > 1, "{n}") } }
}
