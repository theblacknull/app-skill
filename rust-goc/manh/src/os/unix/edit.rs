//! Ô nhập tự vẽ: gõ, chọn, dán, hoàn tác, xuống dòng, cuộn, chữ đang gõ dở của bộ gõ. Windows dùng ô nhập có sẵn nên không cần tệp này.
use crate::ui::{canvas::Canvas, font::Fonts, geom::{rc, text, R}, lang};
use std::cell::{RefCell, RefMut};

const SIZE: u16 = 15;
#[derive(Clone, Copy, PartialEq, Debug)] pub enum Move { Left, Right, WordLeft, WordRight, Up, Down, Home, End, Top, Bottom }
#[derive(Default)]
struct State {
    s: String, at: usize, from: usize, // chọn từ `from` tới `at`, theo byte
    mark: String, // chữ bộ gõ đang ghép, chưa chốt
    scale: f32, w: f32, h: f32, top: f32, focus: bool, tone: (u32, u32), fonts: Fonts, back: Vec<(String, usize)>, typing: bool, goal: Option<f32>,
}
#[derive(Default)] pub struct Edit(RefCell<State>);
impl State {
    fn step(&self) -> f32 { SIZE as f32 * 1.4 }
    /// Chữ sẽ hiện ra, kể cả phần đang ghép, và chỗ con trỏ.
    fn shown(&self) -> (String, usize) { let mut s = self.s.clone(); s.insert_str(self.at, &self.mark); (s, self.at + self.mark.len()) }
    /// Chia dòng: mỗi dòng là một đoạn byte.
    fn rows(&mut self, s: &str) -> Vec<(usize, usize)> {
        let (mut o, mut a, mut x, mut good) = (vec![], 0, 0.0f32, None);
        let most = if self.w > 0.0 { self.w } else { 270.0 };
        for (i, c) in s.char_indices() {
            if c == '\n' { o.push((a, i)); (a, x, good) = (i + 1, 0.0, None); continue }
            let w = self.fonts.wide(c, SIZE as f32);
            if x + w > most && c != ' ' && i > a {
                let cut = good.filter(|g| *g > a).unwrap_or(i);
                o.push((a, cut));
                (a, good) = (cut, None);
                x = self.width(&s[cut..i]);
            }
            x += w;
            if c == ' ' || c as u32 >= 0x2e80 { good = Some(i + c.len_utf8()) }
        }
        o.push((a, s.len()));
        o
    }
    fn width(&mut self, s: &str) -> f32 { s.chars().map(|c| self.fonts.wide(c, SIZE as f32)).sum() }
    fn row_of(rows: &[(usize, usize)], at: usize) -> usize { rows.iter().rposition(|r| r.0 <= at).unwrap_or(0) }
    fn sel(&self) -> (usize, usize) { (self.at.min(self.from), self.at.max(self.from)) }
    fn save(&mut self, typing: bool) { if !(typing && self.typing) { self.back.push((self.s.clone(), self.at)); if self.back.len() > 100 { self.back.remove(0); } } self.typing = typing; self.goal = None }
    fn put(&mut self, t: &str) { let (a, b) = self.sel(); self.s.replace_range(a..b, t); self.at = a + t.len(); self.from = self.at }
    /// Ranh giới chữ kế bên; dấu tổ hợp và phần nối của emoji đi cùng chữ đứng trước.
    fn beside(&self, i: usize, ahead: bool) -> usize {
        let joins = |c: char| matches!(c as u32, 0x300..=0x36f | 0x200d | 0xfe0f | 0x1f3fb..=0x1f3ff);
        let (mut i, s) = (i, &self.s);
        loop {
            let c = if ahead { s[i..].chars().next() } else { s[..i].chars().next_back() };
            let Some(c) = c else { return i };
            i = if ahead { i + c.len_utf8() } else { i - c.len_utf8() };
            let (l, r) = (s[..i].chars().next_back(), s[i..].chars().next());
            if !r.is_some_and(joins) && l != Some('\u{200d}') { return i }
        }
    }
    fn word(&self, i: usize, ahead: bool) -> usize {
        let (mut i, mut seen) = (i, false);
        loop {
            let c = if ahead { self.s[i..].chars().next() } else { self.s[..i].chars().next_back() };
            let Some(c) = c else { return i };
            if c.is_alphanumeric() { seen = true } else if seen { return i }
            i = if ahead { i + c.len_utf8() } else { i - c.len_utf8() };
        }
    }
    /// Chỗ trong chữ ứng với điểm (x, y) của ô.
    fn find(&mut self, x: f32, y: f32) -> usize {
        let s = self.s.clone();
        let rows = self.rows(&s);
        let (a, b) = rows[(((y + self.top) / self.step()).max(0.0) as usize).min(rows.len() - 1)];
        let (mut l, mut best) = (0.0, a);
        for (i, c) in s[a..b].char_indices() { let w = self.fonts.wide(c, SIZE as f32); if x < l + w * 0.5 { return best } l += w; best = a + i + c.len_utf8(); }
        best
    }
    /// Cuộn vừa đủ để thấy con trỏ.
    fn follow(&mut self) { let (s, at) = self.shown(); let rows = self.rows(&s); let (y, n) = (Self::row_of(&rows, at) as f32 * self.step(), rows.len() as f32 * self.step()); self.top = self.top.min(y).max(y + self.step() - self.h).clamp(0.0, (n - self.h).max(0.0)) }
}
impl Edit {
    pub fn new() -> Edit { let e = Edit::default(); e.st().focus = true; e }
    fn st(&self) -> RefMut<'_, State> { self.0.borrow_mut() }
    pub fn font(&self, s: f32) { self.st().scale = s }
    /// Chiều cao (điểm ảnh) vừa số dòng đang có, trong khoảng cho phép.
    pub fn height(&self, min: i32, max: i32) -> f32 { let mut e = self.st(); let s = e.shown().0; let n = e.rows(&s).len() as i32; (n.clamp(min, max) as f32 * e.step() * e.scale).ceil() }
    pub fn text(&self) -> String { self.st().s.clone() }
    pub fn set(&self, s: &str) { let mut e = self.st(); *e = State { s: s.replace("\r\n", "\n"), at: s.len(), from: s.len(), scale: e.scale, w: e.w, h: e.h, focus: e.focus, tone: e.tone, fonts: std::mem::take(&mut e.fonts), ..Default::default() }; e.at = e.s.len(); e.from = e.at }
    pub fn focus(&self) { self.st().focus = true }
    pub fn blur(&self) { self.st().focus = false }
    pub fn focused(&self) -> bool { self.st().focus }
    pub fn tone(&self, bg: u32, fg: u32) { self.st().tone = (bg, fg) }
    pub fn redraw(&self) {}

    /// Chữ đã gõ xong hoặc dán vào.
    pub fn insert(&self, t: &str) { let mut e = self.st(); let t: String = t.replace("\r\n", "\n").chars().filter(|c| *c == '\n' || *c == '\t' || !c.is_control()).collect(); e.mark.clear(); if t.is_empty() { return } let one = t.chars().count() == 1 && t != " " && t != "\n"; e.save(one); e.put(&t); e.follow() }
    pub fn mark(&self, t: &str) { let mut e = self.st(); if !t.is_empty() && e.at != e.from { e.save(false); e.put("") } e.mark = t.into(); e.follow() }
    pub fn marked(&self) -> String { self.st().mark.clone() }
    /// Xoá phần đang chọn, không có thì xoá tới `m`.
    pub fn erase(&self, m: Move) { let mut e = self.st(); if e.at == e.from { let i = e.at; e.from = e.target(m, i); if e.from == i { return } } let was = (e.from, e.at); e.save(false); (e.from, e.at) = was; e.put(""); e.follow() }
    pub fn go(&self, m: Move, keep: bool) {
        let mut e = self.st();
        let (a, b) = e.sel();
        let to = match m { Move::Left if !keep && a < b => a, Move::Right if !keep && a < b => b, _ => { let i = e.at; e.target(m, i) } };
        if !matches!(m, Move::Up | Move::Down) { e.goal = None }
        e.at = to; e.typing = false;
        if !keep { e.from = to }
        e.follow();
    }
    pub fn all(&self) { let mut e = self.st(); (e.from, e.at) = (0, e.s.len()) }
    /// Phần đang chọn; `take` thì cắt luôn.
    pub fn copy(&self, take: bool) -> String { let mut e = self.st(); let (a, b) = e.sel(); let t = e.s[a..b].to_string(); if take && a < b { e.save(false); e.put(""); e.follow() } t }
    pub fn undo(&self) { let mut e = self.st(); if let Some((s, at)) = e.back.pop() { (e.s, e.at, e.from, e.typing) = (s, at, at, false); e.follow() } }
    pub fn press(&self, x: f32, y: f32, keep: bool, clicks: u32) {
        let mut e = self.st();
        let i = e.find(x, y);
        e.focus = true; e.typing = false; e.goal = None;
        match clicks { 0 | 1 => { e.at = i; if !keep { e.from = i } } 2 => { let n = e.beside(i, true); e.from = e.word(n, false); e.at = e.word(e.from, true) } _ => (e.from, e.at) = (0, e.s.len()) }
        e.follow();
    }
    /// Lăn chuột. false nếu ô không có gì để cuộn.
    pub fn wheel(&self, d: f32) -> bool { let mut e = self.st(); let s = e.shown().0; let most = e.rows(&s).len() as f32 * e.step() - e.h; if most < 1.0 { return false } e.top = (e.top - d).clamp(0.0, most); true }
    /// Đoạn đang chọn tính theo đơn vị UTF-16 mà macOS dùng.
    pub fn range16(&self) -> (usize, usize) { let e = self.st(); let (a, b) = e.sel(); let n = |i: usize| e.s[..i].encode_utf16().count(); (n(a), n(b) - n(a)) }
    pub fn select16(&self, at: usize, n: usize) { let mut e = self.st(); let f = |s: &str, k: usize| { let mut u = 0; s.char_indices().find(|(_, c)| { let hit = u >= k; u += c.len_utf16(); hit }).map_or(s.len(), |c| c.0) }; let (a, b) = (f(&e.s, at), f(&e.s, at + n)); (e.from, e.at) = (a, b) }

    /// Vẽ vào `r` của khung `c`. Trả về chỗ con trỏ để bộ gõ đặt bảng gợi ý. `blink` là con trỏ đang ở nhịp hiện.
    pub fn draw(&self, c: &mut Canvas, r: R, blink: bool) -> R {
        let mut e = self.st();
        if (e.w, e.h) != (r.w(), r.h()) { (e.w, e.h) = (r.w(), r.h()); e.follow() }
        let (s, at) = e.shown();
        let (rows, step, (a, b), fg) = (e.rows(&s), e.step(), e.sel(), e.tone.1);
        let old = c.clip(R { x: r.x - 2.0, y: r.y, r: r.r + 2.0, b: r.b });
        if s.is_empty() { let l = c.lay(lang::t(lang::HINT), text(SIZE), r.w(), 1); c.draw(&l, r.x + 1.0, r.y + (step - l.h) * 0.5, 0xff8a8a8a) }
        let mut caret = rc(r.x, r.y, 1.5, step);
        for (i, &(from, to)) in rows.iter().enumerate() {
            let y = r.y + i as f32 * step - e.top;
            if i == State::row_of(&rows, at) { caret = rc(r.x + e.width(&s[from..at.clamp(from, to)]), y + 1.0, 1.5, step - 2.0) }
            if y + step < r.y || y > r.b { continue }
            if e.mark.is_empty() && e.focus && a < to.max(from) + 1 && b > from && a < b {
                let (l, m) = (e.width(&s[from..a.clamp(from, to)]), e.width(&s[from..b.clamp(from, to)]));
                c.fill(R { x: r.x + l, y, r: r.x + m + if b > to { 4.0 } else { 0.0 }, b: y + step }, 2.0, 0x553b82f6);
            }
            let l = c.lay(&s[from..to], text(SIZE), 1e9, 1);
            c.draw(&l, r.x, y + (step - l.h) * 0.5, fg);
            if !e.mark.is_empty() {
                let (l, m) = (e.at.clamp(from, to), (e.at + e.mark.len()).clamp(from, to));
                if l < m { let (l, m) = (e.width(&s[from..l]), e.width(&s[from..m])); c.fill(R { x: r.x + l, y: y + step - 2.0, r: r.x + m, b: y + step - 1.0 }, 0.0, fg) }
            }
        }
        if e.focus && blink && a == b { c.fill(caret, 0.0, fg) }
        c.unclip(old);
        caret
    }
}
impl State {
    fn target(&mut self, m: Move, i: usize) -> usize {
        let s = self.s.clone();
        match m {
            Move::Left => self.beside(i, false), Move::Right => self.beside(i, true),
            Move::WordLeft => self.word(i, false), Move::WordRight => self.word(i, true),
            Move::Top => 0, Move::Bottom => s.len(),
            Move::Home | Move::End => { let rows = self.rows(&s); let k = Self::row_of(&rows, i); if m == Move::Home { rows[k].0 } else if k + 1 < rows.len() && rows[k].1 == rows[k + 1].0 { self.beside(rows[k].1, false) } else { rows[k].1 } }
            Move::Up | Move::Down => {
                let rows = self.rows(&s);
                let k = Self::row_of(&rows, i);
                if m == Move::Up && k == 0 { return 0 }
                if m == Move::Down && k + 1 == rows.len() { return s.len() }
                let x = self.goal.unwrap_or_else(|| self.width(&s[rows[k].0..i]));
                self.goal = Some(x);
                let y = (if m == Move::Up { k - 1 } else { k + 1 }) as f32 * self.step() - self.top + 1.0;
                self.find(x, y)
            }
        }
    }
}
#[cfg(test)]
mod tests { use super::*;
    #[test] fn edits_text() {
        let e = Edit::new();
        for c in ["X", "i", "n", " ", "c", "h", "à", "o"] { e.insert(c) }
        e.erase(Move::Left); assert_eq!(e.text(), "Xin chà");
        e.erase(Move::WordLeft); assert_eq!(e.text(), "Xin ");
        e.undo(); assert_eq!(e.text(), "Xin chà");
        e.all(); assert_eq!(e.copy(true), "Xin chà"); assert_eq!(e.text(), "");
        e.undo(); assert_eq!(e.text(), "Xin chà");
        e.set("e\u{301}👨‍👩‍👧b"); e.go(Move::Left, false); e.erase(Move::Left); assert_eq!(e.text(), "e\u{301}b");
        e.erase(Move::Left); assert_eq!(e.text(), "b");
        e.insert("a\r\nb\u{7}"); assert_eq!(e.text(), "a\nbb");
    }
    #[test] fn composes_and_counts() {
        let e = Edit::new();
        e.set("👋 a"); e.mark("vie"); assert_eq!((e.text(), e.marked()), ("👋 a".into(), "vie".into()));
        e.insert("việ"); assert_eq!((e.text(), e.marked()), ("👋 aviệ".into(), String::new()));
        assert_eq!(e.range16(), (7, 0)); e.select16(3, 1); assert_eq!(e.copy(false), "a");
    }
    #[test] fn moves_by_rows() {
        let e = Edit::new();
        e.font(1.0); e.set("một\nhai\nba");
        assert!(e.height(1, 5) > e.height(1, 2));
        e.go(Move::Up, false); e.go(Move::Home, false); e.insert("*"); assert_eq!(e.text(), "một\n*hai\nba");
        e.go(Move::Top, true); assert_eq!(e.copy(false), "một\n*");
    }
}
