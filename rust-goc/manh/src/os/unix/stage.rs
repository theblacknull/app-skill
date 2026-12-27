//! Nối App với cửa sổ: vẽ khi có gì đổi, chuyển chuột và phím vào App hay ô nhập. Cửa sổ thật nằm sau `host`, mỗi hệ tự viết.
use super::edit::Move;
use crate::{os::host, ui::{app::{Act, App}, canvas::Canvas, font::Fonts, geom::R}};
use std::{cell::RefCell, time::{Duration, Instant}};

const BLINK: Duration = Duration::from_millis(530);
struct Stage { app: App, px: Vec<u32>, fonts: Fonts, next: Option<Instant>, active: bool, beat: Instant, on: bool, picking: bool, click: (Instant, (f32, f32), u32) }
thread_local! { static STAGE: RefCell<Option<Stage>> = const { RefCell::new(None) }; }
/// None khi App đang bận: hệ điều hành hay gọi lồng vào ngay trong lúc ta gọi nó.
fn with<T>(f: impl FnOnce(&mut Stage) -> T) -> Option<T> { STAGE.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f)) }

#[derive(Clone, Copy, PartialEq, Debug)] pub enum Key { Enter, Tab, Esc, Space, Back, Delete, Go(Move) }

pub fn start(app: App) { let now = Instant::now(); STAGE.with(|s| *s.borrow_mut() = Some(Stage { app, px: vec![], fonts: Fonts::default(), next: None, active: true, beat: now, on: true, picking: false, click: (now, (-9.0, -9.0), 0) })) }
/// Lấy lại cấu hình khi đóng app. `at` là chỗ cửa sổ đang đứng.
pub fn finish(at: (i32, i32)) -> Option<crate::engine::json::V> { STAGE.with(|s| s.borrow_mut().take()).map(|mut s| { s.app.stay(at); s.app.config() }) }
pub fn spot() -> Option<(i32, i32)> { with(|s| s.app.spot()).flatten() }
/// Cỡ cửa sổ theo điểm ảnh.
pub fn size() -> (i32, i32) { let (s, room) = (host::scale(), host::room()); with(|x| { let (w, h) = x.app.size(s, room as f32 / s); ((w * s).round() as i32, (h * s).round() as i32) }).unwrap_or((10, 10)) }

/// Vẽ lại cả cửa sổ. Chỉ gọi khi có gì đổi.
pub fn frame() {
    let (w, h) = size();
    let Some((px, caret)) = with(|x| {
        x.px.resize((w * h) as usize, 0);
        let mut later = None;
        let mut caret = None;
        // Lượt hai chỉ khi ô nhập vừa đổi bề rộng, vì chiều cao tính theo bề rộng cũ.
        for _ in 0..2 {
            let before = x.app.edit.height(1, 99);
            later = x.app.paint(&mut x.px, w, h);
            let Some(r) = x.app.place else { break };
            let typing = x.app.edit.focused();
            let tone = x.active && typing;
            let mut c = Canvas::over(&mut x.px, w, h, x.app.s, &mut x.fonts);
            let at = x.app.edit.draw(&mut c, r, x.on && tone);
            if tone { caret = Some(at); later = Some(later.unwrap_or(9999).min(BLINK.saturating_sub(x.beat.elapsed()).as_millis() as u32 + 1)) }
            if x.app.edit.height(1, 99) == before { break }
        }
        x.next = later.map(|ms| Instant::now() + Duration::from_millis(ms as u64));
        (std::mem::take(&mut x.px), caret.map(|r: R| (r, x.app.s)))
    }) else { return };
    host::present(&px, w, h);
    if let Some((r, s)) = caret { host::caret([r.x * s, r.y * s, r.r * s, r.b * s]) }
    with(|x| x.px = px);
}
/// Còn bao lâu nữa thì phải vẽ; None là đứng yên và không tốn CPU.
pub fn wait() -> Option<Duration> { with(|x| x.next).flatten().map(|t| t.saturating_duration_since(Instant::now())) }
/// Tới giờ thì vẽ.
pub fn tick() { if wait() != Some(Duration::ZERO) { return } with(|x| if x.beat.elapsed() >= BLINK { x.on ^= true; x.beat = Instant::now() }); frame() }
/// Gõ hay dời thì con trỏ hiện ngay.
fn touched() { with(|x| (x.on, x.beat) = (true, Instant::now())); frame() }

/// Có tin từ phần xử lý. true là phải đóng app.
pub fn drain() -> bool { let quit = with(|x| { x.app.drain(); x.app.quit }) == Some(true); if !quit { frame() } quit }
pub fn quitting() -> bool { with(|x| x.app.quit) == Some(true) }
pub fn active(on: bool) { with(|x| (x.active, x.picking) = (on, false)); frame() }

fn act(a: Act) { match a { Act::Nothing => {} Act::Small => host::small(), Act::Grip => host::drag(), a => { with(|x| x.app.act(a)); if !quitting() { frame() } } } }
/// Chuột, theo điểm ảnh tính từ góc cửa sổ.
pub fn moved(x: f32, y: f32) {
    let Some((was, now, over, pick)) = with(|t| {
        let was = t.app.hit();
        let p = (x / t.app.s, y / t.app.s);
        t.app.mouse = p;
        if let (true, Some(r)) = (t.picking, t.app.place) { t.app.edit.press(p.0 - r.x, p.1 - r.y, true, 1) }
        (was, t.app.hit(), t.app.place.is_some_and(|r| r.has(p)), t.picking)
    }) else { return };
    host::cursor(if over { host::TEXT } else if matches!(now, Act::Nothing | Act::Grip) { host::ARROW } else { host::HAND });
    if pick { touched() } else if was != now { frame() }
}
pub fn left() { if with(|t| { if !t.picking { t.app.mouse = (-1.0, -1.0) } }).is_some() { frame() } }
pub fn down(x: f32, y: f32, keep: bool) {
    moved(x, y);
    let a = with(|t| {
        t.app.calm();
        let p = t.app.mouse;
        let near = (p.0 - t.click.1.0).abs() < 4.0 && (p.1 - t.click.1.1).abs() < 4.0 && t.click.0.elapsed().as_millis() < 400;
        t.click = (Instant::now(), p, if near { t.click.2 % 3 + 1 } else { 1 });
        match t.app.place { Some(r) if r.has(p) => { t.app.edit.press(p.0 - r.x, p.1 - r.y, keep, t.click.2); t.picking = true; None } _ => Some(t.app.hit()) }
    }).flatten();
    match a { Some(a) => act(a), None => touched() }
}
pub fn up() { with(|t| t.picking = false); }
/// Lăn chuột, `d` dương là lên, tính theo đơn vị giao diện.
pub fn wheel(d: f32) { with(|t| { if !(t.app.place.is_some_and(|r| r.has(t.app.mouse)) && t.app.edit.wheel(d)) { t.app.wheel(d) } }); frame() }

fn typing() -> bool { with(|t| t.app.edit.focused() && t.app.place.is_some()) == Some(true) }
/// Phím điều khiển. `hold` là đang giữ Shift. Trả về false nếu phím này không dùng tới.
pub fn key(k: Key, hold: bool) -> bool {
    let busy = typing();
    match k {
        Key::Enter if busy && hold => { with(|t| t.app.edit.insert("\n")); touched() }
        Key::Enter if busy => act(Act::Send),
        Key::Enter | Key::Space if !busy => { if let Some(a) = with(|t| t.app.press()) { act(a) } }
        Key::Esc => { with(|t| t.app.escape()); frame() }
        Key::Tab => { with(|t| if t.app.tab(hold) { t.app.edit.focus() } else { t.app.edit.blur() }); touched() }
        Key::Back | Key::Delete | Key::Go(_) if busy => { with(|t| match k { Key::Back => t.app.edit.erase(Move::Left), Key::Delete => t.app.edit.erase(Move::Right), Key::Go(m) => t.app.edit.go(m, hold), _ => {} }); touched() }
        _ => return false,
    }
    true
}
pub fn erase(m: Move) { if typing() { with(|t| t.app.edit.erase(m)); touched() } }
/// Chữ gõ được hoặc dán vào.
pub fn text(s: &str) { if typing() { with(|t| t.app.edit.insert(s)); touched() } else if s == " " { key(Key::Space, false); } }
/// Ctrl (hoặc Cmd) cùng một chữ cái. false nếu không phải phím tắt của ô nhập.
pub fn shortcut(c: char) -> bool {
    if !typing() { return false }
    match c {
        'a' => { with(|t| t.app.edit.all()); }
        'c' | 'x' => { let s = with(|t| t.app.edit.copy(c == 'x')).unwrap_or_default(); if !s.is_empty() { host::copy(s) } }
        'v' => host::paste(),
        'z' => { with(|t| t.app.edit.undo()); }
        _ => return false,
    }
    touched();
    true
}
pub fn edit<T>(f: impl FnOnce(&super::edit::Edit) -> T) -> Option<T> { with(|t| f(&t.app.edit)) }
pub fn mark(s: &str) { if typing() { with(|t| t.app.edit.mark(s)); touched() } }
