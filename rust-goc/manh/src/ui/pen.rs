//! Bút vẽ vector tự do, từ Pet Galoa: đường cong, xoay, phóng, tô, viền, cắt. Dùng cho nhân vật, tranh, biểu đồ; giao diện thường thì dùng `canvas`.
//! Khử răng cưa bằng diện tích phủ thật của từng điểm ảnh. Vẽ xong thì `Canvas::stamp` dán lên cửa sổ.
use std::rc::Rc;

/// Màu 0xRRGGBB.
pub type Rgb = u32;
#[derive(Clone)]
struct State { m: [f64; 6], alpha: f64, clip: Option<Rc<Vec<u8>>> }
pub struct Pen {
    pub w: usize, pub h: usize,
    /// Điểm ảnh BGRA đã nhân sẵn độ mờ, đúng kiểu cửa sổ trong suốt của Windows cần.
    pub px: Vec<u32>,
    pub alpha: f64,
    s: State, stack: Vec<State>,
    subs: Vec<Vec<[f32; 2]>>, closed: Vec<bool>, spare: Vec<Vec<[f32; 2]>>, last: [f64; 2],
    acc: Vec<f32>, cov: Vec<u8>, area: [usize; 4],
}

impl Pen {
    pub fn new(w: usize, h: usize) -> Self {
        Pen { w, h, px: vec![0; w * h], alpha: 1., s: State { m: [1., 0., 0., 1., 0., 0.], alpha: 1., clip: None }, stack: vec![], subs: vec![], closed: vec![], spare: vec![], last: [0.; 2],
            acc: vec![0.; (w + 2) * h], cov: vec![0; w * h], area: [0; 4] }
    }
    pub fn clear(&mut self) { self.px.fill(0); }
    pub fn save(&mut self) { self.s.alpha = self.alpha; self.stack.push(self.s.clone()); }
    pub fn restore(&mut self) { if let Some(s) = self.stack.pop() { self.alpha = s.alpha; self.s = s; } }
    pub fn transform(&mut self, [a, b, c, d, e, f]: [f64; 6]) {
        let m = self.s.m;
        self.s.m = [m[0] * a + m[2] * b, m[1] * a + m[3] * b, m[0] * c + m[2] * d, m[1] * c + m[3] * d, m[0] * e + m[2] * f + m[4], m[1] * e + m[3] * f + m[5]];
    }
    pub fn translate(&mut self, x: f64, y: f64) { self.transform([1., 0., 0., 1., x, y]); }
    pub fn scale(&mut self, k: f64) { self.transform([k, 0., 0., k, 0., 0.]); }
    pub fn rotate(&mut self, a: f64) { let (s, c) = a.sin_cos(); self.transform([c, s, -s, c, 0., 0.]); }

    /// Độ phóng hiện tại.
    pub fn zoom(&self) -> f64 { self.s.m[0].hypot(self.s.m[1]) }
    fn at(&self, x: f64, y: f64) -> [f32; 2] { let m = &self.s.m; [(m[0] * x + m[2] * y + m[4]) as f32, (m[1] * x + m[3] * y + m[5]) as f32] }
    pub fn begin(&mut self) { for mut s in self.subs.drain(..) { s.clear(); self.spare.push(s); } self.closed.clear(); }
    fn start(&mut self, x: f64, y: f64) {
        let mut v = self.spare.pop().unwrap_or_default();
        v.push(self.at(x, y));
        self.subs.push(v); self.closed.push(false); self.last = [x, y];
    }
    fn add(&mut self, x: f64, y: f64) {
        if self.subs.is_empty() { self.start(x, y); return; }
        let p = self.at(x, y);
        self.subs.last_mut().unwrap().push(p); self.last = [x, y];
    }
    pub fn mv(&mut self, x: f64, y: f64) { self.start(x, y); }
    pub fn ln(&mut self, x: f64, y: f64) { self.add(x, y); }
    pub fn quad(&mut self, cx: f64, cy: f64, x: f64, y: f64) {
        let [a, b] = self.last;
        let m = &self.s.m;
        // Đường cong lệch dây cung bao nhiêu điểm ảnh thì chia bấy nhiêu đoạn.
        let bend = (a - 2. * cx + x).hypot(b - 2. * cy + y) * m[0].hypot(m[1]);
        let n = ((bend * 2.).sqrt().ceil() as i32).clamp(1, 24);
        for i in 1..n { let t = i as f64 / n as f64; let u = 1. - t; self.add(a * u * u + 2. * cx * t * u + x * t * t, b * u * u + 2. * cy * t * u + y * t * t); }
        self.add(x, y);
    }
    pub fn bez(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, x: f64, y: f64) {
        let [a, b] = self.last;
        for i in 1..=12 { let t = i as f64 / 12.; let u = 1. - t; self.add(a * u * u * u + 3. * x1 * u * u * t + 3. * x2 * u * t * t + x * t * t * t, b * u * u * u + 3. * y1 * u * u * t + 3. * y2 * u * t * t + y * t * t * t); }
    }
    pub fn arc(&mut self, x: f64, y: f64, r: f64, a: f64, b: f64) {
        let n = ((b - a).abs() * (r * self.s.m[0].hypot(self.s.m[1])).sqrt() * 1.6).ceil().max(4.) as i32;
        for i in 0..=n { let t = a + (b - a) * i as f64 / n as f64; self.add(x + r * t.cos(), y + r * t.sin()); }
    }
    pub fn close(&mut self) { if let Some(c) = self.closed.last_mut() { *c = true; } }
    pub fn poly(&mut self, p: impl IntoIterator<Item = (f64, f64)>) {
        for (i, (x, y)) in p.into_iter().enumerate() { if i == 0 { self.mv(x, y); } else { self.ln(x, y); } }
        self.close();
    }

    /// Diện tích phủ của đường đang có, ghi vào cov trong vùng area.
    fn cover(&mut self) -> bool {
        let (w, h) = (self.w, self.h);
        let Some([x0, y0, x1, y1]) = self.bounds(0.) else { return false };
        let row = w + 2;
        for y in y0..y1 { self.acc[y * row + x0..y * row + x1 + 2].fill(0.); }
        let (left, right) = (x0 as f32, x1 as f32);
        for s in &self.subs {
            let mut p = *s.last().unwrap();
            for &q in s {
                let (a, b, dir) = if p[1] < q[1] { (p, q, 1.) } else { (q, p, -1.) };
                p = q;
                if a[1] == b[1] || b[1] <= 0. || a[1] >= h as f32 { continue; }
                let slope = (b[0] - a[0]) / (b[1] - a[1]);
                let mut x = if a[1] < 0. { a[0] - a[1] * slope } else { a[0] };
                for y in a[1].max(0.) as usize..h.min(b[1].ceil() as usize) {
                    let dy = (y as f32 + 1.).min(b[1]) - (y as f32).max(a[1]);
                    let next = x + slope * dy;
                    let d = dy * dir;
                    let (l, r) = if x < next { (x, next) } else { (next, x) };
                    let (l, r) = (l.clamp(left, right), r.clamp(left, right));
                    x = next;
                    let acc = &mut self.acc[y * row..(y + 1) * row];
                    let (lf, rc) = (l.floor(), r.ceil());
                    let (li, ri) = (lf as usize, rc as usize);
                    if ri <= li + 1 {
                        let m = 0.5 * (l + r) - lf;
                        acc[li] += d - d * m; acc[li + 1] += d * m;
                    } else {
                        let s = 1. / (r - l);
                        let (f, e) = (l - lf, r - rc + 1.);
                        let (a0, am) = (0.5 * s * (1. - f) * (1. - f), 0.5 * s * e * e);
                        acc[li] += d * a0;
                        if ri == li + 2 { acc[li + 1] += d * (1. - a0 - am); }
                        else {
                            let a1 = s * (1.5 - f);
                            acc[li + 1] += d * (a1 - a0);
                            for v in &mut acc[li + 2..ri - 1] { *v += d * s; }
                            acc[ri - 1] += d * (1. - a1 - (ri - li - 3) as f32 * s - am);
                        }
                        acc[ri] += d * am;
                    }
                }
            }
        }
        for y in y0..y1 {
            let mut sum = 0f32;
            for (c, a) in self.cov[y * w + x0..y * w + x1].iter_mut().zip(&self.acc[y * row + x0..]) { sum += a; *c = (sum.abs().min(1.) * 255. + 0.5) as u8; }
        }
        self.area = [x0, y0, x1, y1];
        true
    }
    fn bounds(&self, pad: f32) -> Option<[usize; 4]> {
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for p in self.subs.iter().flatten() { b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]; }
        let lo = |v: f32, m: usize| ((v - pad).floor().max(0.) as usize).min(m);
        let hi = |v: f32, m: usize| ((v + pad).ceil().max(0.) as usize).min(m);
        let r = [lo(b[0], self.w), lo(b[1], self.h), hi(b[2], self.w), hi(b[3], self.h)];
        (r[0] < r[2] && r[1] < r[3]).then_some(r)
    }
    fn paint(&mut self, rgb: Rgb, alpha: f64) {
        let [x0, y0, x1, y1] = self.area;
        let a = (self.alpha.clamp(0., 1.) * alpha.clamp(0., 1.)) as f32;
        if a <= 0. { return; }
        let c = [(rgb >> 16 & 255) as f32, (rgb >> 8 & 255) as f32, (rgb & 255) as f32];
        for y in y0..y1 {
            for i in y * self.w + x0..y * self.w + x1 {
                let mut v = self.cov[i] as f32 / 255.;
                if v == 0. { continue; }
                if let Some(k) = &self.s.clip { v *= k[i] as f32 / 255.; }
                let v = v * a;
                if v >= 0.998 { self.px[i] = 0xff00_0000 | rgb; continue; }
                let (o, n) = (self.px[i], 1. - v);
                let f = |shift: u32, c: f32| ((c * v + (o >> shift & 255) as f32 * n + 0.5) as u32) << shift;
                self.px[i] = f(24, 255.) | f(16, c[0]) | f(8, c[1]) | f(0, c[2]);
            }
        }
    }
    pub fn fill(&mut self, rgb: Rgb, alpha: f64) { if self.cover() { self.paint(rgb, alpha); } }
    /// Tô theo công thức: `f` nhận toạ độ điểm ảnh (gốc trên trái) và trả về màu cùng độ đậm. Làm được mọi kiểu chuyển màu, hoạ tiết, ánh sáng, ảnh cắt theo hình.
    pub fn shade(&mut self, f: impl Fn(f64, f64) -> (Rgb, f64)) {
        if !self.cover() { return }
        let [x0, y0, x1, y1] = self.area;
        for y in y0..y1 { for x in x0..x1 {
            let i = y * self.w + x;
            let mut v = self.cov[i] as f64 / 255.;
            if v == 0. { continue }
            if let Some(k) = &self.s.clip { v *= k[i] as f64 / 255.; }
            let (rgb, a) = f(x as f64 + 0.5, y as f64 + 0.5);
            let v = v * a.clamp(0., 1.) * self.alpha.clamp(0., 1.);
            let (o, mut out) = (self.px[i], 0);
            for (s, c) in [(24, 255), (16, rgb >> 16 & 255), (8, rgb >> 8 & 255), (0, rgb & 255)] { out |= ((c as f64 * v + (o >> s & 255) as f64 * (1. - v) + 0.5) as u32) << s; }
            self.px[i] = out;
        } }
    }
    pub fn clip(&mut self) {
        let mut m = vec![0u8; self.w * self.h];
        if self.cover() {
            let [x0, y0, x1, y1] = self.area;
            for y in y0..y1 { for i in y * self.w + x0..y * self.w + x1 { m[i] = self.s.clip.as_ref().map_or(self.cov[i], |k| (self.cov[i] as u32 * k[i] as u32 / 255) as u8); } }
        }
        self.s.clip = Some(Rc::new(m));
    }
    /// Nét viền đầu tròn, góc tròn: mỗi điểm ảnh lấy khoảng cách tới đoạn gần nhất.
    pub fn stroke(&mut self, rgb: Rgb, width: f64) {
        let m = &self.s.m;
        let r = (width * (m[0] * m[3] - m[1] * m[2]).abs().sqrt() / 2.) as f32;
        let Some([x0, y0, x1, y1]) = self.bounds(r + 1.) else { return };
        for y in y0..y1 { self.cov[y * self.w + x0..y * self.w + x1].fill(0); }
        for (s, &closed) in self.subs.iter().zip(&self.closed) {
            let n = s.len();
            for i in 0..if closed { n } else { n.max(2) - 1 } {
                let (a, b) = (s[i], s[(i + 1) % n]);
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let len = dx * dx + dy * dy;
                let lo = |p: f32, q: f32, m: usize| ((p.min(q) - r - 1.).floor().max(0.) as usize).min(m);
                let hi = |p: f32, q: f32, m: usize| ((p.max(q) + r + 1.).ceil().max(0.) as usize).min(m);
                for y in lo(a[1], b[1], y1)..hi(a[1], b[1], y1) {
                    let py = y as f32 + 0.5 - a[1];
                    for x in lo(a[0], b[0], x1)..hi(a[0], b[0], x1) {
                        let px = x as f32 + 0.5 - a[0];
                        let t = if len > 0. { ((px * dx + py * dy) / len).clamp(0., 1.) } else { 0. };
                        let e = (px - t * dx).hypot(py - t * dy);
                        let v = (e + 0.5).min(r) - (e - 0.5).max(-r);
                        if v > 0. { let c = &mut self.cov[y * self.w + x]; *c = (*c).max((v.min(1.) * 255. + 0.5) as u8); }
                    }
                }
            }
        }
        self.area = [x0, y0, x1, y1];
        self.paint(rgb, 1.);
    }
}
#[cfg(test)]
mod tests { use super::*;
    #[test] fn draws_free_shapes() {
        let mut p = Pen::new(40, 40);
        p.save(); p.translate(20., 20.); p.rotate(0.5);
        p.begin(); p.arc(0., 0., 10., 0., std::f64::consts::TAU); p.close(); p.fill(0xff8800, 1.);
        let area: u32 = p.px.iter().map(|v| v >> 24).sum();
        assert!((area as f64 / 255. - 314.2).abs() < 3., "{area}");
        p.stroke(0xffffff, 2.); p.restore();
        assert!(p.px[20 * 40 + 20] == 0xffff8800 && p.px[0] == 0 && p.px[20 * 40 + 10] & 255 > 200);
    }
    #[test] fn shades_by_formula() {
        let mut p = Pen::new(10, 10);
        p.begin(); p.poly([(0., 0.), (10., 0.), (10., 5.), (0., 5.)]);
        p.shade(|x, _| (((x / 10. * 255.) as u32) << 16, if x < 5. { 1. } else { 0.5 }));
        assert!(p.px[4] == 0xff72_0000 && p.px[9] >> 24 == 128 && p.px[95] == 0, "{:x} {:x}", p.px[4], p.px[9]);
    }
}
