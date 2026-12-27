//! Cửa sổ X11: trong suốt, không viền, tự vẽ. Chỉ chuyển sự kiện sang `stage`.
use super::x11::*;
use crate::{engine::json::V, os::unix::{edit::Move, heard, listen, stage::{self, Key}, FRONT, QUIT}, ui::app::{App, M}};
use std::{cell::{Cell, RefCell}, ffi::{c_int, c_long, c_ulong, c_void, CStr, CString}, ptr::{null, null_mut}};

extern "C" { fn poll(p: *mut [i32; 2], n: c_ulong, ms: c_int) -> c_int; fn setlocale(c: c_int, l: *const i8) -> *const i8; }
const ATOMS: [&str; 17] = ["WM_PROTOCOLS", "WM_DELETE_WINDOW", "_MOTIF_WM_HINTS", "_NET_WM_NAME", "UTF8_STRING", "CLIPBOARD", "TARGETS", "_NET_WM_MOVERESIZE", "_NET_SUPPORTING_WM_CHECK", "_NET_WORKAREA", "_NET_ACTIVE_WINDOW", "_GTK_FRAME_EXTENTS", "DAN", "ATOM", "CARDINAL", "WINDOW", "STRING"];
const PROTOCOLS: usize = 0; const DELETE: usize = 1; const MOTIF: usize = 2; const TITLE: usize = 3; const UTF8: usize = 4; const CLIP: usize = 5; const TARGETS: usize = 6; const MOVE: usize = 7; const WM: usize = 8; const WORK: usize = 9; const ACTIVE: usize = 10; const EDGES: usize = 11; const DROP: usize = 12; const ATOM: usize = 13; const CARD: usize = 14; const WINDOW: usize = 15; const STR: usize = 16;

struct Win { x: X, d: P, w: Id, root: Id, screen: c_int, visual: P, depth: u32, gc: P, ic: P, atoms: Vec<Id>, size: (i32, i32), scale: f32, cursors: [Id; 3], cursor: usize, clip: String, press: (i32, i32, u32) }
thread_local! { static WIN: RefCell<Option<Win>> = const { RefCell::new(None) }; static AT: Cell<(i32, i32)> = Cell::default(); }
fn with<T>(f: impl FnOnce(&mut Win) -> T) -> Option<T> { WIN.with(|w| w.borrow_mut().as_mut().map(f)) }
extern "C" fn ignore(_: P, _: P) -> c_int { 0 }
impl Win {
    /// Đọc một thuộc tính của cửa sổ.
    unsafe fn prop(&self, w: Id, a: usize, kind: Id) -> Vec<u8> {
        let (mut t, mut bits, mut n, mut rest, mut p) = (0, 0, 0, 0, null_mut());
        if (self.x.XGetWindowProperty)(self.d, w, self.atoms[a], 0, 1 << 22, 0, kind, &mut t, &mut bits, &mut n, &mut rest, &mut p) != 0 || p.is_null() { return vec![] }
        let size = match bits { 32 => size_of::<c_long>(), 16 => 2, _ => 1 }; // "32 bit" của Xlib là c_long
        let v = std::slice::from_raw_parts(p, n as usize * size).to_vec();
        (self.x.XFree)(p as P);
        v
    }
    unsafe fn longs(&self, w: Id, a: usize, kind: usize) -> Vec<c_long> { self.prop(w, a, self.atoms[kind]).chunks_exact(size_of::<c_long>()).map(|b| c_long::from_ne_bytes(b.try_into().unwrap())).collect() }
    unsafe fn put(&self, a: usize, kind: Id, v: &[c_long]) { (self.x.XChangeProperty)(self.d, self.w, self.atoms[a], kind, 32, 0, v.as_ptr() as _, v.len() as c_int); }
    /// Nhờ trình quản lý cửa sổ một việc.
    unsafe fn ask(&self, what: usize, v: [c_long; 5]) { let mut e = Event::new(33); e.put(32, self.w); e.put(40, self.atoms[what]); e.put(48, 32i32); for (i, v) in v.into_iter().enumerate() { e.put(56 + i * 8, v) } (self.x.XSendEvent)(self.d, self.root, 0, 0x18_0000, &mut e); }
    unsafe fn work(&self) -> [c_long; 4] { let v = self.longs(self.root, WORK, CARD); if v.len() >= 4 && v[3] > 0 { [v[0], v[1], v[2], v[3]] } else { [0, 0, (self.x.XDisplayWidth)(self.d, self.screen) as c_long, (self.x.XDisplayHeight)(self.d, self.screen) as c_long] } }
    unsafe fn resize(&mut self, w: i32, h: i32) {
        self.size = (w, h);
        // Cỡ cố định; cờ: vị trí do app chọn, cỡ nhỏ nhất, cỡ lớn nhất.
        let mut hints = [0 as c_long; 10];
        let fields = [w, h, w, h];
        hints[0] = 1 | 16 | 32;
        let ints = hints.as_mut_ptr() as *mut c_int;
        for (i, v) in fields.into_iter().enumerate() { *ints.add(6 + i) = v }
        (self.x.XSetWMNormalHints)(self.d, self.w, hints.as_ptr());
        (self.x.XResizeWindow)(self.d, self.w, w as u32, h as u32);
    }
}
/// Những gì `stage` cần ở cửa sổ.
pub mod host {
    use super::*;
    pub const ARROW: usize = 0; pub const HAND: usize = 1; pub const TEXT: usize = 2;
    pub fn scale() -> f32 { with(|w| w.scale).unwrap_or(1.0) }
    pub fn room() -> i32 { with(|w| unsafe { w.work()[3] as i32 + (M * 2.0 * w.scale) as i32 }).unwrap_or(900) }
    pub fn present(px: &[u32], w: i32, h: i32) {
        with(|t| unsafe {
            if t.size != (w, h) { t.resize(w, h) }
            let img = (t.x.XCreateImage)(t.d, t.visual, t.depth, 2, 0, px.as_ptr(), w as u32, h as u32, 32, 0);
            if !img.is_null() { (t.x.XPutImage)(t.d, t.w, t.gc, img, 0, 0, 0, 0, w as u32, h as u32); (t.x.XFree)(img); }
            (t.x.XFlush)(t.d);
        });
    }
    pub fn cursor(k: usize) { with(|t| unsafe { if t.cursor != k { t.cursor = k; (t.x.XDefineCursor)(t.d, t.w, t.cursors[k]); } }); }
    pub fn small() { with(|t| unsafe { (t.x.XIconifyWindow)(t.d, t.w, t.screen) }); }
    /// Kéo cửa sổ: giao cho trình quản lý cửa sổ, nên dính mép và đổi màn hình như mọi app khác.
    pub fn drag() { with(|t| unsafe { (t.x.XUngrabPointer)(t.d, 0); t.ask(MOVE, [t.press.0 as c_long, t.press.1 as c_long, 8, t.press.2 as c_long, 1]); (t.x.XFlush)(t.d); }); }
    pub fn copy(s: String) { with(|t| unsafe { t.clip = s; (t.x.XSetSelectionOwner)(t.d, t.atoms[CLIP], t.w, 0); }); }
    /// Chữ trong khay nhớ tạm đến sau, ở sự kiện 31.
    pub fn paste() {
        let own = with(|t| unsafe { if (t.x.XGetSelectionOwner)(t.d, t.atoms[CLIP]) == t.w { return Some(t.clip.clone()) } (t.x.XConvertSelection)(t.d, t.atoms[CLIP], t.atoms[UTF8], t.atoms[DROP], t.w, 0); None }).flatten();
        if let Some(s) = own { stage::text(&s) }
    }
    pub fn caret(_: [f32; 4]) {}
}

/// Ngôn ngữ (vị trí trong `lang::CODES`) và sáng tối của máy, dùng cho lần mở đầu tiên.
pub fn system() -> (usize, bool) {
    let l = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|v| std::env::var(v).ok()).find(|v| !v.is_empty()).unwrap_or_default();
    let dark = std::process::Command::new("gsettings").args(["get", "org.gnome.desktop.interface", "color-scheme"]).stderr(std::process::Stdio::null()).output().is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("dark"));
    (match l.get(..2) { Some("zh") => 1, Some("ru") => 2, Some("vi") => 3, _ => 0 }, dark || std::env::var("GTK_THEME").is_ok_and(|t| t.ends_with("dark")))
}
unsafe fn open() -> Option<Win> {
    setlocale(6, c"".as_ptr() as _); // bộ gõ cần biết bảng mã của máy
    let x = X::load()?;
    let d = (x.XOpenDisplay)(null());
    if d.is_null() { return None }
    (x.XSetErrorHandler)(ignore);
    let (screen, root) = ((x.XDefaultScreen)(d), (x.XDefaultRootWindow)(d));
    // Có kiểu 32 bit thì cửa sổ trong suốt được, không thì góc và bóng nằm trên nền đen.
    let mut v: Visual = std::mem::zeroed();
    let (visual, depth) = if (x.XMatchVisualInfo)(d, screen, 32, 4, &mut v) != 0 { (v.visual, 32) } else { ((x.XDefaultVisual)(d, screen), (x.XDefaultDepth)(d, screen)) };
    // phím 1, chuột 4 8 40, vào ra 10 20, hiện 8000, cấu trúc 20000, con trỏ gõ 200000
    let a = Attrs { events: 0x1 | 0x4 | 0x8 | 0x40 | 0x10 | 0x20 | 0x8000 | 0x2_0000 | 0x20_0000, map: (x.XCreateColormap)(d, root, visual, 0), ..Default::default() };
    let w = (x.XCreateWindow)(d, root, 0, 0, 10, 10, 0, depth, 1, visual, 0x2 | 0x8 | 0x800 | 0x2000, &a);
    let atoms: Vec<Id> = ATOMS.iter().map(|n| (x.XInternAtom)(d, CString::new(*n).unwrap().as_ptr(), 0)).collect();
    let cursors = [68, 60, 152].map(|c| (x.XCreateFontCursor)(d, c));
    let dpi = { let r = (x.XResourceManagerString)(d); if r.is_null() { None } else { CStr::from_ptr(r).to_string_lossy().lines().find_map(|l| l.strip_prefix("Xft.dpi:")?.trim().parse::<f32>().ok()) } };
    let scale = dpi.map_or(1.0, |v| v / 96.0).clamp(1.0, 4.0);
    let gc = (x.XCreateGC)(d, w, 0, null_mut());
    let (name, id) = (CString::new(crate::NAME).unwrap(), CString::new(crate::ID).unwrap());
    (x.XStoreName)(d, w, name.as_ptr());
    (x.XSetClassHint)(d, w, &[id.as_ptr(), id.as_ptr()]);
    (x.XSetWMProtocols)(d, w, &mut [atoms[DELETE]] as *mut Id, 1);
    // Bộ gõ (IBus, Fcitx) qua XIM; không có thì vẫn gõ phím thường.
    (x.XSetLocaleModifiers)(c"".as_ptr() as _);
    let mut im = (x.XOpenIM)(d, null_mut(), null_mut(), null_mut());
    if im.is_null() { (x.XSetLocaleModifiers)(c"@im=none".as_ptr() as _); im = (x.XOpenIM)(d, null_mut(), null_mut(), null_mut()) }
    let ic = if im.is_null() { null_mut() } else { (x.XCreateIC)(im, c"inputStyle".as_ptr(), 0x408 as c_long, c"clientWindow".as_ptr(), w, c"focusWindow".as_ptr(), w, null::<c_void>()) };
    let t = Win { x, d, w, root, screen, visual, depth: depth as u32, gc, ic, atoms, size: (0, 0), scale, cursors, cursor: 9, clip: String::new(), press: (0, 0, 1) };
    (t.x.XChangeProperty)(d, w, t.atoms[TITLE], t.atoms[UTF8], 8, 0, crate::NAME.as_ptr(), crate::NAME.len() as c_int);
    t.put(MOTIF, t.atoms[MOTIF], &[2, 0, 0, 0, 0]); // không viền
    let m = (M * scale).round() as c_long;
    t.put(EDGES, t.atoms[CARD], &[m; 4]); // lề bóng không tính vào cửa sổ
    Some(t)
}
/// Phím theo mã của X11.
fn special(sym: c_ulong, word: bool) -> Option<Key> {
    Some(match sym {
        0xff0d | 0xff8d => Key::Enter, 0xff09 | 0xfe20 => Key::Tab, 0xff1b => Key::Esc, 0xff08 => Key::Back, 0xffff | 0xff9f => Key::Delete,
        0xff51 | 0xff96 => Key::Go(if word { Move::WordLeft } else { Move::Left }), 0xff53 | 0xff98 => Key::Go(if word { Move::WordRight } else { Move::Right }),
        0xff52 | 0xff97 => Key::Go(Move::Up), 0xff54 | 0xff99 => Key::Go(Move::Down),
        0xff50 | 0xff95 => Key::Go(if word { Move::Top } else { Move::Home }), 0xff57 | 0xff9c => Key::Go(if word { Move::Bottom } else { Move::End }),
        _ => return None,
    })
}
fn on_key(mut e: Event) {
    let (mut b, mut sym, mut got) = ([0u8; 512], 0, 0);
    let n = with(|t| unsafe { if t.ic.is_null() { (t.x.XLookupString)(&mut e, b.as_mut_ptr(), 512, &mut sym, null_mut()) } else { (t.x.Xutf8LookupString)(t.ic, &mut e, b.as_mut_ptr(), 512, &mut sym, &mut got) } }).unwrap_or(0);
    let state: u32 = e.get(80);
    let (shift, ctrl) = (state & 1 != 0, state & 4 != 0);
    if let Some(k) = special(sym, ctrl) { if ctrl && matches!(k, Key::Back | Key::Delete) { stage::erase(if k == Key::Back { Move::WordLeft } else { Move::WordRight }) } else { stage::key(k, shift || sym == 0xfe20); } return }
    if ctrl { if let Some(c) = char::from_u32(sym as u32) { stage::shortcut(c.to_ascii_lowercase()); } return }
    if state & 8 != 0 { return }
    if let Ok(s) = std::str::from_utf8(&b[..n.clamp(0, 512) as usize]) { if !s.is_empty() && !s.chars().any(char::is_control) { stage::text(s) } }
}
/// App khác xin chữ vừa chép.
fn give(e: &Event) {
    with(|t| unsafe {
        let (who, what, prop): (Id, Id, Id) = (e.get(40), e.get(56), e.get(64));
        let prop = if prop == 0 { what } else { prop };
        let ok = if what == t.atoms[TARGETS] { let l = [t.atoms[TARGETS], t.atoms[UTF8], t.atoms[STR]]; (t.x.XChangeProperty)(t.d, who, prop, t.atoms[ATOM], 32, 0, l.as_ptr() as _, 3); true }
            else if what == t.atoms[UTF8] || what == t.atoms[STR] { (t.x.XChangeProperty)(t.d, who, prop, what, 8, 0, t.clip.as_ptr(), t.clip.len() as c_int); true } else { false };
        let mut r = Event::new(31);
        r.put(32, who); r.put(40, e.get::<Id>(48)); r.put(48, what); r.put(56, if ok { prop } else { 0 }); r.put(64, e.get::<c_ulong>(72));
        (t.x.XSendEvent)(t.d, who, 0, 0, &mut r);
    });
}
/// true là phải đóng app.
fn on(e: Event) -> bool {
    let at = |e: &Event| (e.get::<i32>(64) as f32, e.get::<i32>(68) as f32);
    match e.get::<i32>(0) {
        2 => on_key(e),
        4 => { let (p, b) = (at(&e), e.get::<u32>(84)); match b { 1 => { with(|t| t.press = (e.get(72), e.get(76), 1)); stage::down(p.0, p.1, e.get::<u32>(80) & 1 != 0) } 4 => stage::wheel(48.0), 5 => stage::wheel(-48.0), _ => {} } }
        5 if e.get::<u32>(84) == 1 => stage::up(),
        6 => { let p = at(&e); stage::moved(p.0, p.1) }
        8 => stage::left(),
        9 => { with(|t| unsafe { if !t.ic.is_null() { (t.x.XSetICFocus)(t.ic) } }); stage::active(true) }
        10 => { with(|t| unsafe { if !t.ic.is_null() { (t.x.XUnsetICFocus)(t.ic) } }); stage::active(false) }
        12 if e.get::<i32>(56) == 0 => stage::frame(),
        22 => { with(|t| unsafe { let (mut x, mut y, mut c) = (0, 0, 0); (t.x.XTranslateCoordinates)(t.d, t.w, t.root, 0, 0, &mut x, &mut y, &mut c); AT.set((x, y)) }); }
        30 => give(&e),
        31 if e.get::<Id>(56) != 0 => { let s = with(|t| unsafe { let b = t.prop(t.w, DROP, 0); (t.x.XDeleteProperty)(t.d, t.w, t.atoms[DROP]); String::from_utf8_lossy(&b).into_owned() }).unwrap_or_default(); stage::text(&s) }
        33 => return with(|t| e.get::<Id>(40) == t.atoms[PROTOCOLS] && e.get::<Id>(56) == t.atoms[DELETE]) == Some(true),
        _ => {}
    }
    stage::quitting()
}
/// Mở cửa sổ và chạy tới khi đóng. Trả về cấu hình cần lưu.
pub fn run(make: impl FnOnce() -> App) -> Option<V> {
    let pipe = listen();
    let Some(w) = (unsafe { open() }) else { super::place::say("Không mở được màn hình X11.", false); return None };
    WIN.with(|t| *t.borrow_mut() = Some(w));
    stage::start(make());
    let (w, h) = stage::size();
    let want = stage::spot();
    let fd = with(|t| unsafe {
        let a = t.work();
        let m = (M * t.scale) as i32;
        let fit = |at: i32, n: i32, a: i32, b: i32| at.min(b - n).max(a);
        let (l, u, r, b) = (a[0] as i32, a[1] as i32, (a[0] + a[2]) as i32, (a[1] + a[3]) as i32);
        let p = want.unwrap_or(((l + r - w) / 2, (u + b - h) / 2));
        let p = (fit(p.0, w, l - m, r + m), fit(p.1, h, u - m, b + m));
        t.resize(w, h);
        (t.x.XMoveWindow)(t.d, t.w, p.0, p.1);
        AT.set(p);
        (t.x.XMapRaised)(t.d, t.w);
        (t.x.XMoveWindow)(t.d, t.w, p.0, p.1);
        (t.x.XFlush)(t.d);
        (t.x.XConnectionNumber)(t.d)
    })?;
    'all: loop {
        // Lấy hết sự kiện đang chờ rồi mới ngủ.
        while let Some(mut e) = with(|t| unsafe { if (t.x.XPending)(t.d) == 0 { return None } let mut e = Event([0; 24]); (t.x.XNextEvent)(t.d, &mut e); Some(e) }).flatten() {
            if with(|t| unsafe { (t.x.XFilterEvent)(&mut e, 0) }) != Some(0) { continue }
            if on(e) { break 'all }
        }
        stage::tick();
        with(|t| unsafe { (t.x.XFlush)(t.d) });
        if with(|t| unsafe { (t.x.XPending)(t.d) }) != Some(0) { continue }
        let ms = stage::wait().map_or(-1, |d| d.as_millis() as c_int + 1);
        let mut f = [[fd, 1], [pipe, 1]]; // 1: có gì để đọc
        unsafe { poll(f.as_mut_ptr(), 2, ms) };
        if f[0][1] >> 16 & 0x18 != 0 { break } // màn hình đã đóng
        if f[1][1] >> 16 != 0 {
            let l = heard(pipe);
            if l.contains(&QUIT) { break }
            if l.contains(&FRONT) { with(|t| unsafe { (t.x.XMapRaised)(t.d, t.w); t.ask(ACTIVE, [1, 0, 0, 0, 0]); (t.x.XFlush)(t.d); }); }
            if stage::drain() { break }
        }
    }
    let end = stage::finish(AT.get());
    WIN.with(|t| if let Some(t) = t.borrow_mut().take() { unsafe { (t.x.XDestroyWindow)(t.d, t.w); (t.x.XCloseDisplay)(t.d); } });
    end
}
