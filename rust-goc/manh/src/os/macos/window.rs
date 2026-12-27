//! Cửa sổ Cocoa: trong suốt, không viền, tự vẽ. Chỉ chuyển sự kiện sang `stage`. Mọi thứ ở đây chạy trên luồng chính.
use super::objc::*;
use crate::{engine::json::V, os::unix::{edit::Move, heard, listen, stage::{self, Key}, FRONT, QUIT}, ui::app::{App, M}};
use std::{cell::Cell, ffi::c_void, ptr::{null, null_mut}};

#[derive(Clone, Copy)] struct Win { app: Id, w: Id, view: Id, layer: Id, space: Id }
const EMPTY: Win = Win { app: null_mut(), w: null_mut(), view: null_mut(), layer: null_mut(), space: null_mut() };
thread_local! {
    static WIN: Cell<Win> = const { Cell::new(EMPTY) };
    static STOP: Cell<bool> = const { Cell::new(false) };
    /// Chỗ con trỏ gõ trong cửa sổ, theo điểm ảnh.
    static CARET: Cell<[f32; 4]> = const { Cell::new([0.0; 4]) };
}
/// Cao của màn hình chính: macOS tính từ dưới lên, app tính từ trên xuống.
unsafe fn tall() -> f64 { let s = msg!(class("NSScreen"), "screens" => Id); if msg!(s, "count" => usize) == 0 { return 900.0 } rect(msg!(s, "objectAtIndex:" => Id; 0 => usize), "frame").h }
unsafe fn screen() -> Id { let s = msg!(WIN.get().w, "screen" => Id); if s.is_null() { msg!(class("NSScreen"), "mainScreen" => Id) } else { s } }

/// Những gì `stage` cần ở cửa sổ.
pub mod host {
    use super::*;
    pub const ARROW: usize = 0; pub const HAND: usize = 1; pub const TEXT: usize = 2;
    pub fn scale() -> f32 { unsafe { let k = msg!(WIN.get().w, "backingScaleFactor" => f64) as f32; if k > 0.0 { k } else { 1.0 } } }
    pub fn room() -> i32 { unsafe { ((rect(screen(), "visibleFrame").h as f32 + M * 2.0) * scale()) as i32 } }
    pub fn present(px: &[u32], w: i32, h: i32) { unsafe {
        let (t, k) = (WIN.get(), scale() as f64);
        let (pw, ph) = (w as f64 / k, h as f64 / k);
        let f = rect(t.w, "frame");
        // Đổi cỡ thì giữ nguyên góc trên trái.
        if (f.w, f.h) != (pw, ph) { msg!(t.w, "setFrame:display:" => (); Rect { x: f.x, y: f.y + f.h - ph, w: pw, h: ph } => Rect, true => bool) }
        let d = CFDataCreate(null(), px.as_ptr() as _, (px.len() * 4) as isize);
        let p = CGDataProviderCreateWithCFData(d);
        // 32 bit, độ trong đã nhân sẵn, byte thấp đứng trước.
        let img = CGImageCreate(w as usize, h as usize, 8, 32, w as usize * 4, t.space, 2 | 2 << 12, p, null(), false, 0);
        let c = class("CATransaction");
        msg!(c, "begin" => ()); msg!(c, "setDisableActions:" => (); true => bool);
        msg!(t.layer, "setContentsScale:" => (); k => f64);
        msg!(t.layer, "setFrame:" => (); Rect { x: 0.0, y: 0.0, w: pw, h: ph } => Rect);
        msg!(t.layer, "setContents:" => (); img => Id);
        msg!(c, "commit" => ());
        for o in [img, p, d] { CFRelease(o) }
    } }
    pub fn cursor(k: usize) { unsafe { let c = class("NSCursor"); let o = match k { HAND => msg!(c, "pointingHandCursor" => Id), TEXT => msg!(c, "IBeamCursor" => Id), _ => msg!(c, "arrowCursor" => Id) }; msg!(o, "set" => ()) } }
    pub fn small() { unsafe { msg!(WIN.get().w, "miniaturize:" => (); null_mut() => Id) } }
    /// Kéo cửa sổ: giao cho macOS, nên dính mép và đổi màn hình như mọi app khác.
    pub fn drag() { unsafe { let t = WIN.get(); let e = msg!(t.app, "currentEvent" => Id); if !e.is_null() { msg!(t.w, "performWindowDragWithEvent:" => (); e => Id) } } }
    pub fn copy(s: String) { unsafe { let p = msg!(class("NSPasteboard"), "generalPasteboard" => Id); msg!(p, "clearContents" => isize); msg!(p, "setString:forType:" => bool; cfstr(&s) => Id, NSPasteboardTypeString => Id); } }
    pub fn paste() { let s = unsafe { let p = msg!(class("NSPasteboard"), "generalPasteboard" => Id); string(msg!(p, "stringForType:" => Id; NSPasteboardTypeString => Id)) }; stage::text(&s) }
    pub fn caret(r: [f32; 4]) { CARET.set(r) }
}
/// Ngôn ngữ (vị trí trong `lang::CODES`) và sáng tối của máy, dùng cho lần mở đầu tiên.
pub fn system() -> (usize, bool) { unsafe {
    let pool = objc_autoreleasePoolPush();
    let l = CFLocaleCopyPreferredLanguages();
    let first = if l.is_null() || msg!(l, "count" => usize) == 0 { String::new() } else { string(msg!(l, "objectAtIndex:" => Id; 0 => usize)) };
    let look = string(msg!(msg!(class("NSUserDefaults"), "standardUserDefaults" => Id), "stringForKey:" => Id; cfstr("AppleInterfaceStyle") => Id));
    if !l.is_null() { CFRelease(l) }
    objc_autoreleasePoolPop(pool);
    (match first.get(..2) { Some("zh") => 1, Some("ru") => 2, Some("vi") => 3, _ => 0 }, look == "Dark")
} }

/// Chỗ chuột trong cửa sổ, theo điểm ảnh từ góc trên trái.
unsafe fn spot(e: Id) -> (f32, f32) { let (p, k) = (msg!(e, "locationInWindow" => Pt), host::scale()); (p.x as f32 * k, (rect(WIN.get().w, "frame").h - p.y) as f32 * k) }
unsafe fn flags(e: Id) -> usize { if e.is_null() { 0 } else { msg!(e, "modifierFlags" => usize) } }
const SHIFT: usize = 1 << 17; const CMD: usize = 1 << 20;
fn check() { if stage::quitting() { STOP.set(true) } }
extern "C" fn yes(_: Id, _: Sel) -> bool { true }
extern "C" fn yes1(_: Id, _: Sel, _: Id) -> bool { true }
extern "C" fn m_down(_: Id, _: Sel, e: Id) { unsafe { let p = spot(e); stage::down(p.0, p.1, flags(e) & SHIFT != 0) } check() }
extern "C" fn m_move(_: Id, _: Sel, e: Id) { unsafe { let p = spot(e); stage::moved(p.0, p.1) } }
extern "C" fn m_up(_: Id, _: Sel, _: Id) { stage::up() }
extern "C" fn m_out(_: Id, _: Sel, _: Id) { stage::left() }
extern "C" fn m_wheel(_: Id, _: Sel, e: Id) { unsafe { let d = msg!(e, "scrollingDeltaY" => f64) as f32; stage::wheel(if msg!(e, "hasPreciseScrollingDeltas" => bool) { d } else { d * 16.0 }) } }
extern "C" fn k_down(me: Id, _: Sel, e: Id) { unsafe { msg!(me, "interpretKeyEvents:" => (); msg!(class("NSArray"), "arrayWithObject:" => Id; e => Id) => Id) } check() }
extern "C" fn k_cmd(_: Id, _: Sel, e: Id) -> bool { unsafe {
    if flags(e) & CMD == 0 { return false }
    match string(msg!(e, "charactersIgnoringModifiers" => Id)).chars().next().map(|c| c.to_ascii_lowercase()) {
        Some('q' | 'w') => { STOP.set(true); true }
        Some('m') => { host::small(); true }
        Some('h') => { msg!(WIN.get().app, "hide:" => (); null_mut() => Id); true }
        Some(c) => stage::shortcut(c),
        None => false,
    }
} }
/// Lệnh soạn thảo mà macOS đã dịch từ phím, theo đúng cài đặt bàn phím của người dùng.
extern "C" fn t_do(_: Id, _: Sel, s: Sel) {
    let n = sel_name(s);
    let (n, keep) = match n.strip_suffix("AndModifySelection:") { Some(n) => (n.to_string(), true), None => (n.trim_end_matches(':').to_string(), false) };
    let shift = unsafe { flags(msg!(WIN.get().app, "currentEvent" => Id)) & SHIFT != 0 };
    let go = |m| { stage::key(Key::Go(m), keep); };
    match &*n {
        "insertNewline" => { stage::key(Key::Enter, shift); } "insertLineBreak" | "insertNewlineIgnoringFieldEditor" => { stage::key(Key::Enter, true); }
        "insertTab" => { stage::key(Key::Tab, false); } "insertBacktab" => { stage::key(Key::Tab, true); } "cancelOperation" => { stage::key(Key::Esc, false); }
        "deleteBackward" | "deleteBackwardByDecomposingPreviousCharacter" => stage::erase(Move::Left), "deleteForward" => stage::erase(Move::Right),
        "deleteWordBackward" => stage::erase(Move::WordLeft), "deleteWordForward" => stage::erase(Move::WordRight),
        "deleteToBeginningOfLine" => stage::erase(Move::Home), "deleteToEndOfLine" | "deleteToEndOfParagraph" => stage::erase(Move::End),
        "moveLeft" | "moveBackward" => go(Move::Left), "moveRight" | "moveForward" => go(Move::Right), "moveUp" => go(Move::Up), "moveDown" => go(Move::Down),
        "moveWordLeft" | "moveWordBackward" => go(Move::WordLeft), "moveWordRight" | "moveWordForward" => go(Move::WordRight),
        "moveToBeginningOfLine" | "moveToLeftEndOfLine" | "moveToBeginningOfParagraph" => go(Move::Home), "moveToEndOfLine" | "moveToRightEndOfLine" | "moveToEndOfParagraph" => go(Move::End),
        "moveToBeginningOfDocument" | "scrollToBeginningOfDocument" => go(Move::Top), "moveToEndOfDocument" | "scrollToEndOfDocument" => go(Move::Bottom),
        _ => {}
    }
}
// Giao tiếp với bộ gõ (NSTextInputClient).
extern "C" fn t_put(_: Id, _: Sel, s: Id, r: Range) { let s = unsafe { string(s) }; if r.at < NONE { stage::edit(|e| if e.marked().is_empty() { e.select16(r.at, r.n) }); } stage::text(&s) }
extern "C" fn t_mark(_: Id, _: Sel, s: Id, _: Range, r: Range) { let s = unsafe { string(s) }; if r.at < NONE { stage::edit(|e| if e.marked().is_empty() { e.select16(r.at, r.n) }); } stage::mark(&s) }
extern "C" fn t_unmark(_: Id, _: Sel) { let s = stage::edit(|e| e.marked()).unwrap_or_default(); if !s.is_empty() { stage::text(&s) } }
extern "C" fn t_marked(_: Id, _: Sel) -> bool { stage::edit(|e| !e.marked().is_empty()).unwrap_or(false) }
extern "C" fn t_mark_range(_: Id, _: Sel) -> Range { stage::edit(|e| { let n = e.marked().encode_utf16().count(); if n > 0 { Range { at: e.range16().0, n } } else { Range { at: NONE, n: 0 } } }).unwrap_or(Range { at: NONE, n: 0 }) }
extern "C" fn t_range(_: Id, _: Sel) -> Range { stage::edit(|e| { let (at, n) = e.range16(); Range { at: at + e.marked().encode_utf16().count(), n } }).unwrap_or(Range { at: 0, n: 0 }) }
extern "C" fn t_attrs(_: Id, _: Sel) -> Id { unsafe { msg!(class("NSArray"), "array" => Id) } }
extern "C" fn t_sub(_: Id, _: Sel, r: Range, got: *mut Range) -> Id { unsafe {
    let Some(all) = stage::edit(|e| e.text().encode_utf16().collect::<Vec<_>>()) else { return null_mut() };
    if r.at >= all.len() { return null_mut() }
    let end = r.at.saturating_add(r.n).min(all.len());
    if !got.is_null() { *got = Range { at: r.at, n: end - r.at } }
    let o = msg!(class("NSAttributedString"), "alloc" => Id);
    let o = msg!(o, "initWithString:" => Id; cfstr(&String::from_utf16_lossy(&all[r.at..end])) => Id);
    msg!(o, "autorelease" => Id)
} }
extern "C" fn t_index(_: Id, _: Sel, _: Pt) -> usize { NONE }
/// Chỗ con trỏ gõ trên màn hình, để bảng gợi ý hiện ngay dưới nó.
extern "C" fn t_rect(_: Id, _: Sel, _: Range, _: *mut Range) -> Rect { unsafe { let (f, k, r) = (rect(WIN.get().w, "frame"), host::scale() as f64, CARET.get().map(|v| v as f64)); Rect { x: f.x + r[0] / k, y: f.y + f.h - r[3] / k, w: (r[2] - r[0]) / k, h: (r[3] - r[1]) / k } } }

extern "C" fn w_key(_: Id, _: Sel, _: Id) { stage::active(true) }
extern "C" fn w_unkey(_: Id, _: Sel, _: Id) { stage::active(false) }
extern "C" fn w_draw(_: Id, _: Sel, _: Id) { stage::frame() }
/// Bấm Quit ở Dock hay tắt máy: tự đóng để còn kịp lưu, không cho macOS cắt ngang.
extern "C" fn a_quit(_: Id, _: Sel, _: Id) -> usize { STOP.set(true); unsafe { nudge(WIN.get().app as usize) }; 0 }
extern "C" fn a_open(_: Id, _: Sel, _: Id, _: bool) -> bool { unsafe { front() } true }
unsafe fn front() { let t = WIN.get(); msg!(t.w, "deminiaturize:" => (); null_mut() => Id); msg!(t.w, "makeKeyAndOrderFront:" => (); null_mut() => Id); msg!(t.app, "activateIgnoringOtherApps:" => (); true => bool) }
/// Đánh thức vòng lặp chính; macOS cho gọi từ luồng khác.
unsafe fn nudge(app: usize) {
    let pool = objc_autoreleasePoolPush();
    let e = msg!(class("NSEvent"), "otherEventWithType:location:modifierFlags:timestamp:windowNumber:context:subtype:data1:data2:" => Id; 15 => usize, Pt::default() => Pt, 0 => usize, 0.0 => f64, 0 => isize, null_mut() => Id, 0 => i16, 0 => isize, 0 => isize);
    msg!(app as Id, "postEvent:atStart:" => (); e => Id, false => bool);
    objc_autoreleasePoolPop(pool);
}
/// Mở cửa sổ và chạy tới khi đóng. Trả về cấu hình cần lưu.
pub fn run(make: impl FnOnce() -> App) -> Option<V> { unsafe {
    let pool = objc_autoreleasePoolPush();
    let app = msg!(class("NSApplication"), "sharedApplication" => Id);
    msg!(app, "setActivationPolicy:" => bool; 0 => isize);
    macro_rules! f { ($f:expr) => { $f as *const c_void } }
    let window = subclass("GocWindow", "NSWindow", None, &[("canBecomeKeyWindow", f!(yes), "B@:"), ("canBecomeMainWindow", f!(yes), "B@:")]);
    let view = subclass("GocView", "NSView", Some("NSTextInputClient"), &[
        ("isFlipped", f!(yes), "B@:"), ("acceptsFirstResponder", f!(yes), "B@:"), ("acceptsFirstMouse:", f!(yes1), "B@:@"),
        ("mouseDown:", f!(m_down), "v@:@"), ("mouseDragged:", f!(m_move), "v@:@"), ("mouseMoved:", f!(m_move), "v@:@"), ("mouseUp:", f!(m_up), "v@:@"), ("mouseExited:", f!(m_out), "v@:@"), ("scrollWheel:", f!(m_wheel), "v@:@"),
        ("keyDown:", f!(k_down), "v@:@"), ("performKeyEquivalent:", f!(k_cmd), "B@:@"), ("doCommandBySelector:", f!(t_do), "v@::"),
        ("insertText:replacementRange:", f!(t_put), "v@:@{_NSRange=QQ}"), ("setMarkedText:selectedRange:replacementRange:", f!(t_mark), "v@:@{_NSRange=QQ}{_NSRange=QQ}"), ("unmarkText", f!(t_unmark), "v@:"), ("hasMarkedText", f!(t_marked), "B@:"),
        ("markedRange", f!(t_mark_range), "{_NSRange=QQ}@:"), ("selectedRange", f!(t_range), "{_NSRange=QQ}@:"), ("validAttributesForMarkedText", f!(t_attrs), "@@:"), ("attributedSubstringForProposedRange:actualRange:", f!(t_sub), "@@:{_NSRange=QQ}^{_NSRange=QQ}"),
        ("characterIndexForPoint:", f!(t_index), "Q@:{CGPoint=dd}"), ("firstRectForCharacterRange:actualRange:", f!(t_rect), "{CGRect={CGPoint=dd}{CGSize=dd}}@:{_NSRange=QQ}^{_NSRange=QQ}"),
    ]);
    let care = subclass("GocCare", "NSObject", None, &[("windowDidBecomeKey:", f!(w_key), "v@:@"), ("windowDidResignKey:", f!(w_unkey), "v@:@"), ("windowDidChangeBackingProperties:", f!(w_draw), "v@:@"), ("applicationShouldTerminate:", f!(a_quit), "Q@:@"), ("applicationShouldHandleReopen:hasVisibleWindows:", f!(a_open), "B@:@B")]);
    let care = msg!(care, "new" => Id);
    msg!(app, "setDelegate:" => (); care => Id);
    // Không viền, thu nhỏ được.
    let w = msg!(msg!(window, "alloc" => Id), "initWithContentRect:styleMask:backing:defer:" => Id; Rect { x: 0.0, y: 0.0, w: 10.0, h: 10.0 } => Rect, 4 => usize, 2 => usize, false => bool);
    msg!(w, "setReleasedWhenClosed:" => (); false => bool);
    msg!(w, "setTitle:" => (); cfstr(crate::NAME) => Id);
    msg!(w, "setOpaque:" => (); false => bool);
    msg!(w, "setHasShadow:" => (); false => bool); // bóng tự vẽ
    msg!(w, "setBackgroundColor:" => (); msg!(class("NSColor"), "clearColor" => Id) => Id);
    msg!(w, "setAcceptsMouseMovedEvents:" => (); true => bool);
    msg!(w, "setDelegate:" => (); care => Id);
    let v = msg!(msg!(view, "alloc" => Id), "initWithFrame:" => Id; Rect { x: 0.0, y: 0.0, w: 10.0, h: 10.0 } => Rect);
    msg!(v, "setWantsLayer:" => (); true => bool);
    msg!(w, "setContentView:" => (); v => Id);
    // Báo khi chuột rời cửa sổ: vào ra 1, luôn bật 0x80, theo khung nhìn thấy 0x200.
    let track = msg!(msg!(class("NSTrackingArea"), "alloc" => Id), "initWithRect:options:owner:userInfo:" => Id; Rect::default() => Rect, 0x281 => usize, v => Id, null_mut() => Id);
    msg!(v, "addTrackingArea:" => (); track => Id);
    let layer = msg!(msg!(class("CALayer"), "layer" => Id), "retain" => Id);
    msg!(msg!(v, "layer" => Id), "addSublayer:" => (); layer => Id);
    WIN.set(Win { app, w, view: v, layer, space: CGColorSpaceCreateWithName(kCGColorSpaceSRGB) });

    let pipe = listen();
    stage::start(make());
    let (k, area, top) = (host::scale() as f64, rect(screen(), "visibleFrame"), tall());
    let (pw, ph) = { let s = stage::size(); (s.0 as f64 / k, s.1 as f64 / k) };
    let m = M as f64;
    // Vị trí lưu theo đơn vị màn hình, tính từ góc trên trái.
    let (x, y) = stage::spot().map_or((area.x + (area.w - pw) / 2.0, top - area.y - (area.h + ph) / 2.0), |p| (p.0 as f64, p.1 as f64));
    let fit = |at: f64, n: f64, a: f64, b: f64| at.min(b - n).max(a);
    let (x, y) = (fit(x, pw, area.x - m, area.x + area.w + m), fit(y, ph, top - area.y - area.h - m, top - area.y + m));
    msg!(w, "setFrame:display:" => (); Rect { x, y: top - y - ph, w: pw, h: ph } => Rect, false => bool);
    msg!(app, "finishLaunching" => ());
    stage::frame();
    msg!(w, "makeFirstResponder:" => bool; v => Id);
    front();
    let (tx, rx) = std::sync::mpsc::channel();
    let me = app as usize;
    std::thread::spawn(move || loop { let l = heard(pipe); if l.is_empty() || tx.send(l).is_err() { return } nudge(me) });
    while !STOP.get() {
        let pool = objc_autoreleasePoolPush();
        let d = class("NSDate");
        let until = match stage::wait() { Some(t) => msg!(d, "dateWithTimeIntervalSinceNow:" => Id; t.as_secs_f64() => f64), None => msg!(d, "distantFuture" => Id) };
        let e = msg!(app, "nextEventMatchingMask:untilDate:inMode:dequeue:" => Id; usize::MAX => usize, until => Id, NSDefaultRunLoopMode => Id, true => bool);
        if !e.is_null() { msg!(app, "sendEvent:" => (); e => Id) }
        while let Ok(l) = rx.try_recv() {
            if l.contains(&QUIT) { STOP.set(true) }
            if l.contains(&FRONT) { front() }
            if stage::drain() { STOP.set(true) }
        }
        stage::tick();
        objc_autoreleasePoolPop(pool);
    }
    let f = rect(w, "frame");
    let end = stage::finish((f.x as i32, (tall() - f.y - f.h) as i32));
    msg!(w, "orderOut:" => (); null_mut() => Id);
    objc_autoreleasePoolPop(pool);
    end
} }
