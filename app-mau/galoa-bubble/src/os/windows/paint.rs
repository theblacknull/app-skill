//! Lớp vẽ của Windows. Máy khác chỉ cần một tệp có cùng `Gfx` và `Lay`.
//! Direct2D (CPU) và DirectWrite vẽ lên một ảnh trong suốt. Toạ độ theo đơn vị 96 dpi.
use super::api::*;
use crate::ui::geom::*;
use std::{collections::HashMap, ffi::c_void, ptr::{null, null_mut}};

#[link(name = "d2d1")] extern "system" { fn D2D1CreateFactory(t: u32, id: *const GUID, o: H, out: *mut H) -> i32; }
#[link(name = "dwrite")] extern "system" { fn DWriteCreateFactory(t: u32, id: *const GUID, out: *mut H) -> i32; }
pub unsafe fn f<T: Copy>(o: H, i: usize) -> T { std::mem::transmute_copy(&*(*(o as *const *const *const c_void)).add(i)) }
pub unsafe fn free(o: H) { if !o.is_null() { f::<unsafe extern "system" fn(H) -> u32>(o, 2)(o); } }

#[repr(C)] #[derive(Clone, Copy)] struct Pt(f32, f32);
#[repr(C)] struct Round { r: R, x: f32, y: f32 }
#[repr(C)] #[derive(Default)] struct Metrics { l: f32, t: f32, w: f32, wt: f32, h: f32, lw: f32, lh: f32, bidi: u32, lines: u32 }

/// Phông chữ tay của Galoa, nằm trong exe. Nạp một lần cho cả hai lớp vẽ; Windows quá cũ thì trả về null và dùng Segoe UI.
pub const HAND: [&[u8]; 2] = [include_bytes!("../../../assets/hand400.ttf"), include_bytes!("../../../assets/hand500.ttf")];
unsafe fn hand(dw: H) -> H {
    static SET: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    type Out = unsafe extern "system" fn(H, *mut H) -> i32;
    *SET.get_or_init(|| {
        let (mut d5, mut load, mut build, mut set, mut all) = (null_mut(), null_mut(), null_mut(), null_mut(), null_mut());
        if f::<unsafe extern "system" fn(H, *const GUID, *mut H) -> i32>(dw, 0)(dw, &GUID(0x958DB99A, 0xBE2A, 0x4F09, [0xAF, 0x7D, 0x65, 0x18, 0x98, 0x03, 0xD1, 0xD3]), &mut d5) != 0 { return 0 }
        if f::<Out>(d5, 44)(d5, &mut load) != 0 || f::<unsafe extern "system" fn(H, H) -> i32>(d5, 13)(d5, load) != 0 || f::<Out>(d5, 43)(d5, &mut build) != 0 { return 0 }
        for b in HAND {
            let mut file = null_mut();
            if f::<unsafe extern "system" fn(H, H, *const u8, u32, H, *mut H) -> i32>(load, 4)(load, d5, b.as_ptr(), b.len() as u32, null_mut(), &mut file) != 0 { return 0 }
            f::<unsafe extern "system" fn(H, H) -> i32>(build, 7)(build, file);
            free(file);
        }
        if f::<Out>(build, 6)(build, &mut set) != 0 || f::<unsafe extern "system" fn(H, H, *mut H) -> i32>(d5, 37)(d5, set, &mut all) != 0 { return 0 }
        free(set); free(build);
        all as usize // giữ tới khi thoát
    }) as H
}

/// Một đoạn chữ đã dàn dòng.
pub struct Lay { p: H, pub w: f32, pub h: f32 }
impl Drop for Lay { fn drop(&mut self) { unsafe { free(self.p) } } }
#[repr(C)] #[derive(Clone, Copy, Default)] struct Hit { at: u32, len: u32, x: f32, y: f32, w: f32, h: f32, bidi: u32, text: i32, cut: i32 }
impl Lay {
    /// Vị trí chữ (UTF-16) gần điểm này nhất, tính từ góc của khối chữ.
    pub fn at(&self, x: f32, y: f32) -> usize {
        let (mut after, mut inside, mut m) = (0i32, 0i32, Hit::default());
        unsafe { f::<unsafe extern "system" fn(H, f32, f32, *mut i32, *mut i32, *mut Hit) -> i32>(self.p, 64)(self.p, x, y, &mut after, &mut inside, &mut m); }
        (m.at + if after != 0 { m.len } else { 0 }) as usize
    }
    /// Các ô phủ đoạn chữ từ `a` tới `b`, mỗi dòng một ô, khi khối chữ đặt ở (x, y).
    pub fn cover(&self, a: usize, b: usize, x: f32, y: f32) -> Vec<R> {
        let (mut m, mut n) = (vec![Hit::default(); 256], 0u32);
        let ok = unsafe { f::<unsafe extern "system" fn(H, u32, u32, f32, f32, *mut Hit, u32, *mut u32) -> i32>(self.p, 66)(self.p, a as u32, (b - a) as u32, x, y, m.as_mut_ptr(), 256, &mut n) } == 0;
        if !ok { return vec![] }
        m[..n as usize].iter().map(|m| rc(m.x, m.y, m.w.max(3.0), m.h)).collect()
    }
    fn measure(&mut self) { let mut m = Metrics::default(); unsafe { f::<unsafe extern "system" fn(H, *mut Metrics) -> i32>(self.p, 60)(self.p, &mut m); } self.w = m.wt.ceil(); self.h = m.h.ceil(); }
}
/// Chỗ để vẽ lên, do cửa sổ đưa cho.
pub type Target = H;
pub struct Gfx { d2: H, dw: H, rt: H, brushes: HashMap<u32, H>, fonts: HashMap<Font, H>, icons: HashMap<&'static str, H>, dots: H, round: H }
impl Drop for Gfx { fn drop(&mut self) { unsafe { for b in self.brushes.values().chain(self.fonts.values()).chain(self.icons.values()) { free(*b) } for o in [self.dots, self.round, self.rt, self.dw, self.d2] { free(o) } } } }
impl Gfx {
    pub fn new(dpi: f32) -> Option<Gfx> {
        unsafe {
            let (mut d2, mut dw, mut rt) = (null_mut(), null_mut(), null_mut());
            if D2D1CreateFactory(0, &GUID(0x06152247, 0x6f50, 0x465a, [0x92, 0x45, 0x11, 0x8b, 0xfd, 0x3b, 0x60, 0x07]), null_mut(), &mut d2) != 0 { return None }
            DWriteCreateFactory(0, &GUID(0xb859ee5a, 0xd838, 0x4b5b, [0xa2, 0xe8, 0x1a, 0xdc, 0x7d, 0x93, 0xdb, 0x48]), &mut dw);
            #[repr(C)] struct Props { kind: u32, fmt: u32, alpha: u32, x: f32, y: f32, usage: u32, min: u32 }
            let p = Props { kind: 1, fmt: 87, alpha: 1, x: dpi, y: dpi, usage: 0, min: 0 };
            f::<unsafe extern "system" fn(H, *const Props, *mut H) -> i32>(d2, 16)(d2, &p, &mut rt);
            if dw.is_null() || rt.is_null() { for o in [rt, dw, d2] { free(o) } return None }
            #[repr(C)] struct Style { start: u32, end: u32, dash: u32, join: u32, miter: f32, kind: u32, off: f32 }
            let mut round = null_mut();
            f::<unsafe extern "system" fn(H, *const Style, *const f32, u32, *mut H) -> i32>(d2, 11)(d2, &Style { start: 2, end: 2, dash: 2, join: 2, miter: 4.0, kind: 0, off: 0.0 }, null(), 0, &mut round);
            f::<unsafe extern "system" fn(H, u32)>(rt, 34)(rt, 2); // khử răng cưa kiểu xám: ClearType không chạy được trên nền trong suốt
            Some(Gfx { d2, dw, rt, brushes: HashMap::new(), fonts: HashMap::new(), icons: HashMap::new(), dots: null_mut(), round })
        }
    }
    pub fn begin(&mut self, dc: Target, w: i32, h: i32) -> bool {
        unsafe {
            if f::<unsafe extern "system" fn(H, H, *const RECT) -> i32>(self.rt, 57)(self.rt, dc, &RECT { l: 0, t: 0, r: w, b: h }) != 0 { return false }
            f::<unsafe extern "system" fn(H)>(self.rt, 48)(self.rt);
            f::<unsafe extern "system" fn(H, *const [f32; 4])>(self.rt, 47)(self.rt, &[0.0; 4]);
            true
        }
    }
    pub fn end(&mut self) -> bool { unsafe { f::<unsafe extern "system" fn(H, H, H) -> i32>(self.rt, 49)(self.rt, null_mut(), null_mut()) == 0 } }
    fn brush(&mut self, c: u32) -> H { self.pure(tint(c, theme())) }
    fn pure(&mut self, c: u32) -> H {
        let rt = self.rt;
        *self.brushes.entry(c).or_insert_with(|| unsafe { let mut b = null_mut(); f::<unsafe extern "system" fn(H, *const [f32; 4], H, *mut H) -> i32>(rt, 8)(rt, &rgba(c), null_mut(), &mut b); b })
    }
    fn font(&mut self, k: Font) -> H {
        let dw = self.dw;
        *self.fonts.entry(k).or_insert_with(|| unsafe {
            let mut o = null_mut();
            let set = if k.face == 2 { null_mut() } else { hand(dw) };
            let face = if k.face == 2 { "Arial" } else if set.is_null() { "Segoe UI" } else { "Galoa Hand" };
            f::<unsafe extern "system" fn(H, P, H, u32, u32, u32, f32, P, *mut H) -> i32>(dw, 15)(dw, wide(face).as_ptr(), set, [400, 500, 700][k.face as usize], 0, 5, k.size as f32, wide("vi").as_ptr(), &mut o);
            o
        })
    }
    pub fn lay(&mut self, s: &str, k: Font, w: f32) -> Lay {
        let (t, ft, mut p): (Vec<u16>, _, _) = (s.encode_utf16().collect(), self.font(k), null_mut());
        unsafe { f::<unsafe extern "system" fn(H, P, u32, H, f32, f32, *mut H) -> i32>(self.dw, 18)(self.dw, if t.is_empty() { [0u16].as_ptr() } else { t.as_ptr() }, t.len() as u32, ft, w.max(1.0), 1e6, &mut p); }
        let mut l = Lay { p, w: 0.0, h: 0.0 };
        l.measure();
        l
    }
    pub fn draw(&mut self, l: &Lay, x: f32, y: f32, c: u32) { let b = self.brush(c); unsafe { f::<unsafe extern "system" fn(H, Pt, H, H, u32)>(self.rt, 28)(self.rt, Pt(x, y), l.p, b, 4) } }
    /// Một dòng căn giữa theo chiều dọc, dài quá thì "…". Trả về bề rộng chữ.
    pub fn line(&mut self, s: &str, k: Font, r: R, c: u32) -> f32 {
        let l = self.lay(s, k, r.w());
        unsafe {
            if self.dots.is_null() { let ft = self.font(k); f::<unsafe extern "system" fn(H, H, *mut H) -> i32>(self.dw, 20)(self.dw, ft, &mut self.dots); }
            f::<unsafe extern "system" fn(H, u32) -> i32>(l.p, 5)(l.p, 1);
            f::<unsafe extern "system" fn(H, *const [u32; 3], H) -> i32>(l.p, 9)(l.p, &[1, 0, 0], self.dots);
        }
        let mut l = l;
        l.measure();
        self.draw(&l, r.x, r.y + (r.h() - l.h) / 2.0, c);
        l.w.min(r.w())
    }
    pub fn mid(&mut self, s: &str, k: Font, r: R, c: u32) { let l = self.lay(s, k, 4000.0); self.draw(&l, r.x + (r.w() - l.w) / 2.0, r.y + (r.h() - l.h) / 2.0, c) }
    pub fn fill(&mut self, r: R, rad: f32, c: u32) { let b = self.brush(c); unsafe { f::<unsafe extern "system" fn(H, *const Round, H)>(self.rt, 19)(self.rt, &Round { r, x: rad, y: rad }, b) } }
    /// Như `fill` nhưng giữ đúng màu, không đổi theo theme.
    pub fn dye(&mut self, r: R, rad: f32, c: u32) { let b = self.pure(c); unsafe { f::<unsafe extern "system" fn(H, *const Round, H)>(self.rt, 19)(self.rt, &Round { r, x: rad, y: rad }, b) } }
    pub fn frame(&mut self, r: R, rad: f32, c: u32) { let b = self.brush(c); unsafe { f::<unsafe extern "system" fn(H, *const Round, H, f32, H)>(self.rt, 18)(self.rt, &Round { r: r.pad(0.5), x: rad, y: rad }, b, 1.0, null_mut()) } }
    /// Biểu tượng SVG 24x24, cỡ `size`, nằm giữa `r`.
    pub fn icon(&mut self, name: &'static str, size: f32, r: R, c: u32) {
        let (b, d2, rt, k) = (self.brush(c), self.d2, self.rt, size / 24.0);
        let g = *self.icons.entry(name).or_insert_with(|| unsafe { shape(d2, icon_path(name)) });
        unsafe {
            let set = f::<unsafe extern "system" fn(H, *const [f32; 6])>(rt, 30);
            set(rt, &[k, 0.0, 0.0, k, r.x + (r.w() - size) / 2.0, r.y + (r.h() - size) / 2.0]);
            f::<unsafe extern "system" fn(H, H, H, f32, H)>(rt, 22)(rt, g, b, 2.0, self.round);
            set(rt, &[1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        }
    }
    /// Như `icon` nhưng tô kín hình, giữ đúng màu.
    pub fn solid(&mut self, d: &'static str, size: f32, r: R, c: u32) {
        let (b, d2, rt, k) = (self.pure(c), self.d2, self.rt, size / 24.0);
        let g = *self.icons.entry(d).or_insert_with(|| unsafe { shape(d2, d) });
        unsafe {
            let set = f::<unsafe extern "system" fn(H, *const [f32; 6])>(rt, 30);
            set(rt, &[k, 0.0, 0.0, k, r.x + (r.w() - size) / 2.0, r.y + (r.h() - size) / 2.0]);
            f::<unsafe extern "system" fn(H, H, H, H)>(rt, 23)(rt, g, b, null_mut());
            f::<unsafe extern "system" fn(H, H, H, f32, H)>(rt, 22)(rt, g, b, 0.8, self.round);
            set(rt, &[1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        }
    }
    /// Dán ảnh vuông `n` điểm (đã nhân sẵn độ trong) vào `r`.
    pub fn image(&mut self, px: &[u32], n: u32, r: R) { self.photo(px, n, n, r) }
    /// Dán ảnh `w` x `h` điểm vào `r`.
    pub fn photo(&mut self, px: &[u32], w: u32, h: u32, r: R) {
        #[repr(C)] struct Size(u32, u32);
        #[repr(C)] struct Props { fmt: u32, alpha: u32, x: f32, y: f32 }
        unsafe {
            let mut b = null_mut();
            if f::<unsafe extern "system" fn(H, Size, *const u32, u32, *const Props, *mut H) -> i32>(self.rt, 4)(self.rt, Size(w, h), px.as_ptr(), w * 4, &Props { fmt: 87, alpha: 1, x: 96.0, y: 96.0 }, &mut b) != 0 { return }
            f::<unsafe extern "system" fn(H, H, *const R, f32, u32, *const R)>(self.rt, 26)(self.rt, b, &r, 1.0, 1, null());
            free(b);
        }
    }
    pub fn clip(&mut self, r: R) { unsafe { f::<unsafe extern "system" fn(H, *const R, u32)>(self.rt, 45)(self.rt, &r, 1) } }
    pub fn unclip(&mut self) { unsafe { f::<unsafe extern "system" fn(H)>(self.rt, 46)(self.rt) } }
}
unsafe fn shape(d2: H, d: &str) -> H {
    #[repr(C)] struct Arc { to: Pt, w: f32, h: f32, rot: f32, cw: u32, large: u32 }
    let (mut g, mut s, mut open): (H, H, bool) = (null_mut(), null_mut(), false);
    f::<unsafe extern "system" fn(H, *mut H) -> i32>(d2, 10)(d2, &mut g);
    f::<unsafe extern "system" fn(H, *mut H) -> i32>(g, 17)(g, &mut s);
    let end = f::<unsafe extern "system" fn(H, u32)>(s, 8);
    let begin = f::<unsafe extern "system" fn(H, Pt, u32)>(s, 5);
    let mut last = Pt(0.0, 0.0);
    for c in svg(d) {
        if !open && !matches!(c, Cmd::Move(..) | Cmd::Close) { begin(s, last, 0); open = true }
        match c {
            Cmd::Move(x, y) => { if open { end(s, 0) } last = Pt(x, y); begin(s, last, 0); open = true }
            Cmd::Line(x, y) => f::<unsafe extern "system" fn(H, Pt)>(s, 10)(s, Pt(x, y)),
            Cmd::Curve(v) => f::<unsafe extern "system" fn(H, *const [f32; 6])>(s, 11)(s, &v),
            Cmd::Arc(v) => f::<unsafe extern "system" fn(H, *const Arc)>(s, 14)(s, &Arc { to: Pt(v[5], v[6]), w: v[0], h: v[1], rot: v[2], cw: v[4] as u32, large: v[3] as u32 }),
            Cmd::Close => if open { end(s, 1); open = false },
        }
    }
    if open { end(s, 0) }
    f::<unsafe extern "system" fn(H) -> i32>(s, 9)(s);
    free(s);
    g
}
