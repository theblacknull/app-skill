//! Mặt vẽ: Rust tự tính từng điểm ảnh trên CPU. Toạ độ vào theo 96 dpi, màu là 0xAARRGGBB.
use super::{font::Fonts, geom::*};

/// Màu `c` với độ đậm nhân thêm `k` (0 tới 1).
pub fn fade(c: u32, k: f32) -> u32 { c & 0xff_ffff | (((c >> 24) as f32 * k.clamp(0.0, 1.0)).round() as u32) << 24 }
/// Màu nằm giữa `a` và `b`.
pub fn blend(a: u32, b: u32, t: f32) -> u32 { (0..4).fold(0, |o, i| { let (x, y) = ((a >> (i * 8) & 255) as f32, (b >> (i * 8) & 255) as f32); o | ((x + (y - x) * t).round() as u32) << (i * 8) }) }
/// Đè màu `c` lên điểm `d` (đã nhân độ trong) với độ đậm `a` 0..=255. Tính hai kênh một lúc.
#[inline(always)] fn over(d: u32, c: u32, a: u32) -> u32 {
    let n = 255 - a;
    let lane = |c: u32, d: u32| { let v = c * a + d * n + 0x80_0080; v + (v >> 8 & 0xff_00ff) };
    lane(c & 0xff_00ff, d & 0xff_00ff) >> 8 & 0xff_00ff | lane(c >> 8 & 0xff | 0xff_0000, d >> 8 & 0xff_00ff) & 0xff00_ff00
}
/// Khoảng cách từ điểm tới mép khung bo góc: âm là ở trong.
#[inline(always)] fn dist(x: f32, y: f32, r: &R, rad: f32) -> f32 {
    let (qx, qy) = ((x - (r.x + r.r) * 0.5).abs() - r.w() * 0.5 + rad, (y - (r.y + r.b) * 0.5).abs() - r.h() * 0.5 + rad);
    if qx > 0.0 && qy > 0.0 { (qx * qx + qy * qy).sqrt() - rad } else { qx.max(qy) - rad }
}

pub struct Canvas<'a> { px: &'a mut [u32], w: i32, h: i32, pub s: f32, clip: [i32; 4], /** Dời mọi hình vẽ sau đó, dùng khi trượt trang. */ pub at: (f32, f32), pub fonts: &'a mut Fonts }
impl<'a> Canvas<'a> {
    pub fn new(px: &'a mut [u32], w: i32, h: i32, s: f32, fonts: &'a mut Fonts) -> Canvas<'a> { px.fill(0); assert!(px.len() == (w * h) as usize); Canvas { px, w, h, s, clip: [0, 0, w, h], at: (0.0, 0.0), fonts } }
    /// Vẽ tiếp lên ảnh đã có.
    #[allow(dead_code)] pub fn over(px: &'a mut [u32], w: i32, h: i32, s: f32, fonts: &'a mut Fonts) -> Canvas<'a> { Canvas { px, w, h, s, clip: [0, 0, w, h], at: (0.0, 0.0), fonts } }
    /// Sang điểm ảnh thật.
    fn real(&self, r: R) -> R { let (s, a) = (self.s, self.at); R { x: (r.x + a.0) * s, y: (r.y + a.1) * s, r: (r.r + a.0) * s, b: (r.b + a.1) * s } }
    /// Như `real`, mép tròn về điểm ảnh nguyên để cạnh thẳng luôn sắc.
    fn snap(&self, r: R) -> R { let r = self.real(r); R { x: r.x.round(), y: r.y.round(), r: r.r.round(), b: r.b.round() } }
    /// Chỉ vẽ trong `r`. Trả về vùng cũ để đặt lại bằng `unclip`.
    pub fn clip(&mut self, r: R) -> [i32; 4] { let (o, r) = (self.clip, self.snap(r)); self.clip = [o[0].max(r.x as i32), o[1].max(r.y as i32), o[2].min(r.r as i32), o[3].min(r.b as i32)]; o }
    pub fn unclip(&mut self, o: [i32; 4]) { self.clip = o }
    /// Các hàng và cột cần đụng tới, đã cắt.
    fn span(&self, r: &R, pad: f32) -> [i32; 4] { let c = self.clip; [((r.x - pad).floor() as i32).max(c[0]), ((r.y - pad).floor() as i32).max(c[1]), ((r.r + pad).ceil() as i32).min(c[2]), ((r.b + pad).ceil() as i32).min(c[3])] }

    /// Khung đặc bo góc. Ruột tô thẳng, chỉ tính độ phủ ở mép và góc.
    pub fn fill(&mut self, r: R, rad: f32, c: u32) {
        let r = self.snap(r);
        self.solid(r, rad * self.s, c);
    }
    /// Như `fill` nhưng không tròn vị trí, cho phần đang trượt.
    pub fn slide(&mut self, r: R, rad: f32, c: u32) { let r = self.real(r); self.solid(r, rad * self.s, c) }
    fn solid(&mut self, r: R, rad: f32, c: u32) {
        let (rad, a) = (rad.min(r.w() * 0.5).min(r.h() * 0.5).max(0.0), c >> 24);
        let [x0, y0, x1, y1] = self.span(&r, 0.0);
        if a == 0 || x0 >= x1 { return }
        for y in y0..y1 {
            let fy = y as f32 + 0.5;
            // Hàng này có đoạn đặc từ `l` tới `m`.
            let flat = fy - 0.5 >= r.y && fy + 0.5 <= r.b;
            let deep = flat && fy - 0.5 >= r.y + rad && fy + 0.5 <= r.b - rad;
            let side = if deep { 0.0 } else { rad };
            let (l, m) = if flat { (((r.x + side).ceil() as i32).clamp(x0, x1), ((r.r - side).floor() as i32).clamp(x0, x1)) } else { (x1, x1) };
            let row = &mut self.px[(y * self.w) as usize..][..self.w as usize];
            let mut edge = |x: i32| { let k = (0.5 - dist(x as f32 + 0.5, fy, &r, rad)).clamp(0.0, 1.0); if k > 0.0 { let d = &mut row[x as usize]; *d = over(*d, c, (a as f32 * k + 0.5) as u32) } };
            for x in x0..l.min(x1) { edge(x) }
            for x in m.max(l)..x1 { edge(x) }
            if l < m { let mid = &mut row[l as usize..m as usize]; if a == 255 { mid.fill(c) } else { for d in mid { *d = over(*d, c, a) } } }
        }
    }
    /// Khung bo góc tô chuyển màu từ trên xuống.
    pub fn gradient(&mut self, r: R, rad: f32, from: u32, to: u32) {
        let (r, old) = (self.snap(r), self.clip);
        for y in (r.y as i32).max(old[1])..(r.b as i32).min(old[3]) { self.clip = [old[0], y, old[2], y + 1]; self.solid(r, rad * self.s, blend(from, to, (y as f32 + 0.5 - r.y) / r.h())) }
        self.clip = old;
    }
    /// Viền bên trong khung, dày `t`.
    pub fn frame(&mut self, r: R, rad: f32, t: f32, c: u32) {
        let (r, rad, t) = (self.snap(r), rad * self.s, (t * self.s).max(1.0));
        let [x0, y0, x1, y1] = self.span(&r, 0.0);
        for y in y0..y1 { for x in x0..x1 {
            let d = dist(x as f32 + 0.5, y as f32 + 0.5, &r, rad);
            if d < -t - 0.5 { continue }
            let k = (0.5 - d).clamp(0.0, 1.0).min((d + t + 0.5).clamp(0.0, 1.0));
            if k > 0.0 { self.dot(x, y, c, k) }
        } }
    }
    /// Bóng mờ quanh khung, vẽ trước khi vẽ khung.
    pub fn shadow(&mut self, r: R, rad: f32, blur: f32, c: u32) {
        let (r, rad, n) = (self.real(r), rad * self.s, blur * self.s);
        let [x0, y0, x1, y1] = self.span(&r, n);
        for y in y0..y1 { for x in x0..x1 { let k = 1.0 - (dist(x as f32 + 0.5, y as f32 + 0.5, &r, rad) / n).clamp(0.0, 1.0); if k > 0.0 { self.dot(x, y, c, k * k * k) } } }
    }
    /// Bo góc cả cửa sổ rồi lót bóng phía dưới. Gọi sau cùng.
    pub fn finish(&mut self, r: R, rad: f32, blur: f32, c: u32) {
        let (win, rad, n, a) = (self.snap(r), rad * self.s, blur * self.s, (c >> 24) as f32);
        // Bóng thấp hơn khung một chút, như có đèn ở trên.
        let low = R { y: win.y + n * 0.25, b: win.b + n * 0.25, ..win };
        for y in 0..self.h {
            let fy = y as f32 + 0.5;
            let deep = fy > win.y + rad && fy < win.b - rad;
            for x in 0..self.w {
                let fx = x as f32 + 0.5;
                if fx > win.x + 1.0 && fx < win.r - 1.0 && (deep || fy > win.y + 1.0 && fy < win.b - 1.0 && fx > win.x + rad && fx < win.r - rad) { continue }
                let i = (y * self.w + x) as usize;
                let k = (0.5 - dist(fx, fy, &win, rad)).clamp(0.0, 1.0);
                if k == 1.0 { continue }
                let up = if k == 0.0 { 0 } else { over(0, self.px[i], (k * 255.0) as u32) & 0xff_ffff | ((self.px[i] >> 24) as f32 * k) as u32 * 0x100_0000 };
                let q = 1.0 - (dist(fx, fy, &low, rad) / n).clamp(0.0, 1.0);
                // Bóng nằm dưới: chỉ thêm vào chỗ còn trong. Bóng màu đen nên chỉ có độ đậm.
                let under = (a * q * q * q * (1.0 - (up >> 24) as f32 / 255.0)) as u32;
                self.px[i] = up + (under << 24);
            }
        }
    }
    #[inline(always)] fn dot(&mut self, x: i32, y: i32, c: u32, k: f32) { let d = &mut self.px[(y * self.w + x) as usize]; *d = over(*d, c, ((c >> 24) as f32 * k + 0.5) as u32) }
    /// Tô màu `c` qua khuôn độ phủ `m` rộng `w`, góc ở (x, y) theo điểm ảnh thật.
    fn mask(px: &mut [u32], row: i32, clip: [i32; 4], m: &[u8], w: i32, x: i32, y: i32, c: u32) {
        let (x0, x1, a) = (x.max(clip[0]), (x + w).min(clip[2]), c >> 24);
        if x0 >= x1 || w == 0 { return }
        for (j, line) in m.chunks_exact(w as usize).enumerate() {
            let v = y + j as i32;
            if v < clip[1] || v >= clip[3] { continue }
            let to = &mut px[(v * row + x0) as usize..(v * row + x1) as usize];
            for (d, k) in to.iter_mut().zip(&line[(x0 - x) as usize..]) { if *k > 0 { *d = over(*d, c, (*k as u32 * a + 127) / 255) } }
        }
    }
    /// Biểu tượng nét 24x24, cỡ `size`, giữa khung `r`.
    pub fn icon(&mut self, name: &'static str, size: f32, r: R, c: u32) {
        let (r, n) = (self.real(r), (size * self.s).round());
        let (x, y) = (((r.x + r.r - n) * 0.5).round() as i32, ((r.y + r.b - n) * 0.5).round() as i32);
        let m = self.fonts.icon(name, n as i32);
        Self::mask(self.px, self.w, self.clip, m, n as i32, x, y, c);
    }
    /// Hình vector đặc: `d` là đường SVG trong khung 24x24, vẽ vừa ô vuông giữa `r`. Lỗ thủng là vòng đi ngược chiều.
    pub fn path(&mut self, d: &'static str, r: R, c: u32) {
        let r = self.real(r);
        let n = r.w().min(r.h()).round();
        let (x, y) = (((r.x + r.r - n) * 0.5).round() as i32, ((r.y + r.b - n) * 0.5).round() as i32);
        let m = self.fonts.path(d, n as i32);
        Self::mask(self.px, self.w, self.clip, m, n as i32, x, y, c);
    }
    /// Ảnh `w` x `h` điểm 0xAARRGGBB, phóng vừa `r`, lấy trung bình bốn điểm gần nhất, bo góc `rad`.
    pub fn image(&mut self, src: &[u32], w: usize, h: usize, r: R, rad: f32) {
        if w == 0 || h == 0 || src.len() < w * h { return }
        let (r, rad) = (self.snap(r), rad * self.s);
        let [x0, y0, x1, y1] = self.span(&r, 0.0);
        let (kx, ky) = (w as f32 / r.w(), h as f32 / r.h());
        for y in y0..y1 {
            let v = ((y as f32 + 0.5 - r.y) * ky - 0.5).clamp(0.0, (h - 1) as f32);
            let (j, ty) = (v as usize, v.fract());
            for x in x0..x1 {
                let k = (0.5 - dist(x as f32 + 0.5, y as f32 + 0.5, &r, rad)).clamp(0.0, 1.0);
                if k == 0.0 { continue }
                let u = ((x as f32 + 0.5 - r.x) * kx - 0.5).clamp(0.0, (w - 1) as f32);
                let (i, tx) = (u as usize, u.fract());
                let p = |i: usize, j: usize| src[j.min(h - 1) * w + i.min(w - 1)];
                let c = blend(blend(p(i, j), p(i + 1, j), tx), blend(p(i, j + 1), p(i + 1, j + 1), tx), ty);
                self.dot(x, y, c, k);
            }
        }
    }

    /// Dán hình của `Pen` (điểm ảnh thật, đã nhân sẵn độ trong), góc trên trái ở (x, y).
    pub fn stamp(&mut self, p: &super::pen::Pen, x: f32, y: f32) {
        let r = self.real(rc(x, y, 0.0, 0.0));
        let (x, y, k) = (r.x.round() as i32, r.y.round() as i32, self.clip);
        for j in (k[1] - y).max(0)..(k[3] - y).min(p.h as i32) { for i in (k[0] - x).max(0)..(k[2] - x).min(p.w as i32) {
            let (c, d) = (p.px[j as usize * p.w + i as usize], &mut self.px[((y + j) * self.w + x + i) as usize]);
            // Cộng thêm phần nền còn thấy được qua hình.
            *d = c + (over(*d, 0, c >> 24) - ((c >> 24) << 24));
        } }
    }
    pub fn lay(&mut self, s: &str, f: Font, w: f32, most: usize) -> super::font::Lay { self.fonts.lay(s, f, w, most) }
    /// Vẽ khối chữ đã dàn, góc trên trái ở (x, y).
    pub fn draw(&mut self, l: &super::font::Lay, x: f32, y: f32, c: u32) {
        let (ox, oy, s) = ((x + self.at.0) * self.s, (y + self.at.1) * self.s, self.s);
        for (i, line) in l.lines.iter().enumerate() {
            let base = (oy + (l.up + i as f32 * l.step) * s).round();
            if base + l.step * s < self.clip[1] as f32 || base - l.step * s > self.clip[3] as f32 { continue }
            for g in &line.glyphs {
                let q = ((ox + g.x * s) * 4.0).round() as i32;
                let b = self.fonts.glyph(g.face, g.id, l.size as f32 * s, (q.rem_euclid(4)) as u8);
                Self::mask(self.px, self.w, self.clip, &b.m, b.w, q.div_euclid(4) + b.x, base as i32 + b.y, c);
            }
        }
    }
    /// Một dòng căn giữa theo chiều dọc, dài quá thì "…". `side`: 0 trái, 0.5 giữa, 1 phải. Trả về bề rộng chữ.
    pub fn line(&mut self, s: &str, f: Font, r: R, side: f32, c: u32) -> f32 {
        let l = self.lay(s, f, r.w(), 1);
        self.draw(&l, r.x + (r.w() - l.w) * side, r.y + (r.h() - l.h) * 0.5, c);
        l.w
    }
}
#[cfg(test)]
mod tests { use super::*;
    #[test] fn stamps() {
        let (mut px, mut f, mut p) = (vec![0; 100], Fonts::default(), super::super::pen::Pen::new(20, 20));
        p.begin(); p.poly([(0., 0.), (20., 0.), (20., 20.), (0., 20.)]); p.fill(0xff0000, 0.5);
        let mut c = Canvas::new(&mut px, 10, 10, 1.0, &mut f);
        c.fill(rc(0.0, 0.0, 10.0, 5.0), 0.0, 0xff00_00ff);
        c.stamp(&p, -3.0, -3.0); // tràn mép không sập
        assert!(px[0] >> 24 >= 254 && (126..130).contains(&(px[0] >> 16 & 255)) && (126..130).contains(&(px[0] & 255)) && (126..130).contains(&(px[99] >> 24)), "{:x} {:x}", px[0], px[99]);
    }
    #[test] fn vectors_and_gradients() {
        let (mut px, mut f) = (vec![0; 576], Fonts::default());
        let mut c = Canvas::new(&mut px, 24, 24, 1.0, &mut f);
        c.gradient(rc(0.0, 0.0, 24.0, 24.0), 0.0, 0xff00_0000, 0xffff_ffff);
        c.path("M4 4h16v16h-16zM8 8v8h8v-8z", rc(0.0, 0.0, 24.0, 24.0), 0xffff_0000); // vuông có lỗ
        assert!(px[0] & 255 < 10 && px[575] & 255 > 245 && px[6 * 24 + 6] == 0xffff_0000 && px[12 * 24 + 12] >> 16 & 255 == px[12 * 24 + 12] & 255);
    }
    #[test] fn paints_right() {
        let (mut px, mut f) = (vec![0; 400], Fonts::default());
        let mut c = Canvas::new(&mut px, 20, 20, 1.0, &mut f);
        c.fill(rc(2.0, 2.0, 16.0, 16.0), 6.0, 0xff10_2030);
        c.fill(rc(-9.0, 9.0, 99.0, 2.0), 0.0, 0x80ff_ffff); // tràn ra ngoài không sập
        assert_eq!((px[10 * 20 + 0], px[2 * 20 + 2], px[5 * 20 + 10]), (0x8080_8080, 0, 0xff10_2030));
        assert!((0x86..0x8a).contains(&(px[10 * 20 + 10] >> 16 & 255)) && px[10 * 20 + 10] >> 24 == 255);
        assert_eq!((blend(0xff00_0000, 0xffff_ffff, 1.0), fade(0xff12_3456, 0.0)), (0xffff_ffff, 0x12_3456));
    }
}
