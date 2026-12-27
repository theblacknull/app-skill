//! Đọc phông TTF/TTC, biến nét chữ thành khuôn độ phủ và dàn dòng. Phông lấy của máy, ánh xạ vào bộ nhớ nên gần như không tốn RAM.
use super::geom::*;
use crate::os;
use std::collections::HashMap;

const MOST: usize = 3000; // số khuôn chữ giữ lại
type Pt = (f32, f32);

struct Face { d: &'static [u8], cmap: usize, wide: bool, loca: usize, long: bool, glyf: usize, hmtx: usize, metrics: usize, count: usize, em: f32, up: f32, down: f32 }
fn u8_(d: &[u8], i: usize) -> Option<u8> { d.get(i).copied() }
fn u16_(d: &[u8], i: usize) -> Option<usize> { Some(u16::from_be_bytes(d.get(i..i + 2)?.try_into().ok()?) as usize) }
fn i16_(d: &[u8], i: usize) -> Option<f32> { Some(i16::from_be_bytes(d.get(i..i + 2)?.try_into().ok()?) as f32) }
fn u32_(d: &[u8], i: usize) -> Option<usize> { Some(u32::from_be_bytes(d.get(i..i + 4)?.try_into().ok()?) as usize) }
impl Face {
    fn new(d: &'static [u8]) -> Option<Face> {
        let at = if d.get(..4)? == b"ttcf" { u32_(d, 12)? } else { 0 };
        let table = |n: &[u8]| (0..u16_(d, at + 4)?).map(|i| at + 12 + i * 16).find(|&e| d.get(e..e + 4) == Some(n)).and_then(|e| u32_(d, e + 8));
        let (head, hhea, maxp, map) = (table(b"head")?, table(b"hhea")?, table(b"maxp")?, table(b"cmap")?);
        // Bảng chữ: ưu tiên loại đủ mọi ký tự (12), không có thì loại 4.
        let subs = || (0..u16_(d, map + 2).unwrap_or(0)).filter_map(|i| Some(map + u32_(d, map + 8 + i * 8)?));
        let (cmap, wide) = subs().find(|&c| u16_(d, c) == Some(12)).map(|c| (c, true)).or_else(|| subs().find(|&c| u16_(d, c) == Some(4)).map(|c| (c, false)))?;
        Some(Face { d, cmap, wide, loca: table(b"loca")?, long: u16_(d, head + 50)? != 0, glyf: table(b"glyf")?, hmtx: table(b"hmtx")?, metrics: u16_(d, hhea + 34)?.max(1), count: u16_(d, maxp + 4)?, em: (u16_(d, head + 18)? as f32).max(1.0), up: i16_(d, hhea + 4)?, down: -i16_(d, hhea + 6)? })
    }
    /// Số thứ tự hình của ký tự, None nếu phông không có.
    fn find(&self, c: char) -> Option<u16> {
        let (d, t, c) = (self.d, self.cmap, c as usize);
        let id = if self.wide {
            let (mut a, mut b) = (0, u32_(d, t + 12)?);
            loop {
                if a >= b { return None }
                let (m, g) = ((a + b) / 2, t + 16 + (a + b) / 2 * 12);
                if c < u32_(d, g)? { b = m } else if c > u32_(d, g + 4)? { a = m + 1 } else { break u32_(d, g + 8)? + c - u32_(d, g)? }
            }
        } else {
            let n = u16_(d, t + 6)?;
            let i = (0..n / 2).find(|i| u16_(d, t + 14 + i * 2).is_some_and(|e| e >= c))? * 2;
            let (start, delta, range) = (u16_(d, t + 16 + n + i)?, u16_(d, t + 16 + n * 2 + i)?, u16_(d, t + 16 + n * 3 + i)?);
            if c < start || c > 0xffff { return None }
            if range == 0 { c + delta & 0xffff } else { match u16_(d, t + 16 + n * 3 + i + range + (c - start) * 2)? { 0 => 0, g => g + delta & 0xffff } }
        };
        (id > 0 && id < self.count).then_some(id as u16)
    }
    fn advance(&self, id: u16) -> f32 { u16_(self.d, self.hmtx + (id as usize).min(self.metrics - 1) * 4).unwrap_or(0) as f32 / self.em }
    /// Thêm các đường viền của hình `id`, đã qua phép biến đổi `m`, thành đoạn thẳng.
    fn outline(&self, id: usize, m: [f32; 6], depth: u32, out: &mut Vec<(Pt, Pt)>) -> Option<()> {
        let d = self.d;
        let off = |i: usize| if self.long { u32_(d, self.loca + i * 4) } else { u16_(d, self.loca + i * 2).map(|v| v * 2) };
        let (a, b) = (off(id)?, off(id + 1)?);
        if id >= self.count || a >= b || depth > 6 { return None }
        let (g, n) = (self.glyf + a, i16_(d, self.glyf + a)?);
        let put = |x: f32, y: f32| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]);
        if n < 0.0 {
            // Chữ ghép: "ế" là "e" cộng các dấu.
            let mut p = g + 10;
            loop {
                let (flags, sub) = (u16_(d, p)?, u16_(d, p + 2)?);
                p += 4;
                let (x, y) = if flags & 1 != 0 { p += 4; (i16_(d, p - 4)?, i16_(d, p - 2)?) } else { p += 2; (u8_(d, p - 2)? as i8 as f32, u8_(d, p - 1)? as i8 as f32) };
                let mut f = |n: usize| -> Option<f32> { p += 2 * n; Some(i16_(d, p - 2)? / 16384.0) };
                let k = if flags & 8 != 0 { let s = f(1)?; [s, 0.0, 0.0, s] } else if flags & 0x40 != 0 { [f(1)?, 0.0, 0.0, f(1)?] } else if flags & 0x80 != 0 { [f(1)?, f(1)?, f(1)?, f(1)?] } else { [1.0, 0.0, 0.0, 1.0] };
                let (x, y) = if flags & 2 != 0 { (x, y) } else { (0.0, 0.0) };
                let t = put(x, y);
                self.outline(sub, [m[0] * k[0] + m[2] * k[1], m[1] * k[0] + m[3] * k[1], m[0] * k[2] + m[2] * k[3], m[1] * k[2] + m[3] * k[3], t.0, t.1], depth + 1, out);
                if flags & 0x20 == 0 { return Some(()) }
            }
        }
        let n = n as usize;
        let ends: Vec<usize> = (0..n).map(|i| u16_(d, g + 10 + i * 2)).collect::<Option<_>>()?;
        let total = ends.last()? + 1;
        let mut p = g + 12 + n * 2 + u16_(d, g + 10 + n * 2)?;
        let mut flags = Vec::with_capacity(total);
        while flags.len() < total { let f = u8_(d, p)?; p += 1; flags.push(f); if f & 8 != 0 { for _ in 0..u8_(d, p)? { flags.push(f) } p += 1 } }
        let mut axis = |short: u8, same: u8| -> Option<Vec<f32>> { let mut v = 0.0; flags[..total].iter().map(|f| { if f & short != 0 { let x = u8_(d, p)? as f32; p += 1; v += if f & same != 0 { x } else { -x } } else if f & same == 0 { v += i16_(d, p)?; p += 2 } Some(v) }).collect() };
        let (xs, ys) = (axis(2, 16)?, axis(4, 32)?);
        let mut from = 0;
        for end in ends {
            if end < from || end >= total { return None }
            let c: Vec<(Pt, bool)> = (from..=end).map(|i| (put(xs[i], ys[i]), flags[i] & 1 != 0)).collect();
            from = end + 1;
            if c.len() < 2 { continue }
            let mid = |a: Pt, b: Pt| ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5);
            // Bắt đầu ở một điểm nằm trên nét; hai điểm cong liền nhau thì có một điểm nằm giữa.
            let (k, first) = match c.iter().position(|q| q.1) { Some(k) => (k + 1, c[k].0), None => (0, mid(c[c.len() - 1].0, c[0].0)) };
            let (mut at, mut bend): (Pt, Option<Pt>) = (first, None);
            for i in 0..c.len() {
                let (q, on) = c[(k + i) % c.len()];
                match (on, bend) { (true, None) => { out.push((at, q)); at = q } (true, Some(b)) => { curve(at, b, q, out); at = q; bend = None } (false, None) => bend = Some(q), (false, Some(b)) => { let m = mid(b, q); curve(at, b, m, out); at = m; bend = Some(q) } }
            }
            if let Some(b) = bend { curve(at, b, first, out) } else if at != first { out.push((at, first)) }
        }
        Some(())
    }
}
/// Đường cong bậc hai thành đoạn thẳng, càng cong càng nhiều đoạn.
fn curve(a: Pt, b: Pt, c: Pt, out: &mut Vec<(Pt, Pt)>) {
    let bow = (a.0 - 2.0 * b.0 + c.0).abs() + (a.1 - 2.0 * b.1 + c.1).abs();
    let (n, mut last) = ((bow * 2.0).sqrt().ceil().clamp(1.0, 16.0) as i32, a);
    for i in 1..=n { let t = i as f32 / n as f32; let (u, v, w) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t); let p = (u * a.0 + v * b.0 + w * c.0, u * a.1 + v * b.1 + w * c.1); out.push((last, p)); last = p }
}
/// Cộng dồn diện tích có dấu mà cạnh `p`-`q` che ở từng ô, rồi cộng ngang ra độ phủ. Kết quả chính xác, không cần lấy mẫu nhiều lần.
fn raster(edges: &[(Pt, Pt)], w: usize, h: usize) -> Vec<u8> {
    let row = w + 2;
    let mut a = vec![0f32; row * h];
    for &(p, q) in edges {
        if p.1 == q.1 { continue }
        let (dir, p, q) = if p.1 < q.1 { (1.0, p, q) } else { (-1.0, q, p) };
        let slope = (q.0 - p.0) / (q.1 - p.1);
        let mut x = p.0 + (p.1.max(0.0) - p.1) * slope;
        for y in p.1.max(0.0) as usize..h.min(q.1.max(0.0).ceil() as usize) {
            let dy = (y as f32 + 1.0).min(q.1) - (y as f32).max(p.1);
            let (d, to) = (dir * dy, x + slope * dy);
            let (l, r) = (x.min(to).clamp(0.0, w as f32), x.max(to).clamp(0.0, w as f32));
            let (i, j, line) = (l as usize, r.ceil() as usize, &mut a[y * row..][..row]);
            if j <= i + 1 { let k = (l + r) * 0.5 - i as f32; line[i] += d * (1.0 - k); line[i + 1] += d * k }
            else {
                // Cạnh đi ngang qua nhiều ô: chia theo phần diện tích mỗi ô.
                // `seen(c)`: phần cạnh đã che tới hết ô `c`, tính theo diện tích hình thang.
                let (s, mut before) = (1.0 / (r - l), 0.0);
                for c in i..j {
                    let (b, e) = ((c as f32).max(l), ((c + 1) as f32).min(r));
                    let seen = s * ((b - l) + (e - b) * ((c + 1) as f32 - (b + e) * 0.5));
                    line[c] += d * (seen - before);
                    before = seen;
                }
                line[j] += d * (1.0 - before);
            }
            x = to;
        }
    }
    let mut o = Vec::with_capacity(w * h);
    for line in a.chunks_exact(row) { let mut v = 0.0; for k in &line[..w] { v += k; o.push((v.abs().min(1.0) * 255.0 + 0.5) as u8) } }
    o
}

/// Khuôn độ phủ của một chữ; `x`, `y` tính từ điểm đặt chữ trên đường chân.
#[derive(Default)] pub struct Bit { pub m: Vec<u8>, pub w: i32, pub x: i32, pub y: i32 }
#[derive(Clone, Copy)] pub struct Glyph { pub face: u8, pub id: u16, pub x: f32, wide: f32 }
pub struct Line { pub glyphs: Vec<Glyph>, pub w: f32 }
/// Khối chữ đã dàn. `up` là từ đỉnh tới đường chân dòng đầu, `step` là chiều cao một dòng.
pub struct Lay { pub lines: Vec<Line>, pub w: f32, pub h: f32, pub up: f32, pub step: f32, pub size: u16 }

#[derive(Default)]
pub struct Fonts { faces: [Option<Option<Face>>; 8], bits: HashMap<(u8, u16, u16, u8), Bit>, icons: HashMap<(&'static str, i32), Vec<u8>> }
impl Fonts {
    /// Phông chữ chính, chữ Trung, ký hiệu, emoji (0 tới 3, chữ đậm 4 tới 7). Phông sau chỉ mở khi phông trước thiếu chữ.
    fn face(&mut self, i: usize) -> Option<&Face> { self.faces[i].get_or_insert_with(|| os::font_files(i >= 4, i % 4).iter().find_map(|p| os::map_file(p).and_then(Face::new))).as_ref() }
    /// Bề rộng một chữ thường khi đặt trong dòng.
    pub fn wide(&mut self, c: char, size: f32) -> f32 { let c = if c == '\t' { ' ' } else { c }; if skip(c) { 0.0 } else { self.pick(c, 0).wide * size } }
    fn pick(&mut self, c: char, bold: usize) -> Glyph {
        for i in bold * 4..bold * 4 + 4 { if let Some((id, w)) = self.face(i).and_then(|f| { let id = f.find(c)?; Some((id, f.advance(id))) }) { return Glyph { face: i as u8, id, x: 0.0, wide: w } } }
        Glyph { face: (bold * 4) as u8, id: 0, x: 0.0, wide: self.face(bold * 4).map_or(0.5, |f| f.advance(0)) }
    }
    /// Dàn chữ trong bề rộng `w`, nhiều nhất `most` dòng, thừa thì "…".
    pub fn lay(&mut self, s: &str, f: Font, w: f32, most: usize) -> Lay {
        let (size, bold) = (f.size as f32, (f.face > 0) as usize);
        let (up, down) = self.face(bold * 4).map_or((1.0, 0.3), |f| (f.up / f.em, f.down / f.em));
        let (mut lines, mut cut): (Vec<Line>, bool) = (vec![], false);
        let ends = |g: &[(char, Glyph)]| g.iter().rev().find(|g| g.0 != ' ').map_or(0.0, |g| g.1.x + g.1.wide);
        let mut push = |g: &[(char, Glyph)]| { if lines.len() == most { return false } lines.push(Line { w: ends(g), glyphs: g.iter().map(|g| g.1).collect() }); true };
        'all: for p in s.split('\n') {
            let (mut g, mut x, mut good): (Vec<(char, Glyph)>, f32, usize) = (vec![], 0.0, 0);
            for c in p.chars() {
                let c = if c == '\t' { ' ' } else { c };
                if skip(c) { continue }
                let mut n = self.pick(c, bold);
                n.wide *= size;
                let prev = g.last().map(|q| q.0);
                // Ngắt được sau khoảng trắng, sau gạch nối, và quanh chữ Trung trừ trước dấu câu.
                if prev.is_some_and(|q| q == ' ' || q == '-' || (han(q) || han(c)) && !"，。！？、；：）》」』”%,.!?:;)".contains(c)) { good = g.len() }
                if c != ' ' && x + n.wide > w + 0.01 && !g.is_empty() {
                    let k = if good > 0 { good } else { g.len() };
                    if !push(&g[..k]) { cut = true; break 'all }
                    g.drain(..k);
                    let back = g.first().map_or(x, |q| q.1.x);
                    for q in &mut g { q.1.x -= back }
                    (x, good) = (x - back, 0);
                }
                n.x = x;
                x += n.wide;
                g.push((c, n));
            }
            if !push(&g) { cut = true; break }
        }
        if cut { if let Some(l) = lines.last_mut() {
            let mut e = self.pick('…', bold);
            e.wide *= size;
            while l.glyphs.last().is_some_and(|g| g.x + g.wide + e.wide > w) { l.glyphs.pop(); }
            e.x = l.glyphs.last().map_or(0.0, |g| g.x + g.wide);
            l.w = e.x + e.wide;
            l.glyphs.push(e);
        } }
        let step = (up + down) * size;
        Lay { w: lines.iter().fold(0.0, |m, l| l.w.max(m)), h: step * lines.len() as f32, lines, up: up * size, step, size: f.size }
    }
    /// Khuôn chữ ở cỡ `px` điểm ảnh, lệch `sub` phần tư điểm sang phải để chữ cách đều.
    pub fn glyph(&mut self, face: u8, id: u16, px: f32, sub: u8) -> &Bit {
        let k = (face, id, (px * 8.0) as u16, sub);
        if self.bits.len() >= MOST && !self.bits.contains_key(&k) { self.bits.clear() }
        if !self.bits.contains_key(&k) {
            let mut e = vec![];
            if let Some(f) = self.face(face as usize) { let z = px / f.em; f.outline(id as usize, [z, 0.0, 0.0, -z, sub as f32 * 0.25, 0.0], 0, &mut e); }
            let b = if e.is_empty() { Bit::default() } else {
                let (l, t, r, b) = e.iter().flat_map(|e| [e.0, e.1]).fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |m, p| (m.0.min(p.0), m.1.min(p.1), m.2.max(p.0), m.3.max(p.1)));
                let (x, y) = (l.floor(), t.floor());
                let (w, h) = (((r - x).ceil() as usize).clamp(1, 2000), ((b - y).ceil() as usize).clamp(1, 2000));
                for e in &mut e { *e = ((e.0.0 - x, e.0.1 - y), (e.1.0 - x, e.1.1 - y)) }
                Bit { m: raster(&e, w, h), w: w as i32, x: x as i32, y: y as i32 }
            };
            self.bits.insert(k, b);
        }
        &self.bits[&k]
    }
    /// Khuôn vuông cạnh `n` điểm của một hình vector đặc.
    pub fn path(&mut self, d: &'static str, n: i32) -> &[u8] {
        self.icons.entry((d, n)).or_insert_with(|| { let k = n as f32 / 24.0; let e: Vec<_> = lines(&svg(d)).iter().map(|e| ((e.0.0 * k, e.0.1 * k), (e.1.0 * k, e.1.1 * k))).collect(); raster(&e, n.max(0) as usize, n.max(0) as usize) })
    }
    /// Khuôn vuông cạnh `n` điểm của một biểu tượng nét. Đầu và khớp nét tự tròn vì tính theo khoảng cách.
    pub fn icon(&mut self, name: &'static str, n: i32) -> &[u8] {
        self.icons.entry((name, n)).or_insert_with(|| {
            let (k, mut m) = (n as f32 / 24.0, vec![0u8; (n * n) as usize]);
            let half = k.max(0.6);
            for (a, b) in lines(&svg(icon_path(name))) {
                let (a, b) = ((a.0 * k, a.1 * k), (b.0 * k, b.1 * k));
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let (len, pad) = ((dx * dx + dy * dy).max(1e-6), half + 1.0);
                let clip = |v: f32| (v as i32).clamp(0, n);
                for y in clip(a.1.min(b.1) - pad)..clip(a.1.max(b.1) + pad + 1.0) { for x in clip(a.0.min(b.0) - pad)..clip(a.0.max(b.0) + pad + 1.0) {
                    let (px, py) = (x as f32 + 0.5 - a.0, y as f32 + 0.5 - a.1);
                    let t = ((px * dx + py * dy) / len).clamp(0.0, 1.0);
                    let d = ((px - t * dx).powi(2) + (py - t * dy).powi(2)).sqrt();
                    let v = ((half + 0.5 - d).clamp(0.0, 1.0) * 255.0) as u8;
                    let q = &mut m[(y * n + x) as usize];
                    *q = v.max(*q);
                } }
            }
            m
        })
    }
}
fn skip(c: char) -> bool { c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{fe0f}') }
fn han(c: char) -> bool { matches!(c as u32, 0x2e80..=0x9fff | 0xac00..=0xd7af | 0xf900..=0xfaff | 0xff00..=0xff60 | 0x20000..=0x3ffff) }

#[cfg(test)]
mod tests { use super::*;
    #[test] fn covers_exact_area() {
        // Hình thoi diện tích 32 và một cạnh rất nghiêng: tổng độ phủ phải bằng diện tích.
        let sum = |p: &[Pt]| { let e: Vec<_> = (0..p.len()).map(|i| (p[i], p[(i + 1) % p.len()])).collect(); raster(&e, 12, 12).iter().map(|v| *v as f32).sum::<f32>() / 255.0 };
        assert!((sum(&[(5.0, 1.0), (9.0, 5.0), (5.0, 9.0), (1.0, 5.0)]) - 32.0).abs() < 0.3);
        assert!((sum(&[(0.3, 2.2), (11.1, 3.1), (0.3, 4.7)]) - 13.5).abs() < 0.3);
    }
    #[test] fn has_every_letter() {
        let mut f = Fonts::default();
        for c in "AaĐđếỄựỳẵ Жщыё 设置语言深色卸载 €…".chars() { assert!(f.pick(c, 0).id > 0 && f.pick(c, 1).id > 0, "{c}") }
        assert!(f.pick('中', 0).face == 1 && f.pick('Ж', 0).face == 0);
        let g = f.pick('ế', 0);
        assert!(f.glyph(g.face, g.id, 20.0, 0).m.iter().any(|v| *v > 200));
    }
    #[test] fn wraps() {
        let mut f = Fonts::default();
        let l = f.lay("một hai ba bốn năm sáu\nbảy", text(14), 80.0, 9);
        assert!(l.lines.len() >= 3 && l.w <= 80.0);
        assert!(f.lay("中文没有空格也要换行才可以", text(14), 60.0, 9).lines.len() > 2);
        let one = f.lay("một dòng rất là dài", text(14), 60.0, 1);
        assert!(one.lines.len() == 1 && one.w <= 60.0);
        assert!(f.lay("dàiiiiiiiiiiiiiiiiiiii", text(14), 40.0, 9).lines.len() > 1 && f.lay("", text(14), 9.0, 9).lines.len() == 1);
    }
    #[test] fn broken_font_is_no_crash() { let d: &'static [u8] = b"\0\x01\0\0\0\x05head"; assert!(Face::new(d).is_none() && Face::new(b"").is_none()) }
}
