//! Bảng cài đặt: Poster, Live, Theme, CLI. Mỗi mục một thẻ, đổi là lưu ngay.
use super::*;
const ROW: f32 = 44.0;
const GAP: f32 = 8.0;

impl App {
    fn open(&self, k: &str, on: bool) -> f32 { let v = self.anims.get(k).copied().unwrap_or(on as u8 as f32); v * v * (3.0 - 2.0 * v) }
    pub fn settings_h(&self) -> f32 {
        PAD * 2.0 + 42.0 + 3.0 * (ROW + GAP) + (ROW + GAP) * self.open("live", self.cfg.live) + 28.0
    }
    fn label(&mut self, r: R, s: &str) { self.g().line(s, med(14), rc(r.x + 14.0, r.y, r.w() - 66.0, ROW), INK); }
    /// Công tắc trượt ở mép phải; bấm cả hàng cũng được.
    fn switch(&mut self, r: R, k: &str, on: bool, dt: f32, a: Act) {
        let v = self.anim(k, on, dt);
        self.zone(rc(r.x, r.y, r.w(), ROW), a);
        let q = rc(r.r - 54.0, r.y + 10.0, 42.0, 24.0);
        self.g().fill(q, 12.0, 0x4e4e4e);
        if v > 0.0 { self.g().fill(q, 12.0, ((v * 255.0) as u32).max(1) << 24 | INK) }
        // Núm trắng khi tắt, đổi sang màu ngược với thanh khi bật.
        let c = if theme() == 3 { 255 } else { 255 - (v * 237.0) as u32 };
        self.g().dye(rc(q.x + 3.0 + 18.0 * v, q.y + 3.0, 18.0, 18.0), 9.0, c << 16 | c << 8 | c);
    }
    pub fn settings_ui(&mut self, x: f32, mut y: f32, dt: f32, t: f32) {
        let half = (IN - GAP) / 2.0;
        let (poster, live) = (self.cfg.poster, self.cfg.live);
        for (i, name, k, on, a) in [(0.0, "Poster", "poster", poster, Act::Poster), (1.0, "Live", "live", live, Act::Live)] {
            let r = rc(x + i * (half + GAP), y, half, ROW);
            self.g().fill(r, 14.0, BOX);
            let get = self.gets[i as usize].as_ref().map(|g| format!("Tải {}%", g.got));
            self.label(r, get.as_deref().unwrap_or(name));
            self.switch(r, k, on, dt, a);
        }
        y += ROW + GAP;
        // Giọng đọc của live chat: hai mũi tên để đổi.
        let more = (ROW + GAP) * self.open("live", live);
        if more > 1.0 {
        self.g().clip(rc(x, y, IN, more));
        let r = rc(x, y, IN, ROW);
        self.g().fill(r, 14.0, BOX);
        let (name, kind) = &say::names()[say::index(&self.cfg.voice)];
        self.label(r, kind);
        let q = rc(r.r - 172.0, y + 7.0, 162.0, 30.0);
        self.g().fill(q, 15.0, FIELD);
        self.g().mid(name, med(13), q, INK);
        for (icon, d, bx) in [("left", -1, q.x), ("right", 1, q.r - 30.0)] {
            let b = rc(bx, q.y, 30.0, 30.0);
            let hot = self.zone(b, Act::Voice(d));
            self.g().icon(icon, 15.0, b, if hot { INK } else { DIM });
        }
        self.g().unclip();
        }
        y += more;
        // Theme: mỗi ô là màu nền thật của bộ đó.
        let r = rc(x, y, IN, ROW);
        self.g().fill(r, 14.0, BOX);
        self.label(r, "Theme");
        for (i, l) in orb::LOOKS.into_iter().enumerate() {
            let q = rc(r.r - 10.0 - (4 - i) as f32 * 48.0 + 6.0, y + 7.0, 42.0, 30.0);
            let hot = self.zone(q.pad(-3.0), Act::Look(l));
            let on = self.cfg.look == l;
            self.g().fill(q.pad(-2.0), 12.0, if on { INK } else if hot { DIM } else { 0x454545 });
            self.g().dye(q, 10.0, tint(PANEL, i));
            let s = self.s;
            orb::orb(self.g(), ((q.x + q.r) / 2.0, (q.y + q.b) / 2.0), 20.0, t, Phase::Idle, l, s, false);
        }
        y += ROW + GAP;
        // CLI: ba nút, thanh trắng trượt sang bên đang chọn.
        let r = rc(x, y, IN, ROW);
        self.g().fill(r, 14.0, BOX);
        self.label(r, "CLI");
        const CLIS: [(&str, &str); 3] = [("hermes", "Hermes"), ("claude", "Claude"), ("codex", "Codex")];
        let (on, q) = (CLIS.iter().position(|c| c.0 == self.cfg.cli).unwrap_or(0), rc(r.r - 220.0, y + 7.0, 210.0, 30.0));
        let v = self.anim("cli1", on > 0, dt) + self.anim("cli2", on > 1, dt);
        self.g().fill(q, 15.0, FIELD);
        self.g().fill(rc(q.x + 3.0 + 68.0 * v, q.y + 3.0, 68.0, 24.0), 12.0, INK);
        for (i, (id, name)) in CLIS.into_iter().enumerate() {
            let c = rc(q.x + 3.0 + 68.0 * i as f32, q.y, 68.0, 30.0);
            self.zone(c, Act::Cli(id));
            let l = if i == 0 { api::Link::Unknown } else { api::link(id) };
            self.g().mid(name, med(13), c, if on == i { DARK } else if l == api::Link::Missing { 0x5c5c5c } else { DIM });
            // Chấm xanh: đã nối; vàng: có trên máy nhưng chưa đăng nhập; không có chấm: chưa cài.
            let dot = match l { api::Link::Ready => 0x2fb457, api::Link::Out => 0xf0a020, _ => continue };
            self.g().dye(rc(c.r - 10.0, c.y + 6.0, 6.0, 6.0), 3.0, dot);
        }
        y += ROW + GAP;
        let q = rc(x + IN - 104.0, y, 100.0, 28.0);
        if self.zone(q, Act::Uninstall) { self.g().fill(q, 9.0, 0x33181c) }
        self.g().mid("Gỡ cài đặt", med(13), q, BAD);
    }
}
