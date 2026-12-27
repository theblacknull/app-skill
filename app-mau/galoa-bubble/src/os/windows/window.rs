//! Phần Windows: cửa sổ trong suốt, ô nhập, hộp chọn tệp.
//! Ô nhập là ô EDIT gốc của Windows đặt đè lên hình vẽ, nên bộ gõ tiếng Việt chạy như trong mọi app và chữ không nhảy.
use super::{api::*, install, paint::HAND, picture::paste};
use crate::ui::{app::{Act, App, BOX, FIELD, INK}, geom::*};
use std::{cell::{Cell, RefCell}, ptr::{null, null_mut}, sync::atomic::{AtomicBool, AtomicIsize, AtomicUsize, Ordering::SeqCst}};

static WND: AtomicUsize = AtomicUsize::new(0);
static OLD: AtomicIsize = AtomicIsize::new(0);
static WOKEN: AtomicBool = AtomicBool::new(false);
const M_WAKE: u32 = 0x8001;
const M_KEY: u32 = 0x8002; // 1 Enter, 2 Esc, 3 Enter ở ô sửa chữ trong ảnh
const CUES: [&str; 2] = ["Nhập tin nhắn…", "Chữ trong ảnh"];
/// Quả cầu cách mép màn hình ít nhất chừng này, để nút đóng luôn bấm được.
const EDGE: f32 = 8.0;
#[derive(Default)] struct Canvas { dc: usize, bmp: usize, size: (i32, i32) }
#[derive(Clone, Copy, Default)] struct Drag { on: bool, panel: bool, moved: bool, from: (i32, i32), at: (i32, i32) }
thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static CANVAS: RefCell<Canvas> = RefCell::default();
    static DRAG: Cell<Drag> = Cell::default();
    /// Đang kéo thanh cuộn của ô nhập.
    static BAR: Cell<bool> = const { Cell::new(false) };
    /// Đang kéo một chữ hay hình trong ảnh.
    static PULL: Cell<bool> = const { Cell::new(false) };
    /// Đang rê chọn chữ trong tin nhắn.
    static MARK: Cell<bool> = const { Cell::new(false) };
    /// Góc dưới phải của quả cầu hoặc khung chat, và góc trên trái phần nhìn thấy, theo điểm ảnh màn hình.
    static AT: Cell<(i32, i32)> = Cell::default();
    static SHOWN: Cell<(i32, i32)> = Cell::default();
    /// Góc trên trái của khung chat trên màn hình, và chỗ bảng ảnh đứng sau khi một trong hai bị kéo.
    static HOME: Cell<(i32, i32)> = Cell::default();
    static PIN: Cell<Option<(i32, i32)>> = const { Cell::new(None) };
}
fn wnd() -> H { WND.load(SeqCst) as H }
fn with<T>(f: impl FnOnce(&mut App) -> T) -> Option<T> { APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f)) }
/// Báo có tin mới từ luồng khác; nhiều lần liền nhau chỉ vẽ một lần.
pub fn wake() { if !WOKEN.swap(true, SeqCst) { unsafe { PostMessageW(wnd(), M_WAKE, 0, 0); } } }
/// Màu GDI (đảo thứ tự) theo theme.
fn ink(c: u32) -> u32 { let c = tint(c, theme()); (c & 255) << 16 | c & 0xff00 | c >> 16 & 255 }
pub fn focus_main() { unsafe { SetForegroundWindow(wnd()); SetFocus(wnd()); } }

pub struct Edit { h: H, line: Cell<i32>, font: Cell<usize>, seen: Cell<(RECT, Option<RECT>, bool)> }
impl Edit {
    fn new(id: usize) -> Edit {
        unsafe {
            // Cửa sổ trong suốt không chứa được ô con, nên ô nhập là cửa sổ riêng do nó sở hữu.
            let h = CreateWindowExW(0x80, wide("EDIT").as_ptr(), null(), 0x8000_0000 | 0x4 | 0x40, 0, 0, 10, 10, wnd(), null_mut(), GetModuleHandleW(null()), null_mut());
            SetWindowLongPtrW(h, -21, id as isize);
            OLD.store(SetWindowLongPtrW(h, -4, edit_proc as *const () as isize), SeqCst);
            SendMessageW(h, 0xC5, 1 << 20, 0);
            if id == 0 { DragAcceptFiles(h, 1) }
            Edit { h, line: Cell::new(20), font: Cell::new(0), seen: Cell::default() }
        }
    }
    pub fn font(&self, s: f32) {
        unsafe {
            static HAS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            let hand = *HAS.get_or_init(|| { let mut n = 0; !AddFontMemResourceEx(HAND[0].as_ptr(), HAND[0].len() as u32, null_mut(), &mut n).is_null() });
            let f = CreateFontW(-(14.0 * s).round() as i32, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 4, 0, wide(if hand { "Galoa Hand" } else { "Segoe UI" }).as_ptr());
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
    pub fn lines(&self) -> i32 { unsafe { SendMessageW(self.h, 0xBA, 0, 0) as i32 } }
    /// Chiều cao (điểm ảnh) vừa số dòng đang có, trong khoảng cho phép.
    pub fn height(&self, min: i32, max: i32) -> f32 { (self.lines().clamp(min, max) * self.line.get()) as f32 }
    pub fn text(&self) -> String { unsafe { let n = GetWindowTextLengthW(self.h); let mut b = vec![0u16; n as usize + 1]; GetWindowTextW(self.h, b.as_mut_ptr(), n + 1); unwide(b.as_ptr()).replace("\r\n", "\n") } }
    pub fn set(&self, s: &str) { unsafe { SetWindowTextW(self.h, wide(s.replace("\r\n", "\n").replace('\n', "\r\n")).as_ptr()); } }
    /// Phần chữ đang thấy trong ô cao `h` điểm ảnh: đã cuộn tới đâu (0 tới 1) và thấy được bao nhiêu; None nếu thấy hết.
    pub fn seen_part(&self, h: f32) -> Option<(f32, f32)> {
        let (all, can) = (self.lines(), (h / self.line.get() as f32).round() as i32);
        let top = unsafe { SendMessageW(self.h, 0xCE, 0, 0) } as f32;
        (all > can).then(|| ((top / (all - can) as f32).min(1.0), can as f32 / all as f32))
    }
    /// Cuộn sao cho dòng đầu tiên thấy được ở `part` (0 tới 1) quãng đường.
    fn scroll_to(&self, part: f32) {
        let (r, ..) = self.seen.get();
        let most = (self.lines() - (r.b - r.t) / self.line.get().max(1)).max(0);
        unsafe { let top = SendMessageW(self.h, 0xCE, 0, 0); SendMessageW(self.h, 0xB6, 0, (part.clamp(0.0, 1.0) * most as f32).round() as isize - top); }
    }
    /// Đưa con trỏ về cuối chữ.
    pub fn end(&self) { unsafe { let n = GetWindowTextLengthW(self.h); SendMessageW(self.h, 0xB1, n as usize, n as isize); SendMessageW(self.h, 0xB7, 0, 0); } }
    /// Chọn hết chữ.
    pub fn all(&self) { unsafe { SendMessageW(self.h, 0xB1, 0, -1); } }
    pub fn focus(&self) { unsafe { SetForegroundWindow(self.h); SetFocus(self.h); } }
    /// Đặt ô vào `r` (màn hình); phần bị menu `hole` che thì khoét đi để chữ còn lại đứng yên.
    fn place(&self, r: RECT, hole: Option<RECT>) {
        let now = (r, hole, true);
        let was = self.seen.replace(now);
        if was == now { return }
        unsafe {
            let (w, h) = (r.r - r.l, r.b - r.t);
            if hole != was.1 || hole.is_some() {
                let rgn = hole.map_or(null_mut(), |o| { let (a, b) = (CreateRectRgn(0, 0, w, h), CreateRectRgn(o.l - r.l, o.t - r.t, o.r - r.l, o.b - r.t)); CombineRgn(a, a, b, 4); DeleteObject(b); a });
                SetWindowRgn(self.h, rgn, 1);
            }
            SetWindowPos(self.h, null_mut(), r.l, r.t, w, h, 0x4 | 0x10 | 0x40);
            // Ô vừa cao thêm: kéo dòng đầu về lại chỗ cũ nếu mọi dòng đều vừa.
            if self.lines() * self.line.get() <= h { SendMessageW(self.h, 0xB6, 0, -999); }
        }
    }
    /// Vẽ lại sau khi đổi theme.
    pub fn redraw(&self) { unsafe { InvalidateRect(self.h, null(), 1); } }
    fn hide(&self) { let (r, o, on) = self.seen.get(); if on { self.seen.set((r, o, false)); unsafe { ShowWindow(self.h, 0); } } }
}
unsafe extern "system" fn edit_proc(h: H, m: u32, w: usize, l: isize) -> isize {
    let old = OLD.load(SeqCst);
    let id = GetWindowLongPtrW(h, -21) as usize;
    let enter = w == 0x0D && GetKeyState(0x10) >= 0;
    match m {
        0x0F if GetWindowTextLengthW(h) == 0 => {
            let r = CallWindowProcW(old, h, m, w, l);
            let (dc, mut b) = (GetDC(h), RECT::default());
            GetClientRect(h, &mut b);
            let f = SelectObject(dc, SendMessageW(h, 0x31, 0, 0) as H);
            SetBkMode(dc, 1);
            SetTextColor(dc, ink(0x8a8a8a));
            b.l += 1;
            DrawTextW(dc, wide(CUES[id]).as_ptr(), -1, &mut b, 0x8820);
            SelectObject(dc, f);
            ReleaseDC(h, dc);
            return r;
        }
        0x100 if enter => { if l >> 30 & 1 == 0 { PostMessageW(wnd(), M_KEY, 1 + id * 2, 0); } return 0 }
        0x100 if w == 0x1B => { PostMessageW(wnd(), M_KEY, 2, 0); return 0 }
        // Đang chọn chữ trong tin nhắn thì Ctrl+C chép chữ đó.
        0x100 if w == 0x43 && GetKeyState(0x11) < 0 && with(|a| a.copy_pick()) == Some(true) => { frame(); return 0 }
        0x100 if w == 0x41 && GetKeyState(0x11) < 0 => { SendMessageW(h, 0xB1, 0, -1); return 0 }
        // Lăn chuột: mỗi nấc hai dòng, dừng khi hết chữ.
        0x20A => {
            thread_local! { static REST: Cell<i32> = const { Cell::new(0) }; }
            let (all, n) = (SendMessageW(h, 0xBA, 0, 0), REST.get() + (w >> 16) as i16 as i32);
            REST.set(n % 60);
            let (mut b, mut m, dc) = (RECT::default(), [0; 16], GetDC(h));
            let f = SelectObject(dc, SendMessageW(h, 0x31, 0, 0) as H);
            GetTextMetricsW(dc, &mut m);
            SelectObject(dc, f);
            ReleaseDC(h, dc);
            GetClientRect(h, &mut b);
            let top = SendMessageW(h, 0xCE, 0, 0);
            let to = (top - (n / 60) as isize).clamp(0, (all - (b.b / m[0].max(1)) as isize).max(0));
            if to != top { SendMessageW(h, 0xB6, 0, to - top); PostMessageW(wnd(), 0x113, 1, 0); }
            return 0;
        }
        0x233 => { dropped(w as H); return 0 }
        0x302 if id == 0 && pasted(h) => return 0,
        0x102 if matches!(w, 0x1B | 1 | 9) || enter => return 0,
        0x10 => { PostMessageW(wnd(), 0x10, 0, 0); return 0 }
        _ => {}
    }
    CallWindowProcW(old, h, m, w, l)
}

unsafe fn listed(d: H) -> String { (0..DragQueryFileW(d, u32::MAX, null_mut(), 0)).map(|i| { let mut b = vec![0u16; DragQueryFileW(d, i, null_mut(), 0) as usize + 1]; DragQueryFileW(d, i, b.as_mut_ptr(), b.len() as u32); unwide(b.as_ptr()) }).collect::<Vec<_>>().join("\n") }
/// Đưa chữ, hoặc một tệp, vào bộ nhớ tạm.
pub fn copy(s: &str, file: bool) -> bool {
    let mut b: Vec<u16> = vec![];
    // Danh sách tệp có phần đầu 20 byte: chỗ bắt đầu tên, rồi cờ chữ rộng ở cuối.
    if file { b.extend([20, 0, 0, 0, 0, 0, 0, 0, 1, 0]); b.extend(s.encode_utf16()); b.extend([0, 0]) } else { b.extend(s.replace("\r\n", "\n").replace('\n', "\r\n").encode_utf16()); b.push(0) }
    unsafe {
        if OpenClipboard(wnd()) == 0 { return false }
        EmptyClipboard();
        let m = GlobalAlloc(2, b.len() * 2);
        let p = GlobalLock(m) as *mut u16;
        let ok = !p.is_null() && { std::ptr::copy_nonoverlapping(b.as_ptr(), p, b.len()); GlobalUnlock(m); !SetClipboardData(if file { 15 } else { 13 }, m).is_null() };
        CloseClipboard();
        ok
    }
}
/// Tệp được kéo thả vào.
unsafe fn dropped(d: H) { let l = listed(d); DragFinish(d); with(|a| a.add(&l)); frame() }
/// Dán tệp hoặc ảnh chụp màn hình; true nếu đã nhận, chữ thì để ô nhập tự dán.
unsafe fn pasted(h: H) -> bool {
    let l = if IsClipboardFormatAvailable(15) != 0 { if OpenClipboard(h) == 0 { return false } let d = GetClipboardData(15); let l = if d.is_null() { String::new() } else { listed(d) }; CloseClipboard(); l }
    else if IsClipboardFormatAvailable(13) == 0 && IsClipboardFormatAvailable(2) != 0 {
        let d = crate::engine::chats::dir().join("tep");
        let to = d.join(format!("anh-{}.png", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_millis())));
        if std::fs::create_dir_all(&d).is_err() || !paste(h, &to) { return false }
        to.display().to_string()
    } else { return false };
    if l.is_empty() { return false }
    with(|a| a.add(&l));
    frame();
    true
}
fn work_area(p: (i32, i32)) -> RECT { unsafe { let mut m: MONITOR = std::mem::zeroed(); m.cb = std::mem::size_of::<MONITOR>() as u32; GetMonitorInfoW(MonitorFromPoint(POINT { x: p.0, y: p.1 }, 2), &mut m); m.work } }
/// Đẩy một đoạn dài `n` kết thúc ở `end` vào trong [a, b]; không vừa thì ưu tiên mép đầu, nên mép trên không bao giờ ra ngoài màn hình.
fn fit(end: i32, n: i32, a: i32, b: i32) -> i32 { end.min(b).max(a + n) }

fn frame() {
    let h = wnd();
    let Some(next) = with(|a| unsafe {
        let (at, s) = (AT.get(), GetDpiForWindow(h).max(96) as f32 / 96.0);
        let (px, edge) = (|v: f32| (v * s).round() as i32, if a.is_chat() { 0.0 } else { EDGE });
        let area = work_area((at.0 - px(20.0), at.1 - px(20.0)));
        let mut sh = a.measure(s, (area.b - area.t) as f32 / s - 8.0);
        let (vw, vh, e) = (px(sh.w), px(sh.h), px(edge));
        let (right, bottom) = (fit(at.0, vw, area.l + e, area.r - e), fit(at.1, vh, area.t + e, area.b - e));
        let free = |n: i32| n as f32 / s;
        let at = (right - vw, bottom - vh);
        HOME.set(at);
        if !a.has_board() { PIN.set(None) }
        a.dock(&mut sh, [free(at.0 - area.l), free(at.1 - area.t), free(area.r - right), free(area.b - bottom)], PIN.get().map(|p| (free(p.0 - at.0), free(p.1 - at.1))));
        let g = sh.gap.map(px);
        SHOWN.set((right, bottom));
        let pos = POINT { x: right - vw - g[0], y: bottom - vh - g[1] };
        let size = POINT { x: vw + g[0] + g[2], y: vh + g[1] + g[3] };
        CANVAS.with(|c| {
            let c = &mut *c.borrow_mut();
            if c.size != (size.x, size.y) {
                if c.dc == 0 { c.dc = CreateCompatibleDC(null_mut()) as usize }
                let info = BITMAPINFO { cb: 40, w: size.x, h: -size.y, planes: 1, bits: 32, comp: 0, size: 0, x: 0, y: 0, used: 0, imp: 0, c: [0] };
                let mut bits = null_mut();
                let b = CreateDIBSection(null_mut(), &info, 0, &mut bits, null_mut(), 0);
                SelectObject(c.dc as H, b);
                DeleteObject(c.bmp as H);
                (c.bmp, c.size) = (b as usize, (size.x, size.y));
            }
            let next = a.paint(c.dc as H, c.size, g[0] as f32 / s, g[1] as f32 / s, &sh);
            // Vị trí, cỡ và hình đổi trong cùng một lệnh nên khung không giật.
            UpdateLayeredWindow(h, null_mut(), &pos, &size, c.dc as H, &POINT::default(), 0, &[0, 0, 255, 1], 2);
            let on = |r: R| RECT { l: pos.x + px(r.x), t: pos.y + px(r.y), r: pos.x + px(r.r), b: pos.y + px(r.b) };
            for (i, e) in a.edits.iter().enumerate() { match a.places.iter().find(|p| p.0 == i) { Some(p) => {
                // Bảng ảnh kéo đè lên ô nhập thì khoét chỗ bị che.
                let over = a.panel().filter(|_| i == 0).map(|r| rc(r.x + g[0] as f32 / s, r.y + g[1] as f32 / s, r.w(), r.h())).filter(|r| r.x < p.1.r && r.r > p.1.x && r.y < p.1.b && r.b > p.1.y);
                e.place(on(p.1), a.hole.or(over).map(on))
            } None => e.hide() } }
            next
        })
    }) else { return };
    unsafe { SetTimer(h, 1, next, null_mut()); }
}

/// Hộp thoại của Windows: có `name` là chọn chỗ lưu ảnh, không thì chọn một ảnh có sẵn. `any` là chọn tệp loại nào cũng được, nhiều tệp thì mỗi dòng một tệp.
fn pick(name: Option<String>, any: bool) -> Option<String> {
    unsafe {
        let (mut b, mut o): (Vec<u16>, OPENFILE) = (vec![0; 32768], std::mem::zeroed());
        let kinds = wide(if name.is_some() { "PNG\0*.png\0JPG\0*.jpg\0" } else if any { "Tất cả\0*.*\0" } else { "Ảnh\0*.png;*.jpg;*.jpeg;*.webp;*.bmp\0" });
        let (dir, ext) = (wide(install::downloads().unwrap_or_default()), wide("png"));
        (o.cb, o.owner, o.filter, o.file, o.nfile) = (std::mem::size_of::<OPENFILE>() as u32, wnd(), kinds.as_ptr(), b.as_mut_ptr(), b.len() as u32);
        let ok = if let Some(n) = name {
            for (i, c) in n.encode_utf16().enumerate() { *o.file.add(i) = c }
            (o.dir, o.ext, o.flags) = (dir.as_ptr(), ext.as_ptr(), 0x8080a);
            GetSaveFileNameW(&mut o)
        } else { o.flags = 0x81808 | if any { 0x200 } else { 0 }; GetOpenFileNameW(&mut o) };
        (ok != 0).then(|| files(&b))
    }
}
/// Kết quả hộp chọn: một đường dẫn, hoặc thư mục rồi tới tên từng tệp, cách nhau bằng số 0.
fn files(b: &[u16]) -> String {
    let l: Vec<String> = b.split(|c| *c == 0).take_while(|x| !x.is_empty()).map(String::from_utf16_lossy).collect();
    match &l[..] { [dir, names @ ..] if !names.is_empty() => names.iter().map(|n| format!("{}\\{n}", dir.trim_end_matches('\\'))).collect::<Vec<_>>().join("\n"), _ => l.concat() }
}
/// Cuộn ô nhập theo chỗ chuột trên thanh cuộn.
fn slide(y: i32) {
    with(|a| if let Some(r) = a.places.iter().find(|p| p.0 == 0).map(|p| p.1) { let v = y as f32 / a.s - r.y; a.edits[0].scroll_to((v - 9.0) / (r.h() - 18.0).max(1.0)) });
    frame();
}
fn click(a: Act) {
    if a == Act::Quit { unsafe { DestroyWindow(wnd()); } return }
    match with(|x| x.asks(&a)).flatten() { Some(n) => { let p = pick(n, a == Act::File); with(|x| x.picked(a, p)); } None => { with(|x| x.act(a)); } }
    frame();
}

unsafe extern "system" fn proc(h: H, m: u32, w: usize, l: isize) -> isize { std::panic::catch_unwind(|| handle(h, m, w, l)).unwrap_or(0) }
unsafe fn handle(h: H, m: u32, w: usize, l: isize) -> isize {
    let raw = POINT { x: (l & 0xffff) as i16 as i32, y: (l >> 16) as i16 as i32 };
    let pt = |a: &App| (raw.x as f32 / a.s, raw.y as f32 / a.s);
    match m {
        0x233 => { dropped(w as H); return 0 }
        0x113 => { frame(); return 0 }
        M_WAKE => { WOKEN.store(false, SeqCst); with(|a| a.drain()); frame(); with(|a| a.aim()); return 0 }
        M_KEY => { if w != 2 { with(|a| a.act(if w == 1 { Act::Send } else { Act::Write })); } else { with(|a| a.escape()); } frame(); return 0 }
        // Chữ vừa đổi mà chưa vẽ: chỉnh khung trước để chữ hiện ra đúng chỗ ngay.
        0x111 if w >> 16 == 0x400 && GetWindowLongPtrW(l as H, -21) == 0 => { if with(|a| a.typed()) == Some(true) { frame() } return 0 }
        0x111 if w >> 16 == 0x400 => { with(|a| a.retyped()); return 0 }
        0x133 => {
            thread_local! { static B: RefCell<std::collections::HashMap<u32, H>> = RefCell::default(); }
            let c = ink([BOX, FIELD][(GetWindowLongPtrW(l as H, -21) > 0) as usize]);
            SetTextColor(w as H, ink(INK));
            SetBkColor(w as H, c);
            return B.with(|b| *b.borrow_mut().entry(c).or_insert_with(|| CreateSolidBrush(c))) as isize;
        }
        0x100 if w == 0x43 && GetKeyState(0x11) < 0 => { with(|a| a.copy_pick()); frame(); return 0 }
        0x100 if w == 0x1B => { with(|a| if a.is_chat() { a.escape() }); frame(); return 0 }
        0x100 if (w == 0x0D || w == 0x20) && with(|a| !a.is_chat()) == Some(true) => { click(Act::Open); return 0 }
        0x21 => return 3, // bấm vào khung không lấy mất con trỏ của ô nhập
        0x20 if l & 0xffff == 1 => return 1,
        0x201 => {
            let mut p = raw;
            ClientToScreen(h, &mut p);
            let a = with(|a| { let p = pt(a); a.hit(p) });
            if !matches!(a, Some(Act::Word(_) | Act::Copy)) { with(|a| a.unpick()); }
            if let Some(Act::Word(i)) = a { MARK.set(true); SetCapture(h); with(|a| { let p = pt(a); a.mark(i, p) }); frame() }
            else if a == Some(Act::Bar) { BAR.set(true); SetCapture(h); slide(raw.y) }
            else if a == Some(Act::Canvas) { PULL.set(true); SetCapture(h); with(|a| { let p = pt(a); a.shut_menu(); a.press(p) }); frame() }
            else if matches!(a, Some(Act::Grip | Act::Open)) {
                // Bảng ảnh và khung chat kéo riêng: kéo cái này thì cái kia đứng yên.
                let (o, side) = (HOME.get(), with(|a| a.panel().map(|r| (r, a.s))).flatten());
                let at = side.map(|(r, s)| (o.0 + (r.x * s).round() as i32, o.1 + (r.y * s).round() as i32));
                let on = side.zip(at).is_some_and(|((r, s), q)| rc(q.0 as f32, q.1 as f32, r.w() * s, r.h() * s).has((p.x as f32, p.y as f32)));
                DRAG.set(Drag { on: true, panel: on, moved: false, from: (p.x, p.y), at: if on { at.unwrap() } else { SHOWN.get() } });
                if at.is_some() { PIN.set(at) }
                SetCapture(h);
            }
            else if let Some(a) = a { click(a) }
            return 0;
        }
        // Chuột phải vào ảnh: menu nhanh.
        0x205 => { with(|a| { let p = pt(a); if a.hit(p) == Act::Canvas { a.press(p); a.drop(); a.pop(p) } else { a.offer(p) } }); frame(); return 0 }
        0x200 => {
            if BAR.get() { slide(raw.y); return 0 }
            if MARK.get() { with(|a| { let p = pt(a); a.stretch(p) }); frame(); return 0 }
            if PULL.get() { with(|a| { let p = pt(a); a.pull(p) }); frame(); return 0 }
            let mut d = DRAG.get();
            if d.on {
                let mut p = raw;
                ClientToScreen(h, &mut p);
                let (dx, dy) = (p.x - d.from.0, p.y - d.from.1);
                d.moved |= dx.abs().max(dy.abs()) > 4;
                DRAG.set(d);
                if d.moved { let to = (d.at.0 + dx, d.at.1 + dy); if d.panel { PIN.set(Some(to)) } else { AT.set(to) } frame() }
                return 0;
            }
            let a = with(|a| { let p = pt(a); a.hit(p) }).unwrap_or(Act::Nothing);
            SetCursor(LoadCursorW(null_mut(), if matches!(a, Act::Word(_)) { 32513 } else if matches!(a, Act::Grip | Act::Nothing) { 32512 } else { 32649 } as P));
            TrackMouseEvent(&mut TRACK { cb: std::mem::size_of::<TRACK>() as u32, flags: 2, h, t: 0 });
            return 0;
        }
        0x202 | 0x215 => {
            if PULL.replace(false) { if m == 0x202 { ReleaseCapture(); } with(|a| a.drop()); frame(); with(|a| a.aim()); return 0 }
            if MARK.replace(false) { if m == 0x202 { ReleaseCapture(); with(|a| { let p = pt(a); a.marked(p) }); } frame(); return 0 }
            if BAR.replace(false) { if m == 0x202 { ReleaseCapture(); } return 0 }
            let d = DRAG.replace(Drag::default());
            if m == 0x202 && d.on {
                ReleaseCapture();
                if d.moved { if d.panel { if let Some((r, s)) = with(|a| a.panel().map(|r| (r, a.s))).flatten() { let o = HOME.get(); PIN.set(Some((o.0 + (r.x * s).round() as i32, o.1 + (r.y * s).round() as i32))) } } else { AT.set(SHOWN.get()) } } else if with(|a| a.is_chat()) == Some(false) { click(Act::Open) } else { with(|a| a.shut_menu()); }
            }
            return 0;
        }
        0x2A3 => { with(|a| a.mouse = (-1.0, -1.0)); }
        0x20A => { with(|a| a.wheel((w >> 16) as i16 as f32 * 0.5)); frame(); return 0 }
        0x2E0 | 0x7E => { frame(); return 0 }
        2 => { with(|a| { a.leave(); a.keep() }); PostQuitMessage(0); return 0 }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}
/// Mở tệp bằng chương trình mặc định của máy.
pub fn open(f: &str) { unsafe { ShellExecuteW(null_mut(), null(), wide(f).as_ptr(), null(), null(), 1); } }
pub fn run() {
    unsafe {
        SetProcessDpiAwarenessContext(-4);
        CoInitializeEx(null_mut(), 2);
        if install::handle() { return }
        let (inst, name) = (GetModuleHandleW(null()), wide("GaloaBubble"));
        RegisterClassW(&WNDCLASS { style: 0, proc, ce: 0, we: 0, inst, icon: null_mut(), cursor: null_mut(), bg: null_mut(), menu: null(), name: name.as_ptr() });
        // Trong suốt từng điểm ảnh, không có trên thanh tác vụ.
        let h = CreateWindowExW(0x80000 | 0x80 | 0x8, name.as_ptr(), wide("Galoa").as_ptr(), 0x8000_0000, 0, 0, 10, 10, null_mut(), null_mut(), inst, null_mut());
        WND.store(h as usize, SeqCst);
        DragAcceptFiles(h, 1);
        let app = App::new([Edit::new(0), Edit::new(1)]);
        APP.with(|a| *a.borrow_mut() = Some(app));
        let (r, s) = (work_area((0, 0)), GetDpiForWindow(h) as f32 / 96.0);
        AT.set((r.r - (24.0 * s) as i32, r.b - (24.0 * s) as i32));
        frame();
        ShowWindow(h, 8);
        // Vừa cài xong: mở khung chat luôn.
        if install::fresh() { click(Act::Open) }
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 { TranslateMessage(&m); DispatchMessageW(&m); }
        APP.with(|a| a.borrow_mut().take());
    }
}
#[cfg(test)]
mod tests { use super::{files, fit};
    #[test] fn reads_picked() { let w = |s: &str| s.encode_utf16().collect::<Vec<_>>(); assert_eq!((files(&w("C:\\a\\b.txt\0\0")), files(&w("C:\\a\0b.txt\0c d.pdf\0\0"))), ("C:\\a\\b.txt".into(), "C:\\a\\b.txt\nC:\\a\\c d.pdf".into())) }
    #[test] fn never_leaves_the_top() { assert_eq!((fit(50, 300, 0, 1000), fit(2000, 300, 0, 1000), fit(500, 1200, 0, 1000), fit(600, 300, 0, 1000)), (300, 1000, 1200, 600)) }
}
