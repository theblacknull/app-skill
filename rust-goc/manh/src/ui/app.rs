//! Các màn hình. `home` là chỗ của app; trang cài đặt giữ nguyên, chỉ thêm phần riêng của app lên đầu.
use super::{canvas::*, font::{Fonts, Lay}, geom::*, kit::*, lang::{self, t}};
use crate::{engine::{json::V, Cmd, Event}, os::Edit, NAME};
use std::{sync::mpsc::{Receiver, Sender}, time::Instant};

pub const W: f32 = 380.0;
const H: f32 = 560.0;
/// Lề trong suốt quanh cửa sổ, chỗ cho bóng.
pub const M: f32 = 18.0;
const P: f32 = 16.0;

/// Việc xảy ra khi bấm một vùng.
#[derive(Clone, PartialEq, Debug)]
pub enum Act { Nothing, Grip, Small, Quit, Gear, Back, Dark, /** Mở danh sách của một mục cài đặt. */ Open(&'static str), Lang(usize), Update, Ask, Uninstall, Cancel, Send }

pub struct App {
    pub s: f32,
    pub edit: Edit, pub place: Option<R>, pub mouse: (f32, f32), pub quit: bool,
    fonts: Fonts, moves: Moves, zones: Vec<(R, Act)>, h: f32, last: Option<Instant>, focus: Option<Act>,
    dark: bool, settings: bool, ask: bool, fresh: bool,
    /// Danh sách đang mở, và nó đã cuộn bao nhiêu.
    open: Option<&'static str>, roll: f32,
    tx: Sender<Cmd>, rx: Receiver<Event>, cfg: V,
    // Ví dụ của màn hình chính
    notes: Vec<String>, up: f32,
}
impl App {
    pub fn new(cfg: V, dark: bool, tx: Sender<Cmd>, rx: Receiver<Event>) -> App {
        App { s: 0.0, edit: Edit::new(), place: None, mouse: (-1.0, -1.0), quit: false, fonts: Fonts::default(), moves: Moves::default(), zones: vec![], h: H, last: None, focus: None, dark, settings: false, ask: false, fresh: false, open: None, roll: 0.0, tx, rx, cfg, notes: vec![], up: 0.0 }
    }
    /// Cỡ cửa sổ, kể cả lề bóng. `most` là chiều cao màn hình dùng được.
    pub fn size(&mut self, s: f32, most: f32) -> (f32, f32) { if self.s != s { self.s = s; self.edit.font(s) } self.h = H.min(most); (W + M * 2.0, self.h + M * 2.0) }
    /// Vẽ hết. Trả về số mili giây tới lần sau, None là đứng yên và không tốn CPU.
    pub fn paint(&mut self, px: &mut [u32], w: i32, h: i32) -> Option<u32> {
        let (mut fonts, mut moves) = (std::mem::take(&mut self.fonts), std::mem::take(&mut self.moves));
        let now = Instant::now();
        moves.dt = self.last.map_or(0.016, |l| (now - l).as_secs_f32().min(0.05));
        moves.busy = false;
        let th = theme_of(&mut moves, self.dark);
        let mut u = Ui { c: Canvas::new(px, w, h, self.s, &mut fonts), m: &mut moves, th, zones: std::mem::take(&mut self.zones), mouse: (self.mouse.0 - M, self.mouse.1 - M), live: false };
        u.zones.clear();
        let (page, sheet) = (u.m.go("page", self.settings as u8 as f32), u.m.go("sheet", self.ask as u8 as f32));
        let all = rc(0.0, 0.0, W, self.h);
        u.c.at = (M, M);
        u.c.clip(all);
        self.place = None;
        u.c.fill(all, 0.0, th.bg);
        if page < 1.0 { u.live = !self.settings; u.c.at.0 = M - W * 0.3 * page; self.home(&mut u); }
        if page > 0.0 {
            // Trang cài đặt trượt vào từ phải, đè lên trang chính.
            u.live = self.settings && !self.ask && self.open.is_none();
            u.c.at.0 = M + W * (1.0 - page);
            u.c.fill(all, 0.0, th.bg);
            self.options(&mut u);
        }
        u.c.at = (M, M);
        u.live = self.ask;
        u.sheet(all, sheet, &lang::with(lang::SURE, NAME), t(lang::UNINSTALL), Act::Uninstall);
        if let Some(r) = self.focus.as_ref().and_then(|f| u.zones.iter().rev().find(|z| z.1 == *f)).map(|z| z.0) { u.c.at = (0.0, 0.0); u.c.frame(r.pad(1.0), 12.0, 2.0, th.accent) }
        u.c.at = (0.0, 0.0);
        u.c.unclip([0, 0, w, h]);
        u.c.finish(rc(M, M, W, self.h), 16.0, M, 0x5a00_0000);
        self.zones = u.zones;
        let busy = moves.busy;
        self.last = busy.then_some(now);
        self.edit.tone(th.card, th.ink);
        (self.fonts, self.moves) = (fonts, moves);
        busy.then_some(10)
    }

    /// VÍ DỤ, thay bằng việc chính của app: một ô nhập và danh sách cuộn được.
    fn home(&mut self, u: &mut Ui) {
        let th = u.th;
        u.zone(rc(0.0, 0.0, W, 56.0), Act::Grip);
        u.c.line(NAME, med(20), rc(P, 0.0, W - 150.0, 56.0), 0.0, th.ink);
        for (i, (n, a)) in [("gear", Act::Gear), ("minus", Act::Small), ("x", Act::Quit)].into_iter().enumerate() { u.icon(n, rc(W - 118.0 + i as f32 * 36.0, 12.0, 32.0, 32.0), th.dim, a) }
        let line = self.edit.height(1, 5) / self.s;
        let b = rc(P, self.h - P - line - 24.0, W - P * 2.0, line + 24.0);
        u.card(b);
        if u.live { self.place = Some(rc(b.x + 16.0 + M, b.y + 12.0 + M, b.w() - 70.0, line)) }
        u.c.fill(rc(b.r - 38.0, b.b - 38.0, 32.0, 32.0), 16.0, th.accent);
        u.c.icon("up", 18.0, rc(b.r - 38.0, b.b - 38.0, 32.0, 32.0), th.white);
        u.zone(rc(b.r - 38.0, b.b - 38.0, 32.0, 32.0), Act::Send);
        let view = rc(P, 56.0, W - P * 2.0, b.y - 68.0);
        let old = u.c.clip(view);
        let lays: Vec<Lay> = self.notes.iter().map(|n| u.c.lay(n, text(15), view.w() - 32.0, 99)).collect();
        self.up = self.up.clamp(0.0, (lays.iter().map(|l| l.h + 32.0).sum::<f32>() - 8.0 - view.h()).max(0.0));
        let mut y = view.b + 8.0 + self.up;
        for l in lays.iter().rev() { y -= l.h + 32.0; let r = rc(view.x, y, view.w(), l.h + 24.0); if r.b > view.y && r.y < view.b { u.card(r); u.c.draw(l, r.x + 16.0, r.y + 12.0, th.ink) } }
        u.c.unclip(old);
    }
    fn options(&mut self, u: &mut Ui) {
        let (th, w) = (u.th, W - P * 2.0);
        u.zone(rc(0.0, 0.0, W, 56.0), Act::Grip);
        u.c.line(t(lang::SETTINGS), med(17), rc(60.0, 0.0, W - 120.0, 56.0), 0.5, th.ink);
        u.icon("left", rc(12.0, 12.0, 32.0, 32.0), th.accent, Act::Back);
        // Phần riêng của app đặt ở đây, trước giao diện và ngôn ngữ.
        // Mỗi mục đúng một dòng. Bật tắt thì công tắc, nhiều lựa chọn thì hiện cái đang dùng và bấm để mở danh sách.
        let row = |i: usize| rc(P, 64.0 + 50.0 * i as f32, w, 50.0);
        u.card(rc(P, 64.0, w, 100.0));
        u.toggle(row(0), t(lang::DARK), "switch", self.dark, Act::Dark);
        u.rule(row(0));
        u.choice(row(1), t(lang::LANGUAGE), lang::NAMES[lang::now()], Act::Open("lang"));
        // Gỡ cài đặt luôn ở cuối cùng.
        let r = rc(P, self.h - P - 50.0, w, 50.0);
        u.card(r);
        u.row(r, t(lang::UNINSTALL), 0.5, th.red, Act::Ask);
        if self.fresh { let r = rc(P, r.y - 62.0, w, 50.0); u.card(r); u.row(r, t(lang::UPDATE), 0.5, th.accent, Act::Update) }
        // Danh sách nổi vẽ sau cùng để nằm trên mọi thứ.
        u.live = self.open == Some("lang");
        let k = u.m.go("lang", u.live as u8 as f32);
        u.menu(rc(0.0, 0.0, W, self.h), row(1), k, &lang::NAMES, lang::now(), &mut self.roll, Act::Lang);
    }

    pub fn hit(&self) -> Act { self.zones.iter().rev().find(|z| z.0.has(self.mouse)).map_or(Act::Nothing, |z| z.1.clone()) }
    pub fn act(&mut self, a: Act) {
        match a {
            Act::Gear => self.settings = true,
            Act::Back => self.settings = false,
            Act::Dark => { self.dark ^= true; self.keep() }
            Act::Open(m) => (self.open, self.roll) = (Some(m), 0.0),
            Act::Lang(i) => { self.open = None; lang::set(i); self.edit.redraw(); self.keep() }
            Act::Ask => self.ask = true,
            Act::Cancel => (self.ask, self.open) = (false, None),
            Act::Update => { let _ = self.tx.send(Cmd::Install); }
            Act::Uninstall => { self.ask = false; let _ = self.tx.send(Cmd::Uninstall); }
            Act::Quit => self.quit = true,
            Act::Send => { let s = self.edit.text().trim().to_string(); if !s.is_empty() { self.notes.push(s); self.edit.set(""); self.up = 0.0 } }
            Act::Nothing | Act::Grip | Act::Small => return,
        }
    }
    /// Esc: đóng thứ đang mở trên cùng.
    pub fn escape(&mut self) { self.focus = None; if self.ask { self.ask = false } else if self.open.take().is_none() { self.settings = false } }
    /// Tab: sang nút kế. true là hết nút, trả con trỏ về ô nhập.
    pub fn tab(&mut self, back: bool) -> bool {
        let l: Vec<&Act> = self.zones.iter().map(|z| &z.1).filter(|a| !matches!(a, Act::Nothing | Act::Grip)).collect();
        let l = if self.ask || self.open.is_some() { &l[l.iter().position(|a| **a == Act::Cancel).unwrap_or(0) + 1..] } else { &l[..] };
        let at = self.focus.as_ref().and_then(|f| l.iter().position(|a| *a == f));
        let next = match (at, back) { (None, false) => Some(0), (None, true) => l.len().checked_sub(1), (Some(i), false) => Some(i + 1), (Some(i), true) => i.checked_sub(1) };
        self.focus = next.and_then(|i| l.get(i)).map(|a| (*a).clone());
        if self.focus.is_none() && self.place.is_none() { self.focus = l.first().map(|a| (*a).clone()) }
        self.focus.is_none()
    }
    /// Enter hoặc phím cách trên nút đang chọn.
    pub fn press(&mut self) -> Act { self.focus.clone().unwrap_or(Act::Nothing) }
    pub fn calm(&mut self) { self.focus = None }
    pub fn wheel(&mut self, d: f32) { if self.open.is_some() { self.roll -= d } else if !self.settings { self.up += d } }
    /// Lấy kết quả từ phần xử lý.
    pub fn drain(&mut self) { while let Ok(e) = self.rx.try_recv() { match e { Event::Updated(_) => self.fresh = true, Event::Quit => self.quit = true, Event::Failed(_) => {} } } }
    fn keep(&self) { let _ = self.tx.send(Cmd::Save(self.config())); }
    /// Mọi thứ cần nhớ. Khoá lạ trong tệp cũ được giữ nguyên.
    pub fn config(&self) -> V { let mut v = self.cfg.clone(); v.set("dark", self.dark).set("lang", lang::CODES[lang::now()]); v }
    /// Chỗ cửa sổ đứng lần trước.
    pub fn spot(&self) -> Option<(i32, i32)> { let a = self.cfg.get("at").list(); Some((a.first()?.num()? as i32, a.get(1)?.num()? as i32)) }
    pub fn stay(&mut self, p: (i32, i32)) { self.cfg.set("at", vec![V::from(p.0), V::from(p.1)]); }
}

#[cfg(test)]
mod tests { use super::*;
    fn app(dark: bool) -> App { let (tx, _) = std::sync::mpsc::channel(); let (_, rx) = std::sync::mpsc::channel(); App::new(crate::obj! {}, dark, tx, rx) }
    fn shot(a: &mut App, s: f32) -> (Vec<u32>, i32, i32) {
        let (w, h) = a.size(s, 900.0);
        let (w, h) = ((w * s).round() as i32, (h * s).round() as i32);
        let mut px = vec![0; (w * h) as usize];
        for _ in 0..400 { if a.paint(&mut px, w, h).is_none() { break } a.last = Some(Instant::now() - std::time::Duration::from_millis(50)) }
        (px, w, h)
    }
    fn save(name: &str, (px, w, h): &(Vec<u32>, i32, i32)) {
        let mut o = b"BM".to_vec();
        for v in [54 + w * h * 4, 0, 54, 40, *w, -h, 0x20_0001, 0, 0, 0, 0, 0, 0] { o.extend(v.to_le_bytes()) }
        for p in px { o.extend(p.to_le_bytes()) }
        let d = concat!(env!("CARGO_MANIFEST_DIR"), "/target");
        std::fs::create_dir_all(d).unwrap();
        std::fs::write(format!("{d}/{name}.bmp"), o).unwrap();
    }
    /// Vẽ mọi màn hình ra `target/*.bmp`: sáng, tối, bốn thứ tiếng, hai tỉ lệ. Mở ra xem trước khi giao.
    #[test] fn draws_every_screen() {
        for (i, code) in lang::CODES.iter().enumerate() { for dark in [false, true] {
            lang::set(i);
            let (mut a, s) = (app(dark), if i % 2 == 0 { 1.0 } else { 1.5 });
            a.notes = vec!["Xin chào! Đây là một ghi chú dài để thử xuống dòng, có đủ dấu: ế, ự, ỡ, ẵ.".into(), "Привет, как дела?".into(), "你好，这是一条用来测试自动换行的比较长的中文笔记，没有空格。".into(), "Hello 👋 AV To".into()];
            let n = |p: &str| format!("{p}-{code}-{}", if dark { "dark" } else { "light" });
            let p = shot(&mut a, s);
            assert!(p.0[0] >> 24 < 20 && p.0[(p.1 * p.2 / 2 + p.1 / 2) as usize] >> 24 == 255); // góc trong, giữa đặc
            save(&n("chinh"), &p);
            a.act(Act::Gear); a.fresh = true;
            save(&n("caidat"), &shot(&mut a, s));
            a.act(Act::Open("lang"));
            save(&n("danhsach"), &shot(&mut a, s));
            a.act(Act::Cancel); a.act(Act::Ask);
            save(&n("go"), &shot(&mut a, s));
            // Chữ dài nhất cũng không được chạm mép hay bị cắt.
            for z in [lang::DARK, lang::UNINSTALL, lang::UPDATE, lang::SETTINGS] { let l = a.fonts.lay(t(z), text(15), 9999.0, 1); assert!(l.w < W - P * 2.0 - 95.0, "{}", t(z)) }
        } }
    }
    #[test] fn clicks_and_keys() {
        let mut a = app(false);
        shot(&mut a, 1.0);
        a.mouse = (M + W - 100.0, M + 28.0);
        assert_eq!(a.hit(), Act::Gear);
        a.act(Act::Gear); shot(&mut a, 1.0);
        a.mouse = (M + W / 2.0, M + H - 40.0);
        assert_eq!(a.hit(), Act::Ask);
        // Ngôn ngữ: bấm hàng mở danh sách, chọn xong tự đóng.
        a.mouse = (M + 200.0, M + 139.0);
        assert_eq!(a.hit(), Act::Open("lang"));
        a.act(Act::Open("lang")); shot(&mut a, 1.0);
        a.mouse = (M + 300.0, M + 160.0 + 42.0 * 2.5);
        assert_eq!(a.hit(), Act::Lang(2));
        a.mouse = (M + 40.0, M + 90.0);
        assert_eq!(a.hit(), Act::Cancel);
        a.escape(); assert!(a.open.is_none() && a.settings);
        shot(&mut a, 1.0);
        a.act(Act::Ask); shot(&mut a, 1.0);
        a.tab(false);
        assert_eq!(a.press(), Act::Uninstall);
        a.mouse = (M + W / 2.0, M + 90.0); // trang bị che không bấm được
        assert_eq!(a.hit(), Act::Cancel);
        a.escape(); assert!(!a.ask && a.settings);
        a.escape(); assert!(!a.settings);
        a.act(Act::Dark); a.stay((5, 6));
        assert!(a.config().b("dark") && a.spot() == Some((5, 6)));
    }
    /// Bấm loạn: hàng trăm thao tác ngẫu nhiên, lặp lại được nhờ hạt giống cố định. Phần xử lý không nối vào nên không có hành động thật nào xảy ra.
    #[test] fn survives_random_use() {
        let (mut a, mut n) = (app(false), 7u32);
        let mut any = |k: u32| { n ^= n << 13; n ^= n >> 17; n ^= n << 5; n % k };
        for step in 0..400 {
            let s = [1.0, 1.25, 1.5][any(40) as usize / 19];
            shot(&mut a, s);
            for z in &a.zones { assert!(z.0.r >= z.0.x && z.0.b >= z.0.y && !z.0.x.is_nan(), "bước {step}: vùng bấm hỏng {:?}", z.1) }
            match any(10) {
                0 => a.wheel(any(400) as f32 - 200.0),
                1 => { a.tab(any(2) == 0); }
                2 => a.escape(),
                3 => { let p = a.press(); a.act(p) }
                4 => { let t = ["", "a", "Xin chào", "a\nb\n\nc", "👨‍👩‍👧 مرحبا"][any(5) as usize]; a.edit.set(t); a.act(Act::Send) }
                _ => { a.mouse = (any(420) as f32, any(600) as f32); let h = a.hit(); a.act(h) }
            }
        }
        lang::set(0);
    }
    /// Chữ lạ và rất dài: không sập, không tràn khung.
    #[test] fn survives_odd_text() {
        let mut a = app(true);
        let long = "không-có-dấu-cách".repeat(400);
        for s in ["", " ", "\n\n\n", "\0\u{1}\u{202e}\u{feff}", "e\u{301}\u{302}\u{303}", "👨‍👩‍👧‍👦🇻🇳", "\u{10ffff}", "العربية עברית ไทย", &long] {
            let l = a.fonts.lay(s, text(15), 200.0, 99);
            assert!(l.w <= 201.0 && l.h.is_finite(), "{:.20} rộng {}", s, l.w);
            a.notes.push(s.into());
        }
        shot(&mut a, 1.0);
    }
    /// Cấu hình sai kiểu vẫn mở được.
    #[test] fn survives_bad_config() {
        for s in ["null", "[]", r#"{"at":["x"],"dark":7,"lang":{}}"#, r#"{"at":[1e300,-1e300]}"#] {
            let ((tx, _), (_, rx)) = (std::sync::mpsc::channel(), std::sync::mpsc::channel());
            let mut a = App::new(crate::engine::json::parse(s).unwrap(), false, tx, rx);
            shot(&mut a, 1.0); a.spot(); a.config();
        }
    }
    /// Chữ đủ rõ trên nền ở cả hai giao diện, theo cách tính tương phản WCAG.
    #[test] fn readable_colours() {
        let lum = |c: u32| [(16, 0.2126), (8, 0.7152), (0, 0.0722)].iter().map(|(s, k)| { let v = (c >> s & 255) as f64 / 255.0; k * if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }).sum::<f64>();
        for th in [super::super::theme::LIGHT, super::super::theme::DARK] {
            for (what, c, least) in [("ink", th.ink, 7.0), ("dim", th.dim, 3.0), ("accent", th.accent, 3.0), ("red", th.red, 3.0)] {
                let (a, b) = (lum(c), lum(th.card));
                let k = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                assert!(k >= least, "{what}: {k:.1}, cần {least}");
            }
        }
    }
    /// Tốc độ vẽ, chỉ tính ở bản release: `cargo test --release speed -- --nocapture`
    #[test] fn speed() {
        if cfg!(debug_assertions) { return }
        let mut a = app(true);
        a.notes = vec!["Một ghi chú để đo tốc độ vẽ của app.".into(); 8];
        for s in [1.0, 1.5, 2.0] {
            let (mut px, w, h) = shot(&mut a, s);
            let mut l: Vec<f64> = (0..100).map(|_| { let t = Instant::now(); a.paint(&mut px, w, h); t.elapsed().as_secs_f64() * 1000.0 }).collect();
            l.sort_by(f64::total_cmp);
            println!("vẽ ở tỉ lệ {s}: thường {:.2} ms, chậm {:.2} ms", l[50], l[95]);
            assert!(l[50] < 8.0, "vẽ quá chậm, chuyển động sẽ giật");
        }
    }
}
