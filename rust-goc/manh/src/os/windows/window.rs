//! Phần Windows: cửa sổ trong suốt tự vẽ, chuột, phím, ô nhập. Đưa ảnh App vẽ lên màn hình và chuyển thao tác vào App.
use super::api::*;
use crate::{engine::json::V, ui::{app::{Act, App, M}, lang}};
use std::{cell::{Cell, RefCell}, ptr::{null, null_mut}, sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicUsize, Ordering::SeqCst}};

static WND: AtomicUsize = AtomicUsize::new(0);
static OLD: AtomicIsize = AtomicIsize::new(0);
static WOKEN: AtomicBool = AtomicBool::new(false);
static TONE: [AtomicU32; 2] = [AtomicU32::new(0), AtomicU32::new(0)]; // nền và chữ của ô nhập
const M_WAKE: u32 = 0x8001;
const M_KEY: u32 = 0x8002; // 1 Enter, 2 Esc, 3 Tab, 4 Shift+Tab
#[derive(Default)] struct Canvas { dc: usize, bmp: usize, bits: usize, size: (i32, i32) }
thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static CANVAS: RefCell<Canvas> = RefCell::default();
    /// Góc trên trái của cửa sổ, theo điểm ảnh màn hình.
    static AT: Cell<(i32, i32)> = Cell::default();
    /// Đang kéo: chuột cách góc cửa sổ bao nhiêu.
    static DRAG: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
}
fn wnd() -> H { WND.load(SeqCst) as H }
/// None khi App đang bận: Windows hay gọi lồng `proc` ngay trong lúc ta gọi nó.
fn with<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> { APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f)) }
/// Luồng khác báo có tin mới; nhiều lần liền nhau chỉ vẽ một lần.
pub fn wake() { if !WOKEN.swap(true, SeqCst) { unsafe { PostMessageW(wnd(), M_WAKE, 0, 0); } } }
/// GDI xếp màu ngược (BGR).
fn ink(c: u32) -> u32 { (c & 255) << 16 | c & 0xff00 | c >> 16 & 255 }

/// Ô nhập là EDIT gốc của Windows: gõ tiếng Việt, chọn, dán, hoàn tác đều có sẵn. Cửa sổ trong suốt không chứa được ô con nên nó là cửa sổ riêng do cửa sổ chính sở hữu.
pub struct Edit { h: H, line: Cell<i32>, font: Cell<usize>, seen: Cell<Option<RECT>> }
impl Edit {
    pub fn new() -> Edit {
        unsafe {
            let h = CreateWindowExW(0x80, wide("EDIT").as_ptr(), null(), 0x8000_0000 | 0x4 | 0x40, 0, 0, 10, 10, wnd(), null_mut(), GetModuleHandleW(null()), null_mut());
            OLD.store(SetWindowLongPtrW(h, -4, edit_proc as *const () as isize), SeqCst);
            Edit { h, line: Cell::new(20), font: Cell::new(0), seen: Cell::default() }
        }
    }
    pub fn font(&self, s: f32) {
        unsafe {
            let f = CreateFontW(-(15.0 * s).round() as i32, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 4, 0, wide("Segoe UI").as_ptr());
            SendMessageW(self.h, 0x30, f as usize, 1);
            DeleteObject(self.font.replace(f as usize) as H);
            let (dc, mut m) = (GetDC(self.h), [0; 16]);
            let old = SelectObject(dc, f);
            GetTextMetricsW(dc, &mut m);
            SelectObject(dc, old);
            ReleaseDC(self.h, dc);
            self.line.set(m[0]);
        }
    }
    /// Chiều cao (điểm ảnh) vừa số dòng đang có, trong khoảng cho phép.
    pub fn height(&self, min: i32, max: i32) -> f32 { unsafe { ((SendMessageW(self.h, 0xBA, 0, 0) as i32).clamp(min, max) * self.line.get()) as f32 } }
    pub fn text(&self) -> String { unsafe { let n = GetWindowTextLengthW(self.h); let mut b = vec![0u16; n as usize + 1]; GetWindowTextW(self.h, b.as_mut_ptr(), n + 1); unwide(b.as_ptr()).replace("\r\n", "\n") } }
    pub fn set(&self, s: &str) { unsafe { SetWindowTextW(self.h, wide(s.replace("\r\n", "\n").replace('\n', "\r\n")).as_ptr()); } }
    pub fn focus(&self) { unsafe { SetForegroundWindow(self.h); SetFocus(self.h); } }
    /// Màu nền và chữ theo giao diện.
    pub fn tone(&self, bg: u32, fg: u32) { if TONE[0].swap(bg, SeqCst) != bg || TONE[1].swap(fg, SeqCst) != fg { self.redraw() } }
    pub fn redraw(&self) { unsafe { InvalidateRect(self.h, null(), 1); } }
    fn place(&self, r: Option<RECT>) {
        let was = self.seen.replace(r);
        if was == r { return }
        // Ẩn hay hiện thì chuyển con trỏ theo, để phím bấm luôn tới đúng chỗ.
        if r.is_none() && unsafe { GetFocus() } == self.h { unsafe { SetFocus(wnd()); } }
        let back = was.is_none() && unsafe { GetFocus() } == wnd();
        unsafe { match r { Some(r) => { SetWindowPos(self.h, null_mut(), r.l, r.t, r.r - r.l, r.b - r.t, 0x4 | 0x10 | 0x40); } None => { ShowWindow(self.h, 0); } } }
        if back { unsafe { SetFocus(self.h); } }
    }
}
unsafe extern "system" fn edit_proc(h: H, m: u32, w: usize, l: isize) -> isize {
    let old = OLD.load(SeqCst);
    let enter = w == 0x0D && GetKeyState(0x10) >= 0; // Shift+Enter là xuống dòng
    match m {
        // Chữ gợi ý khi ô trống.
        0x0F if GetWindowTextLengthW(h) == 0 => {
            let r = CallWindowProcW(old, h, m, w, l);
            let (dc, mut b) = (GetDC(h), RECT::default());
            GetClientRect(h, &mut b);
            let f = SelectObject(dc, SendMessageW(h, 0x31, 0, 0) as H);
            SetBkMode(dc, 1);
            SetTextColor(dc, ink(0x8a8a8a));
            b.l += 1;
            DrawTextW(dc, wide(lang::t(lang::HINT)).as_ptr(), -1, &mut b, 0x8820);
            SelectObject(dc, f);
            ReleaseDC(h, dc);
            return r;
        }
        0x100 if enter => { if l >> 30 & 1 == 0 { PostMessageW(wnd(), M_KEY, 1, 0); } return 0 }
        0x100 if w == 0x1B => { PostMessageW(wnd(), M_KEY, 2, 0); return 0 }
        0x100 if w == 9 => { PostMessageW(wnd(), M_KEY, if GetKeyState(0x10) < 0 { 4 } else { 3 }, 0); return 0 }
        0x100 if w == 0x41 && GetKeyState(0x11) < 0 => { SendMessageW(h, 0xB1, 0, -1); return 0 }
        0x102 if matches!(w, 0x1B | 1 | 9) || enter => return 0,
        0x10 => { PostMessageW(wnd(), 0x10, 0, 0); return 0 }
        _ => {}
    }
    CallWindowProcW(old, h, m, w, l)
}

fn work_area(p: (i32, i32)) -> RECT { unsafe { let mut m: MONITOR = std::mem::zeroed(); m.cb = size_of::<MONITOR>() as u32; GetMonitorInfoW(MonitorFromPoint(POINT { x: p.0, y: p.1 }, 2), &mut m); m.work } }
/// Đẩy đoạn dài `n` bắt đầu ở `at` vào trong [a, b]; không vừa thì giữ mép đầu, nên thanh trên luôn với tới được.
fn fit(at: i32, n: i32, a: i32, b: i32) -> i32 { at.min(b - n).max(a) }
/// Ảnh 32 bit có kênh trong suốt để giao diện vẽ lên.
pub unsafe fn sheet(dc: H, w: i32, h: i32) -> (H, *mut u32) {
    let info = BITMAPINFO { cb: 40, w, h: -h, planes: 1, bits: 32, comp: 0, size: 0, x: 0, y: 0, used: 0, imp: 0, c: [0] };
    let mut bits = null_mut();
    let b = CreateDIBSection(null_mut(), &info, 0, &mut bits, null_mut(), 0);
    SelectObject(dc, b);
    (b, bits)
}
/// Vẽ lại cả cửa sổ. Chỉ gọi khi có gì đổi; App trả về số mili giây tới lần vẽ sau nếu đang có chuyển động.
fn frame() { show(true) }
fn show(redraw: bool) {
    let h = wnd();
    let Some(next) = with(|a| unsafe {
        let s = GetDpiForWindow(h).max(96) as f32 / 96.0;
        let px = |v: f32| (v * s).round() as i32;
        let (area, at, m) = (work_area(AT.get()), AT.get(), px(M));
        let (w, t) = a.size(s, (area.b - area.t) as f32 / s);
        let size = POINT { x: px(w), y: px(t) };
        // Lề bóng được phép ra ngoài mép màn hình, phần nhìn thấy thì không.
        let pos = POINT { x: fit(at.0, size.x, area.l - m, area.r + m), y: fit(at.1, size.y, area.t - m, area.b + m) };
        CANVAS.with(|c| {
            let c = &mut *c.borrow_mut();
            let fresh = c.size != (size.x, size.y);
            if fresh {
                if c.dc == 0 { c.dc = CreateCompatibleDC(null_mut()) as usize }
                let (b, bits) = sheet(c.dc as H, size.x, size.y);
                DeleteObject(c.bmp as H);
                (c.bmp, c.bits, c.size) = (b as usize, bits as usize, (size.x, size.y));
            }
            // Chỉ dời chỗ thì không vẽ lại.
            let next = if (redraw || fresh) && c.bits != 0 { Some(a.paint(std::slice::from_raw_parts_mut(c.bits as *mut u32, (size.x * size.y) as usize), size.x, size.y)) } else { None };
            // Vị trí, cỡ và hình đổi trong cùng một lệnh nên cửa sổ không giật.
            UpdateLayeredWindow(h, null_mut(), &pos, &size, c.dc as H, &POINT::default(), 0, &[0, 0, 255, 1], 2);
            a.edit.place(a.place.map(|r| RECT { l: pos.x + px(r.x), t: pos.y + px(r.y), r: pos.x + px(r.r), b: pos.y + px(r.b) }));
            if DRAG.get().is_none() { AT.set((pos.x, pos.y)) }
            next
        })
    }) else { return };
    unsafe { match next { Some(Some(ms)) => { SetTimer(h, 1, ms, null_mut()); } Some(None) => { KillTimer(h, 1); } None => {} } }
}
fn click(a: Act) {
    if a == Act::Small { unsafe { ShowWindow(wnd(), 6); } return }
    if with(|x| { x.act(a); x.quit }) == Some(true) { unsafe { DestroyWindow(wnd()); } return }
    frame();
}
fn key(k: usize) {
    match k {
        1 => click(Act::Send),
        2 => { with(|a| a.escape()); frame() }
        _ => { let out = with(|a| a.tab(k == 4)); frame(); unsafe { if out == Some(true) { with(|a| a.edit.focus()); } else { SetFocus(wnd()); } } }
    }
}
/// Lỗi trong app không được văng qua ranh giới của Windows.
unsafe extern "system" fn proc(h: H, m: u32, w: usize, l: isize) -> isize { std::panic::catch_unwind(|| handle(h, m, w, l)).unwrap_or(0) }
unsafe fn handle(h: H, m: u32, w: usize, l: isize) -> isize {
    let raw = POINT { x: (l & 0xffff) as i16 as i32, y: (l >> 16) as i16 as i32 };
    let hit = || with(|a| { a.mouse = (raw.x as f32 / a.s, raw.y as f32 / a.s); a.hit() }).unwrap_or(Act::Nothing);
    match m {
        0x113 => { frame(); return 0 }
        M_WAKE => { WOKEN.store(false, SeqCst); if with(|a| { a.drain(); a.quit }) == Some(true) { DestroyWindow(h); } else { frame() } return 0 }
        M_KEY => { key(w); return 0 }
        0x100 => { match w { 9 => key(if GetKeyState(0x10) < 0 { 4 } else { 3 }), 0x1B => key(2), 0x0D | 0x20 => if let Some(a) = with(|a| a.press()) { click(a) }, _ => {} } return 0 }
        0x111 if w >> 16 == 0x400 => { frame(); return 0 } // chữ vừa đổi, chưa vẽ: chỉnh khung trước để chữ không nhảy
        0x133 => {
            thread_local! { static B: Cell<(u32, usize)> = const { Cell::new((1, 0)) }; }
            let (bg, fg) = (ink(TONE[0].load(SeqCst)), ink(TONE[1].load(SeqCst)));
            if B.get().0 != bg { let old = B.replace((bg, CreateSolidBrush(bg) as usize)); DeleteObject(old.1 as H); }
            SetTextColor(w as H, fg);
            SetBkColor(w as H, bg);
            return B.get().1 as isize;
        }
        0x21 => return 3, // bấm vào khung không lấy mất con trỏ của ô nhập
        0x201 => {
            with(|a| a.calm());
            match hit() { Act::Nothing => {} Act::Grip => { let (mut p, o) = (raw, AT.get()); ClientToScreen(h, &mut p); DRAG.set(Some((p.x - o.0, p.y - o.1))); SetCapture(h); } a => click(a) }
            return 0;
        }
        0x200 => {
            if let Some(d) = DRAG.get() { let mut p = raw; ClientToScreen(h, &mut p); AT.set((p.x - d.0, p.y - d.1)); show(false); return 0 }
            let was = with(|a| a.hit());
            let now = hit();
            SetCursor(LoadCursorW(null_mut(), if matches!(now, Act::Nothing | Act::Grip) { 32512 } else { 32649 } as P));
            TrackMouseEvent(&mut TRACK { cb: size_of::<TRACK>() as u32, flags: 2, h, t: 0 });
            if was != Some(now) { frame() }
            return 0;
        }
        0x202 | 0x215 => { if DRAG.replace(None).is_some() { if m == 0x202 { ReleaseCapture(); } frame() } return 0 }
        0x2A3 => { with(|a| a.mouse = (-1.0, -1.0)); frame(); return 0 }
        0x20A => { with(|a| a.wheel((w >> 16) as i16 as f32 * 0.5)); frame(); return 0 }
        0x20 if l & 0xffff == 1 => return 1,
        0x2E0 | 0x7E => { frame(); return 0 } // đổi tỉ lệ hoặc màn hình
        2 => { with(|a| a.stay(AT.get())); PostQuitMessage(0); return 0 }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}
/// Ngôn ngữ (vị trí trong `lang::CODES`) và sáng tối của máy, dùng cho lần mở đầu tiên.
pub fn system() -> (usize, bool) {
    unsafe {
        let (mut v, mut n) = (1u32, 4u32);
        RegGetValueW(0x80000001u32 as i32 as isize, wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(), wide("AppsUseLightTheme").as_ptr(), 0x10, null_mut(), &mut v as *mut _ as _, &mut n);
        (match GetUserDefaultUILanguage() & 0x3ff { 0x04 => 1, 0x19 => 2, 0x2A => 3, _ => 0 }, v == 0)
    }
}
/// Mở cửa sổ và chạy tới khi đóng. Trả về cấu hình cần lưu.
pub fn run(make: impl FnOnce() -> App) -> Option<V> {
    unsafe {
        SetProcessDpiAwarenessContext(-4);
        let (inst, name) = (GetModuleHandleW(null()), wide(crate::ID));
        RegisterClassW(&WNDCLASS { style: 0, proc, ce: 0, we: 0, inst, icon: LoadIconW(inst, 1 as P), cursor: null_mut(), bg: null_mut(), menu: null(), name: name.as_ptr() });
        // 0x80000 trong suốt từng điểm ảnh, 0x40000 có trên thanh tác vụ. App nổi thì thay 0x40000 bằng 0x80 | 0x8.
        let h = CreateWindowExW(0x80000 | 0x40000, name.as_ptr(), wide(crate::NAME).as_ptr(), 0x800A_0000, 0, 0, 10, 10, null_mut(), null_mut(), inst, null_mut());
        WND.store(h as usize, SeqCst);
        APP.with(|a| *a.borrow_mut() = Some(make()));
        let (r, s) = (work_area((0, 0)), GetDpiForWindow(h).max(96) as f32 / 96.0);
        AT.set(with(|a| a.spot().unwrap_or_else(|| { let (w, t) = a.size(s, (r.b - r.t) as f32 / s); ((r.l + r.r - (w * s) as i32) / 2, (r.t + r.b - (t * s) as i32) / 2) })).unwrap_or_default());
        frame();
        ShowWindow(h, 5);
        with(|a| a.edit.focus());
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 { TranslateMessage(&m); DispatchMessageW(&m); }
        APP.with(|a| a.borrow_mut().take()).map(|a| a.config())
    }
}
#[cfg(test)]
mod tests { use super::fit;
    #[test] fn never_leaves_the_top() { assert_eq!((fit(-50, 300, 0, 1000), fit(900, 300, 0, 1000), fit(500, 1200, 0, 1000), fit(300, 300, 0, 1000)), (0, 700, 0, 300)) }
}
