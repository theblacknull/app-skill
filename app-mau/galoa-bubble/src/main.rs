//! Bong bóng Galoa: quả cầu nổi và khung chat nhỏ. Bấm quả cầu để chat, kéo để dời, Esc để thu lại.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod api;
mod board;
mod chats;
mod config;
mod ear;
mod echo;
mod fix;
mod geom;
mod install;
mod orb;
mod os;
mod paint;
mod phone;
mod photo;
mod say;
mod settings;
mod thumb;
mod tts;
mod voice;
mod win;

use hermes::{json, obj};
use api::Event;
use config::Config;
use ear::{Ear, Heard};
use say::{Cutter, Mouth, Said};
use orb::Phase;
use os::{wake, Edit};
use paint::*;
use std::{collections::HashMap, sync::{Arc, atomic::{AtomicBool, Ordering::SeqCst}, mpsc::{channel, Receiver}}, time::Instant};

pub const ORB: f32 = 56.0;
const CARD: f32 = 340.0;
const PAD: f32 = 12.0;
/// Khoảng hở giữa khung chat và bảng bên cạnh.
const AWAY: f32 = 24.0;
/// Bề rộng phần trong của khung.
const IN: f32 = CARD - PAD * 2.0;
/// Bề rộng chữ lớn nhất trong một tin.
const SAY: f32 = IN * 0.84 - 24.0;
// Bộ màu Midnight của Galoa.
pub const PANEL: u32 = 0x0e0e0e;
pub const BOX: u32 = 0x282828;
const FIELD: u32 = 0x1b1b1b;
const LINE: u32 = 0x323232;
const HOVER: u32 = 0x3a3a3a;
const INK: u32 = 0xffffff;
const DIM: u32 = 0xa6a6a6;
const DARK: u32 = 0x121212;
const BAD: u32 = 0xff5667;

/// Việc xảy ra khi bấm một vùng.
#[derive(Clone, PartialEq)]
pub enum Act { Open, Quit, Close, Gear, New, Chats, Old(u32), File, Unfile(usize), See(String), Word(usize), Copy, Send, Menu, Model(String), Cli(&'static str), Look(&'static str), Grip, Fix, Mic, Voice(i32), Poster, Live, Photo(String), Canvas, Undo, Outside, Hide, Shut, Grow(bool), Paint(u32), Erase, Write, Save, AddText, AddPic, Twin, Front, Uninstall, Bar, Nothing }
/// Tin nhắn; có `art` thì là nút mở lại ảnh đó.
struct Msg { me: bool, text: String, lay: Option<Lay>, art: Option<String>, /** Đường dẫn các tệp gửi kèm. */ files: Vec<String> }
impl Msg {
    fn shown(&self) -> String { clean(&self.text) }
    /// Chiều cao phần tệp và phần chữ; tệp nằm trên, chữ nằm dưới.
    fn tall(&self) -> (f32, f32) { (flow(&self.files, IN).1, if self.text.trim().is_empty() { 0.0 } else { self.lay.as_ref().map_or(0.0, |l| l.h + 14.0) }) }
}
fn file_name(f: &str) -> String { std::path::Path::new(f).file_name().unwrap_or_default().to_string_lossy().into_owned() }
/// Chiều cao một tệp, cả lúc chờ gửi lẫn trong tin đã gửi.
const SMALL: f32 = 32.0;
thread_local! { /** Bề rộng tên từng tệp, đo một lần. */ static WIDTHS: std::cell::RefCell<HashMap<String, f32>> = Default::default(); }
/// Tệp nằm một hàng cho tới chừng này; nhiều hơn mới thêm hàng.
const ROW: usize = 6;
/// Xếp tệp: ảnh là ô vuông, tệp khác là thẻ vừa khít tên, đông thì các thẻ dài hẹp lại cho đủ một hàng. Trả về chỗ từng tệp và chiều cao kể cả khoảng cách ở dưới.
fn flow(files: &[String], wide: f32) -> (Vec<R>, f32) {
    let mut l = vec![];
    for (n, row) in files.chunks(ROW).enumerate() {
        let w: Vec<f32> = row.iter().map(|f| if api::is_picture(f) { SMALL } else { 28.0 + WIDTHS.with(|w| w.borrow().get(f).copied().unwrap_or(60.0)).min(84.0) + 14.0 }).collect();
        let room = wide - 6.0 * (row.len() - 1) as f32;
        let mut most = 126.0;
        while most > SMALL && w.iter().map(|w| w.min(most)).sum::<f32>() > room { most -= 1.0 }
        let mut x = 0.0;
        for w in w { let w = w.min(most); l.push(rc(x, n as f32 * (SMALL + 6.0), w, SMALL)); x += w + 6.0 }
    }
    (l, files.len().div_ceil(ROW) as f32 * (SMALL + 6.0))
}
/// Số tệp nhiều nhất gửi kèm một tin.
const MOST: usize = 12;
/// Chỗ đặt ô nhập trong lần vẽ này: ô, khung (điểm).
type Place = (usize, R);
/// Live chat: vừa nghe vừa đọc. `mute` là không đọc câu này, `mine` là câu này đáp lời nói,
/// `open` là người dùng còn đang nói, `next` là lời đợi gửi, `aside` là lời dặn kèm cho AI, `calm` là lúc bộ lọc tiếng loa đã quen.
struct Live { mouth: Mouth, cut: Cutter, mute: bool, mine: bool, open: bool, next: String, aside: String, calm: Option<f32> }
/// Dặn một lần khi bắt đầu nói chuyện; không hiện trong khung chat.
const SPOKEN: &str = "\n\n[Voice call: your reply is read aloud. Talk like on the phone, a few short sentences, no lists or markdown, unless asked for more.]";
/// Phần của câu trả lời đã đọc ra loa, tính tới câu cuối đã nghe.
fn told(all: &str, heard: &str) -> usize { heard.lines().fold(0, |at, l| all[at..].find(l).map_or(at, |i| at + i + l.len())) }

pub struct App {
    cfg: Config, chat: bool, settings: bool, menu: Option<R>, msgs: Vec<Msg>, error: String,
    worker: Option<api::Worker>, tx: api::Tx, rx: Receiver<(u32, Event)>, run: u32, session: String, busy: bool, streaming: bool, until: f32,
    g: Option<Gfx>, s: f32, t0: Instant, last: f32, anims: HashMap<String, f32>, moving: bool,
    zones: Vec<(R, Act)>, mouse: (f32, f32), scroll: f32, max_scroll: f32, view: R, models: Vec<String>,
    /// 0 ô soạn tin, 1 ô sửa chữ trong ảnh.
    edits: [Edit; 2], places: Vec<Place>, hole: Option<R>, lines: i32,
    /// Lần cuối có người dùng, để tắt Claude khi bỏ không.
    used: f32,
    /// Đang nghe: chữ có sẵn trước khi nói, dòng báo ở đầu khung, và có gửi luôn khi nghe xong không.
    ear: Option<Ear>, before: String, note: String, then_send: bool, live: Option<Live>, /** Câu đang trả lời đã bị ngắt: phần tới muộn thì bỏ. */ drop: bool,
    /// Ảnh của câu đang trả lời: rỗng là đang làm, có đường dẫn là đã lưu.
    art: Option<String>,
    /// Bảng ảnh; đang tải plugin ảnh và live chat; chỗ bấm chuột phải của menu ảnh; chỗ đặt bảng bên cạnh so với khung chat.
    /// Số của cuộc chat đang mở; danh sách lịch sử đang hiện hay không, các cuộc trong đó và đã cuộn qua mấy cuộc.
    id: u32, hist: bool, old: Vec<(u32, String)>, skip: usize,
    /// Tệp chờ gửi, và tin vừa gửi cho AI để gửi lại khi cần.
    /// Chữ đang chọn trong tin nhắn: tin thứ mấy, từ đâu tới đâu (UTF-16). Chỗ đặt chữ của các tin trong lần vẽ này.
    pick: Option<(usize, usize, usize)>, spots: Vec<(usize, f32, f32)>,
    /// Nút "Sao chép" đang hiện ở đâu và chép gì (true là tệp); báo đã chép tới lúc nào.
    copy: Option<((f32, f32), String, bool)>, copied: f32, hush: bool,
    files: Vec<String>, thumbs: thumb::Thumbs, asked: (String, Vec<String>),
    board: Option<board::Board>, gets: [Option<Get>; 2], pop: Option<(f32, f32)>, side: R, room: f32, aim: bool, retype: Option<f32>,
}
/// Một thứ đang tải về: phần trăm, và cờ dừng khi tắt công tắc.
struct Get { rx: Receiver<Result<u32, String>>, stop: Arc<AtomicBool>, got: u32 }
impl Drop for Get { fn drop(&mut self) { self.stop.store(true, SeqCst) } }
/// Kích thước phần nhìn thấy và phần trong suốt chừa quanh nó (trái, trên, phải, dưới).
pub struct Shape { pub w: f32, pub h: f32, pub gap: [f32; 4] }

impl App {
    pub fn new(edits: [Edit; 2]) -> App {
        let (tx, rx) = channel();
        let cfg = Config::load();
        set_theme(orb::theme(&cfg.look));
        let bell = tx.clone();
        std::thread::spawn(move || loop { for t in hermes::idle() { if bell.send((0, Event::Note(t))).is_err() { return } wake() } std::thread::sleep(std::time::Duration::from_secs(5)) });
        api::check(tx.clone(), wake);
        let mut a = App { models: vec![], id: chats::next(&chats::dir()), hist: false, old: vec![], skip: 0, pick: None, spots: vec![], copy: None, copied: 0.0, hush: false, files: vec![], thumbs: thumb::Thumbs::new(), asked: Default::default(), cfg, chat: false, settings: false, menu: None, msgs: vec![], error: String::new(), worker: None, tx, rx, run: 0, session: String::new(), busy: false, streaming: false, until: 0.0,
            g: None, s: 0.0, t0: Instant::now(), last: 0.0, anims: HashMap::new(), moving: false, zones: vec![], mouse: (-1.0, -1.0), scroll: 0.0, max_scroll: 0.0, view: R::default(), edits, places: vec![], hole: None, lines: 0, used: 0.0, ear: None, before: String::new(), note: String::new(), then_send: false, drop: false, live: None, art: None, board: None, gets: [None, None], pop: None, side: R::default(), room: 0.0, aim: false, retype: None };
        a.settle();
        a
    }
    fn now(&self) -> f32 { self.t0.elapsed().as_secs_f32() }
    /// Claude chiếm khoảng 400 MB RAM, nên bỏ không thì tắt; lần sau `--resume` nối lại đúng chuyện cũ.
    fn rest(&mut self) { if !self.busy && self.worker.is_some() && self.now() - self.used > if self.chat { 150.0 } else { 45.0 } { self.worker = None; self.run += 1; if !self.chat { self.board = None } } }
    fn phase(&self) -> Phase { if self.streaming || self.live.as_ref().is_some_and(|l| l.mouth.talking()) || !self.busy && self.now() < self.until { Phase::Speaking } else if self.busy { Phase::Working } else { Phase::Idle } }
    fn g(&mut self) -> &mut Gfx { self.g.as_mut().unwrap() }
    /// Vùng bấm; trả về chuột có đang ở trên không. Khi menu mở thì chỉ menu nhận chuột.
    fn zone(&mut self, r: R, a: Act) -> bool { self.zones.push((r, a)); r.has(self.mouse) && !self.menu.is_some_and(|m| m.has(self.mouse)) }
    /// Giá trị trượt êm từ 0 tới 1 trong 0,16 giây.
    fn anim(&mut self, k: &str, on: bool, dt: f32) -> f32 {
        let to = on as u8 as f32;
        let v = self.anims.entry(k.into()).or_insert(to);
        *v += (to - *v).clamp(-dt / 0.16, dt / 0.16);
        self.moving |= *v != to;
        *v * *v * (3.0 - 2.0 * *v)
    }

    // ---- Trò chuyện ----
    /// Danh sách model của CLI đang dùng; chưa chọn hoặc tên không hợp thì lấy model mặc định.
    fn settle(&mut self) {
        let b = api::brain(&self.cfg);
        self.models = config::models(b);
        if !self.models.contains(&self.cfg.model) { self.cfg.model = if b == "codex" || self.cfg.cli == "hermes" && hermes::provider() == "api" { "" } else { config::MODEL }.into() }
    }
    /// Lưu cuộc chat đang mở; chưa có tin nào thì không lưu.
    pub fn keep(&mut self) { if !self.msgs.is_empty() { if let Err(e) = chats::save(&chats::dir(), self.id, &self.session, &self.cfg.cli, &self.msgs) { self.error = format!("Không lưu được cuộc chat: {e}") } } }
    /// Cất cuộc đang mở rồi mở cuộc `id`, hoặc cuộc mới.
    fn turn_to(&mut self, id: Option<u32>) {
        self.keep();
        self.live = None;
        self.deaf();
        (self.drop, self.board, self.worker, self.art, self.busy, self.streaming, self.scroll) = (false, None, None, None, false, false, 0.0);
        self.run += 1;
        self.session.clear();
        self.msgs.clear();
        self.pick = None;
        self.error.clear();
        self.files.clear();
        self.thumbs.clear();
        self.id = chats::next(&chats::dir());
        if let Some((i, c)) = id.and_then(|i| Some((i, chats::load(&chats::dir(), i)?))) { (self.id, self.msgs) = (i, c.msgs); if c.cli == self.cfg.cli { self.session = c.session } }
        self.error = api::trouble(&self.cfg).unwrap_or_default();
        if self.error.is_empty() { let _ = self.warm(); }
    }
    /// AI không còn nhớ cuộc này (đổi CLI, hoặc Codex vốn hỏi từng câu) thì kể lại phần cuối.
    fn recall(&self) -> String {
        if self.msgs.is_empty() || self.cfg.cli != "codex" && !self.session.is_empty() { return String::new() }
        let t = self.msgs.iter().map(|m| format!("{}: {}{}", if m.me { "User" } else { "Assistant" }, m.text, m.files.iter().map(|f| format!("\n[File: {f}]")).collect::<String>())).collect::<Vec<_>>().join("\n\n");
        let n = t.chars().count().saturating_sub(12000);
        format!("Conversation so far:\n{}\n\n---\nThe person's new message:\n", t.chars().skip(n).collect::<String>())
    }
    fn attach(&mut self, l: &str) {
        for p in l.split('\n') {
            if self.files.len() == MOST { self.error = format!("Gửi kèm tối đa {MOST} tệp mỗi tin."); return }
            if let Err(e) = api::fits(&self.cfg, p) { self.error = e; continue }
            // Plugin làm ảnh chỉ dùng được ảnh trong thư mục của nó.
            let p = if self.cfg.poster && api::is_picture(p) { photo::bring(p).unwrap_or_else(|| p.into()) } else { p.into() };
            if !self.files.contains(&p) { self.files.push(p) }
        }
    }
    /// Nhận tệp vừa chọn, dán hoặc kéo thả vào.
    pub fn add(&mut self, l: &str) { self.leave(); if !self.chat { self.act(Act::Open) } self.error.clear(); self.attach(l); self.used = self.now(); self.focus() }
    /// Vẽ một tệp: ảnh thì hiện ảnh, còn lại là thẻ một dòng có tên tệp.
    fn tile(&mut self, f: &str, r: R, back: u32) {
        let round = 9.0;
        self.g().fill(r, round, back);
        if api::is_picture(f) {
            let n = (r.w() * self.s).round() as u32;
            let mut t = std::mem::replace(&mut self.thumbs, thumb::Thumbs::new());
            if let Some(p) = t.get(f, n, round * self.s) { self.g().photo(&p.px, p.w, p.h, r) } else { self.g().icon("image", 18.0, r, DIM) }
            self.thumbs = t;
            return
        }
        // Thẻ hẹp thì bỏ biểu tượng, nhường chỗ cho tên.
        let a = if r.w() < 66.0 { 7.0 } else { self.g().icon("file", 15.0, rc(r.x + 8.0, r.y, 16.0, r.h()), DIM); 28.0 };
        self.g().line(&file_name(f), text(12), rc(r.x + a, r.y, r.w() - a - if a < 28.0 { 5.0 } else { 13.0 }, r.h()), INK);
    }
    /// Bắt đầu chọn chữ ở tin `i`.
    pub fn mark(&mut self, i: usize, p: (f32, f32)) { self.hush = self.menu.is_some(); self.shut_menu(); let at = self.place(i, p); self.pick = Some((i, at, at)) }
    /// Nhả chuột sau khi chọn; bấm chỉ để đóng nút đang hiện thì thôi.
    pub fn marked(&mut self, p: (f32, f32)) { if !self.hush || self.picked_text().is_some() { self.offer(p) } }
    pub fn stretch(&mut self, p: (f32, f32)) { if let Some((i, a, _)) = self.pick { self.pick = Some((i, a, self.place(i, p))) } }
    pub fn unpick(&mut self) { self.pick = None }
    fn place(&self, i: usize, p: (f32, f32)) -> usize { let s = self.spots.iter().find(|s| s.0 == i); match (s, self.msgs.get(i).and_then(|m| m.lay.as_ref())) { (Some(s), Some(l)) => l.at(p.0 - s.1, p.1 - s.2), _ => 0 } }
    /// Phần chữ đang chọn, None nếu chưa chọn gì.
    fn picked_text(&self) -> Option<String> {
        let (i, a, b) = self.pick?;
        let t: Vec<u16> = self.msgs.get(i)?.shown().encode_utf16().collect();
        let (a, b) = (a.min(b), a.max(b).min(t.len()));
        (a < b).then(|| String::from_utf16_lossy(&t[a..b]))
    }
    /// Chép chữ đang chọn; false nếu không có.
    pub fn copy_pick(&mut self) -> bool { let Some(t) = self.picked_text() else { return false }; self.shut_menu(); self.save_copy(&t, false); true }
    fn save_copy(&mut self, t: &str, file: bool) { if os::copy(t, file) { self.copied = self.now() + 1.5 } }
    /// Hiện nút "Sao chép" cho thứ nằm ở `p`: phần chữ đang chọn, cả tin, hoặc tệp.
    pub fn offer(&mut self, p: (f32, f32)) {
        let act = self.hit(p);
        self.shut_menu();
        let what = match (self.picked_text(), act) {
            (Some(t), _) => (t, false),
            (_, Act::Word(i)) => (self.msgs[i].shown(), false),
            (_, Act::Photo(f) | Act::See(f)) => (f, true),
            _ => return,
        };
        (self.copy, self.menu) = (Some((p, what.0, what.1)), Some(R::default()));
    }
    fn copy_ui(&mut self, card: R) {
        let Some((p, _, file)) = self.copy.clone() else { return };
        let (w, h) = (if file { 138.0 } else { 116.0 }, 42.0);
        let r = rc(p.0.min(card.r - PAD - w).max(card.x + PAD), (p.1 + 6.0).min(card.b - PAD - h), w, h);
        (self.menu, self.hole) = (Some(r), Some(r));
        self.zones.push((r, Act::Nothing));
        self.g().fill(r, 13.0, 0x1f1f1f);
        self.g().frame(r, 13.0, 0x454545);
        let q = r.pad(5.0);
        if q.has(self.mouse) { self.g().fill(q, 9.0, HOVER) }
        self.g().icon("copy", 15.0, rc(q.x + 8.0, q.y, 16.0, q.h()), INK);
        self.g().line(if file { "Sao chép tệp" } else { "Sao chép" }, text(13), rc(q.x + 32.0, q.y, q.w() - 36.0, q.h()), INK);
        self.zones.push((q, Act::Copy));
    }
    /// Chưa gõ gì và chưa thêm tệp nào.
    fn blank(&self) -> bool { self.files.is_empty() && self.edits[0].text().trim().is_empty() }
    fn warm(&mut self) -> Result<(), String> {
        if self.cfg.cli == "codex" || self.worker.as_ref().is_some_and(|w| w.key == api::key(&self.cfg)) { return Ok(()) }
        self.worker = None;
        self.run += 1;
        self.used = self.now();
        self.worker = Some(api::start(&self.cfg, &self.session, self.run, self.tx.clone(), wake)?);
        Ok(())
    }
    /// Dò xong CLI: cái đang chọn không có trên máy mà cái kia sẵn sàng thì tự chuyển sang, rồi nối luôn.
    fn linked(&mut self) {
        let other = match &*self.cfg.cli { "claude" => "codex", "codex" => "claude", _ => "" };
        if !other.is_empty() && api::link(&self.cfg.cli) == api::Link::Missing && api::link(other) == api::Link::Ready { self.cfg.cli = other.into(); self.cfg.model.clear(); self.session.clear(); self.worker = None; self.run += 1; let _ = self.cfg.save(); }
        self.settle();
        if self.busy { return }
        self.error = api::trouble(&self.cfg).unwrap_or_default();
        if self.error.is_empty() && self.chat && !self.settings { let _ = self.warm(); }
    }
    /// Áp dụng cài đặt mới; đang trả lời dở thì đợi tới tin sau.
    fn apply(&mut self) {
        if let Err(e) = self.cfg.save() { self.error = e.to_string() }
        if !self.busy && !self.settings { let _ = self.warm(); }
    }
    /// Tải phần còn thiếu của những thứ đang bật; chat vẫn chạy bình thường trong lúc tải.
    fn fetch(&mut self) {
        for (i, need) in [self.cfg.poster && photo::cli().is_none(), self.cfg.live && !say::ready()].into_iter().enumerate() {
            if !need { self.gets[i] = None; continue }
            if self.gets[i].is_some() { continue }
            let ((tx, rx), stop) = (channel(), Arc::new(AtomicBool::new(false)));
            self.gets[i] = Some(Get { rx, stop: stop.clone(), got: 0 });
            std::thread::spawn(move || {
                let say = |n: u32| { let _ = tx.send(Ok(n.min(99))); wake() };
                let r = if i == 0 { photo::fetch(&stop, &say) } else { say::prepare(&stop, &say) };
                let _ = tx.send(r.map(|_| 100));
                wake()
            });
        }
    }
    fn send(&mut self) {
        let text = self.edits[0].text().trim().to_string();
        // Đang nói mà gửi: đợi nốt chữ cuối rồi gửi.
        if let Some(e) = &self.ear { e.stop(); self.then_send = !self.busy; return }
        if !self.blank() && !self.busy { self.post(text) }
    }
    fn post(&mut self, text: String) {
        self.error.clear();
        self.fetch();
        // Lệnh như /help phải đứng đầu tin.
        let past = if text.starts_with('/') { String::new() } else { self.recall() };
        let ask = past + &text + self.live.as_ref().map_or("", |l| &l.aside);
        self.asked = (ask.clone(), self.files.clone());
        let r = if self.cfg.cli != "codex" { self.warm().and_then(|_| self.worker.as_mut().unwrap().send(&ask, &self.asked.1)) } else { self.run += 1; api::ask_codex(self.cfg.clone(), ask, self.files.clone(), self.run, self.tx.clone(), wake); Ok(()) };
        self.scroll = 0.0;
        match r {
            Ok(()) => { self.art = None; let files = std::mem::take(&mut self.files); self.msgs.push(Msg { me: true, text, lay: None, art: None, files }); self.keep(); self.busy = true; self.edits[0].set(""); if let Some(l) = &mut self.live { (l.cut, l.mute, l.mine) = (Cutter::default(), false, true); l.aside.clear() } }
            Err(e) => { self.worker = None; self.edits[0].set(&text); self.error = e }
        }
    }
    fn mic(&mut self) {
        // Trong live, bấm micro là ngắt lời.
        if self.live.is_some() { self.quiet(false); if let Some(l) = &mut self.live { l.open = false; l.next.clear() } return self.edits[0].set("") }
        if let Some(e) = &self.ear { e.stop(); return }
        // Live chat đang tải chính tệp này.
        if self.gets[1].is_some() && !ear::ready() { return }
        self.error.clear();
        self.before = self.edits[0].text().trim_end().into();
        self.note = "Đợi chút…".into();
        self.ear = Some(Ear::start(false, wake));
    }
    fn live(&mut self) {
        let was = self.live.take();
        self.deaf();
        if let Some(l) = was { return self.edits[0].set(&l.next) }
        self.fetch();
        if self.gets[1].is_some() { return }
        self.error.clear();
        self.before.clear();
        self.note = "Đợi chút…".into();
        self.live = Some(Live { mouth: Mouth::start(&self.cfg.voice, wake), cut: Cutter::default(), mute: self.busy, mine: false, open: false, next: String::new(), aside: SPOKEN.into(), calm: None });
    }
    /// Lời không phải để ngắt: tiếng đệm lúc Galoa đang nghĩ hay đang đọc, hoặc micro nghe lại tiếng Galoa.
    fn idle_talk(&self, t: &str) -> bool {
        let Some(l) = &self.live else { return false };
        if l.open || !(self.busy || l.mouth.talking()) { return false }
        let last = self.msgs.last().filter(|m| !m.me).map_or("", |m| &m.text);
        // Galoa vừa hỏi thì "ừ", "vâng" là câu đáp.
        let asked = !self.busy && last.trim_end().chars().rev().take(40).any(|c| c == '?');
        ear::nod(t) && !asked || l.mouth.talking() && ear::echoed(t, last)
    }
    /// Đang nói mà đã ra chữ: ngắt ngay, khỏi đợi nói xong.
    fn listen(&mut self, t: &str) {
        let Some(l) = &self.live else { return };
        if l.open || t.split_whitespace().count() < 2 || ear::unfinished(t) && t.split_whitespace().count() < 3 { return }
        if self.busy && !self.drop || l.mouth.talking() { if self.idle_talk(t) { l.mouth.pause(false) } else { self.quiet(true) } }
    }
    /// Thôi câu đang trả lời. Chưa nghe được gì thì rút cả câu hỏi về để gộp với lời đang nói (`join`); nghe dở thì chỉ giữ phần đã nghe.
    fn quiet(&mut self, join: bool) {
        let Some(l) = &mut self.live else { return };
        let on = l.mouth.talking();
        let heard = l.mouth.hush();
        if self.drop || !(self.busy || on) { return }
        l.open = join;
        if l.mine {
            let at = self.msgs.iter().rposition(|m| m.me).unwrap_or(0);
            let reply = self.msgs.len() - at == 2 && self.msgs[at + 1].art.is_none();
            if heard.is_empty() && join && (reply || self.msgs.len() == at + 1) {
                self.msgs.truncate(at + 1);
                l.next = self.msgs.pop().map(|m| m.text).unwrap_or_default();
                l.aside += "\n\n[They kept talking, so this replaces their previous message. They did not hear your reply to it; do not mention this.]";
            } else if reply && !heard.is_empty() {
                let m = &mut self.msgs[at + 1];
                let n = told(&m.text, &heard);
                if n > 0 && n < m.text.trim_end().len() { m.text.truncate(n); m.text += " …"; m.lay = None }
                l.aside += &format!("\n\n[They interrupted you. They only heard up to: \"{}\"]", hermes::clip(heard.lines().last().unwrap_or(""), 120));
            }
        }
        self.streaming = false;
        if self.busy {
            // Claude báo xong câu dở rồi mới gửi tiếp; Codex thì bỏ hẳn lần chạy cũ.
            if self.cfg.cli != "codex" { self.drop = true; if let Some(w) = &mut self.worker { w.cancel() } } else { self.run += 1; self.busy = false }
        }
    }
    /// Gửi lời đang đợi của live, khi người dùng đã nói xong và Galoa đã rảnh.
    fn next(&mut self) {
        if self.busy { return }
        if let Some(t) = self.live.as_mut().filter(|l| !l.open).map(|l| std::mem::take(&mut l.next)).filter(|t| !t.is_empty()) { self.post(t) }
    }
    /// Giọng đọc báo về; nạp xong thì bắt đầu nghe.
    fn talk(&mut self) {
        while let Some(s) = self.live.as_ref().and_then(|l| l.mouth.rx.try_recv().ok()) {
            self.used = self.now();
            match s {
                Said::Loading(p) => self.note = format!("Tải giọng đọc {p}%"),
                Said::Ready => self.ear = Some(Ear::start(true, wake)),
                Said::Quiet => {}
                Said::Failed(e) => self.error = e,
            }
        }
        let now = self.now();
        if let Some(l) = &mut self.live {
            let on = l.mouth.talking();
            if on { l.calm.get_or_insert(now + 3.0); }
            if let Some(e) = &self.ear { e.hold.store(on, SeqCst); e.work.store(self.busy, SeqCst) }
        }
    }
    /// Tắt micro ngay, giữ chữ đang có.
    fn deaf(&mut self) { self.ear = None; self.then_send = false; self.note.clear() }
    fn hear(&mut self) {
        while let Some(h) = self.ear.as_ref().and_then(|e| e.rx.try_recv().ok()) {
            self.used = self.now();
            match h {
                Heard::Loading(p) => self.note = format!("Tải giọng nói {p}%"),
                Heard::Ready => self.note = "Đang nghe…".into(),
                Heard::Text(t) => { let gap = if self.before.is_empty() { "" } else { " " }; self.edits[0].set(&format!("{}{gap}{t}", self.before)); self.edits[0].end(); if self.live.is_some() { self.listen(&t) } }
                Heard::Failed(e) => self.error = e,
                // Có người nói thì dừng loa ngay; ra chữ mới bỏ hẳn câu đang đọc, không thì đọc tiếp.
                Heard::Voice => if let Some(l) = &self.live { if l.mouth.talking() && l.calm.is_some_and(|t| self.now() > t) { l.mouth.pause(true) } },
                Heard::Nothing => { if let Some(l) = &mut self.live { l.mouth.pause(false); l.open = false } self.next() }
                Heard::Turn(t) => {
                    self.edits[0].set("");
                    if self.idle_talk(&t) { if let Some(l) = &self.live { l.mouth.pause(false) } } else {
                        self.quiet(true);
                        if let Some(l) = &mut self.live { if !l.next.is_empty() { l.next.push(' ') } l.next += &t; l.open = false }
                    }
                    self.next();
                }
                Heard::Done => { let go = self.then_send && self.error.is_empty(); self.deaf(); self.live = None; if go { self.send() } }
            }
        }
    }
    pub fn drain(&mut self) {
        self.hear();
        self.talk();
        if let Some(t) = self.board.as_mut().and_then(|b| b.drain()) { self.aim = self.edits[1].text() != t; self.edits[1].set(&t); self.retype = None }
        for i in 0..2 { while let Some(r) = self.gets[i].as_ref().and_then(|g| g.rx.try_recv().ok()) {
            match r {
                Ok(100) => { self.gets[i] = None; if i == 0 && !self.busy && self.worker.is_some() { let _ = self.warm(); } }
                Ok(n) => self.gets[i].as_mut().unwrap().got = n,
                Err(e) => { self.gets[i] = None; self.error = e }
            }
        } }
        while let Ok((run, e)) = self.rx.try_recv() {
            // Lời nhắc tới giờ: mở khung chat ra cho thấy.
            if let Event::Note(text) = e { if let Some(l) = self.live.as_mut().filter(|l| !l.mute && !self.drop && !self.streaming) { for p in l.cut.feed(&(text.clone() + "\n")) { l.mouth.say(p) } } let at = self.msgs.len() - self.streaming as usize; self.msgs.insert(at, Msg { me: false, text, lay: None, art: None, files: vec![] }); self.chat = true; self.scroll = 0.0; self.keep(); continue }
            // Kết quả dò CLI không thuộc lượt chạy nào.
            if matches!(e, Event::Linked) { self.linked(); continue }
            if run != self.run { continue }
            match e {
                Event::Session(s) => self.session = s,
                // Câu đã bị ngắt thì phần tới muộn không hiện, không đọc.
                Event::Delta(_) if self.drop => {}
                Event::Reply(_) | Event::Failed(_) if self.drop => { (self.busy, self.streaming) = (false, false); self.drop = false; self.used = self.now(); self.next() }
                Event::Delta(d) => {
                    if !self.streaming { self.streaming = true; self.msgs.push(Msg { me: false, text: String::new(), lay: None, art: None, files: vec![] }) }
                    let m = self.msgs.last_mut().unwrap();
                    m.text += &d;
                    m.lay = None;
                    if let Some(l) = self.live.as_mut().filter(|l| !l.mute) { for p in l.cut.feed(&d) { l.mouth.say(p) } }
                }
                Event::Reply(text) => {
                    if let Some(l) = &mut self.live {
                        if !l.mute { if !self.streaming { for p in l.cut.feed(&text) { l.mouth.say(p) } } for p in l.cut.feed("\n") { l.mouth.say(p) } l.mouth.end() }
                    }
                    // Câu bị ngắt thì giữ phần đã hiện.
                    if !text.is_empty() { if self.streaming { self.msgs.pop(); } self.msgs.push(Msg { me: false, text, lay: None, art: None, files: vec![] }) }
                    if let Some(f) = self.art.take().filter(|f| !f.is_empty()) {
                        self.msgs.retain(|m| m.art.as_ref() != Some(&f));
                        self.msgs.push(Msg { me: false, text: photo::tidy(&f), lay: None, art: Some(f), files: vec![] })
                    }
                    (self.busy, self.streaming, self.until) = (false, false, self.now() + 1.5);
                    self.used = self.now();
                    self.keep();
                    self.next();
                }
                Event::Failed(e) if api::too_old(&e) => {
                    self.worker = None;
                    let again = self.busy.then(|| self.asked.clone());
                    let r = self.warm().and_then(|_| again.map_or(Ok(()), |t| self.worker.as_mut().unwrap().send(&t.0, &t.1)));
                    if let Err(e) = r { self.busy = false; self.error = e }
                }
                Event::Art(f) => { self.used = self.now(); if !f.is_empty() { self.show(&f) } if !f.is_empty() || self.art.is_none() { self.art = Some(f) } }
                Event::Keep => self.used = self.now(),
                Event::Note(_) => {}
                Event::Fixed => { self.error.clear(); api::check(self.tx.clone(), wake) }
                Event::Linked => {}
                Event::Failed(e) => { (self.busy, self.streaming) = (false, false); self.keep(); self.error = e }
                Event::Ended => {
                    self.worker = None;
                    self.drop = false;
                    self.session.clear();
                    if self.busy { (self.busy, self.streaming) = (false, false); self.error = "Claude đã dừng. Gửi lại để chạy tiếp.".into() }
                }
            }
        }
        if self.live.is_some() && !self.error.is_empty() { self.live = None; self.deaf() }
    }

    // ---- Thao tác ----
    pub fn hit(&mut self, p: (f32, f32)) -> Act { self.mouse = p; self.zones.iter().rev().find(|z| z.0.has(p)).map_or(Act::Nothing, |z| z.1.clone()) }
    pub fn act(&mut self, a: Act) {
        let (menu, hist, copy) = (self.menu.is_some(), self.hist, self.copy.take());
        self.shut_menu();
        let a_fix = a == Act::Fix;
        match a.clone() {
            Act::Open => { self.chat = true; self.fetch(); let r = self.warm(); if let Err(e) = r { self.error = e } }
            Act::Close => { self.leave(); self.shrink() }
            Act::Mic => self.mic(),
            Act::Voice(d) => { let v = say::names(); let n = v.len() as i32; let i = say::index(&self.cfg.voice) as i32; self.cfg.voice = v[(i + d).rem_euclid(n) as usize].0.clone(); self.apply() }
            Act::Gear => if self.settings { self.leave() } else { self.live = None; self.deaf(); self.settings = true; api::check(self.tx.clone(), wake) },
            Act::New => self.turn_to(None),
            Act::Copy => if let Some((_, t, file)) = copy { self.save_copy(&t, file) },
            Act::See(f) => os::open(&f),
            Act::Chats => if !hist { (self.hist, self.menu, self.skip, self.old) = (true, Some(R::default()), 0, chats::list(&chats::dir())); if self.msgs.is_empty() { self.old.insert(0, (self.id, String::new())) } },
            Act::Old(i) => if i != self.id { self.turn_to(Some(i)) },
            Act::Unfile(i) => if i < self.files.len() { self.files.remove(i); },
            Act::Send => if self.live.is_some() || self.cfg.live && self.ear.is_none() && !self.busy && self.blank() { self.live() } else { self.send() },
            Act::Menu => if !menu && !self.models.is_empty() { self.menu = Some(R::default()) },
            Act::Model(m) => { self.cfg.model = m; self.apply() }
            Act::Cli(c) => if self.cfg.cli != c { self.keep(); self.cfg.cli = c.into(); self.cfg.model.clear(); self.settle(); self.session.clear(); self.worker = None; self.run += 1; self.apply(); self.error = api::trouble(&self.cfg).unwrap_or_default() },
            Act::Photo(f) => if self.board.as_ref().is_some_and(|b| b.hide && b.file == f) { self.board.as_mut().unwrap().hide = false } else { { self.leave(); self.show(&f) } },
            Act::Poster => { self.cfg.poster ^= true; self.fetch(); self.apply() }
            Act::Live => { self.cfg.live ^= true; if !self.cfg.live { self.live = None; self.deaf() } self.fetch(); self.apply() }
            Act::Undo | Act::Outside | Act::Hide | Act::Shut | Act::Grow(_) | Act::Paint(_) | Act::Erase | Act::Write | Act::AddText | Act::Twin | Act::Front => self.board_act(&a),
            Act::Uninstall => install::remove(),
            Act::Look(l) => { self.cfg.look = l.into(); set_theme(orb::theme(l)); for e in &self.edits { e.redraw() } self.apply() }
            Act::Fix => { api::repair(api::brain(&self.cfg), self.run, self.tx.clone(), wake) }
            _ => {}
        }
        self.used = self.now();
        if a_fix { return }
        self.focus();
    }
    /// Hộp thoại chạy vòng lặp riêng nên mở ngoài `App`, xong mới báo kết quả về đây.
    pub fn picked(&mut self, a: Act, p: Option<String>) { self.shut_menu(); if let Some(p) = p { if a == Act::File { return self.add(&p) } self.write(); if let Some(b) = &mut self.board { b.file_act(a == Act::Save, p) } } }
    /// Việc cần hộp thoại: tên gợi ý khi lưu, None là chọn ảnh để thêm vào.
    pub fn asks(&self, a: &Act) -> Option<Option<String>> { match a { Act::Save => Some(Some(photo::tidy(&self.board.as_ref()?.file))), Act::AddPic | Act::File => Some(None), _ => None } }
    pub fn leave(&mut self) { if self.settings { self.settings = false; self.apply() } }
    pub fn escape(&mut self) { if self.menu.is_some() { self.shut_menu() } else {  if self.settings { self.leave() } else if self.has_board() { self.board = None } else { self.shrink() } } self.focus() }
    /// Vị trí chuột cũ tính theo khung chat, không còn đúng với quả cầu.
    fn shrink(&mut self) { self.live = None; self.deaf(); (self.chat, self.mouse) = (false, (-1.0, -1.0)) }
    fn focus(&self) { if self.chat && !self.settings { self.edits[0].focus() } else { os::focus_main() } }
    pub fn wheel(&mut self, d: f32) { if self.hist { self.skip = if d > 0.0 { self.skip.saturating_sub(1) } else { self.skip + 1 }; return } self.scroll = (self.scroll + d).clamp(0.0, self.max_scroll) }
    pub fn shut_menu(&mut self) { (self.menu, self.pop, self.hist, self.copy) = (None, None, false, None) }
    /// Đang mở danh sách model.
    fn picking(&self) -> bool { self.menu.is_some() && self.pop.is_none() && !self.hist && self.copy.is_none() }
    /// Mở menu chuột phải của bảng ảnh.
    pub fn pop(&mut self, p: (f32, f32)) { (self.menu, self.pop) = (Some(R::default()), Some(p)) }
    /// Chữ trong ô nhập vừa đổi; true nếu số dòng đổi nên khung phải đổi cỡ.
    pub fn typed(&mut self) -> bool { self.live = None; self.deaf(); if self.worker.is_none() && self.chat && !self.busy && !self.settings && self.error.is_empty() { let _ = self.warm(); } self.used = self.now(); let n = self.edits[0].lines(); std::mem::replace(&mut self.lines, n) != n }
    /// Đang gõ ở ô sửa chữ trong ảnh: ngừng tay một chút thì ảnh đổi theo.
    pub fn retyped(&mut self) { self.retype = Some(self.now() + 0.45); self.used = self.now() }
    pub fn is_chat(&self) -> bool { self.chat }

    // ---- Vẽ ----
    /// Nút sửa cho lỗi đang hiện: chưa cài hoặc chưa đăng nhập CLI.
    fn fix(&self) -> Option<&'static str> {
        let e = self.error.to_lowercase();
        if self.error.starts_with(api::MISSING) { Some("Cài đặt ngay") } else if ["not logged in", "/login", "log out and sign in", "oauth token has expired", "codex login", api::LOGIN].iter().any(|k| e.contains(k)) { Some("Đăng nhập") } else { None }
    }
    fn msg_h(&mut self) -> f32 {
        let mut h = 0.0;
        for i in 0..self.msgs.len() {
            if self.msgs[i].lay.is_none() { let t = self.msgs[i].shown(); let l = self.g().lay(&t, text(14), SAY); self.msgs[i].lay = Some(l) }
            let (a, b) = self.msgs[i].tall();
            h += a + b + 10.0;
        }
        h
    }
    /// Đo khung cho lần vẽ này. `room` là chiều cao lớn nhất được dùng.
    pub fn measure(&mut self, s: f32, room: f32) -> Shape {
        if self.s != s { self.s = s; self.g = None; for m in &mut self.msgs { m.lay = None } for e in &self.edits { e.font(s) } }
        if self.g.is_none() { self.g = Gfx::new(s * 96.0) }
        if self.g.is_none() { return Shape { w: ORB, h: ORB, gap: [0.0; 4] } }
        if !self.chat { return Shape { w: ORB, h: ORB, gap: [112.0, 20.0, 20.0, 28.0] } }
        self.room = room;
        let new: Vec<String> = self.files.iter().chain(self.msgs.iter().flat_map(|m| &m.files)).filter(|f| WIDTHS.with(|w| !w.borrow().contains_key(*f))).cloned().collect();
        for f in new { let n = self.g().lay(&file_name(&f), text(12), 4000.0).w; WIDTHS.with(|w| w.borrow_mut().insert(f, n)); }
        let e = if self.error.is_empty() { 0.0 } else { let e = self.error.clone(); self.g().lay(&e, text(13), IN - 8.0).h + 10.0 + if self.fix().is_some() { 38.0 } else { 0.0 } };
        let rest = PAD * 2.0 + 32.0 + 10.0 + e + self.files_h() + self.composer_h();
        let all = self.msg_h();
        // Tệp chờ gửi lấy chỗ của phần tin nhắn, để khung không phình ra.
        let show = (all.clamp(160.0, 260.0) - self.files_h()).max(60.0).min((room - rest).max(40.0));
        self.max_scroll = (all - show).max(0.0);
        self.scroll = self.scroll.min(self.max_scroll);
        self.view = rc(0.0, 0.0, IN, show);
        let h = rest + show;
        // Menu dài hơn khung thì chừa thêm chỗ trong suốt phía trên.
        let up = if self.picking() { (self.menu_h() + 62.0 - h).max(0.0) } else { 0.0 };
        Shape { w: CARD, h, gap: [PAD, PAD + up, PAD, PAD] }
    }
    /// Đặt bảng cài đặt hoặc bảng ảnh cạnh khung chat: bên trái, hết chỗ thì bên phải. `room` là chỗ trống quanh khung chat (trái, trên, phải, dưới).
    /// `pin` là chỗ người dùng đã kéo bảng ảnh tới, tính từ góc trên trái khung chat; khi đó bảng đứng riêng, chỉ giữ cho nằm trong màn hình.
    pub fn dock(&mut self, sh: &mut Shape, room: [f32; 4], pin: Option<(f32, f32)>) {
        self.side = R::default();
        if !self.chat || self.g.is_none() { return }
        let (w, h) = if self.settings { (CARD, self.settings_h()) } else if self.has_board() { (board::WIDE, self.board_h(self.room)) } else { return };
        let far = room[0] < w + AWAY && room[2] > room[0];
        let (x, y) = match pin.filter(|_| !self.settings) {
            Some(p) => (p.0.min(sh.w + room[2] - w).max(-room[0]), p.1.min(sh.h + room[3] - h).max(-room[1])),
            None => (if far { sh.w + AWAY } else { -w - AWAY }, (sh.h - h).max(-room[1])),
        };
        self.side = rc(x, y, w, h);
        let g = &mut sh.gap;
        *g = [g[0].max(PAD - x), g[1].max(PAD - y), g[2].max(x + w - sh.w + PAD), g[3].max(y + h - sh.h + PAD)];
    }
    pub fn has_board(&self) -> bool { self.board.as_ref().is_some_and(|b| !b.hide) }
    /// Bảng ảnh đang hiện, tính từ góc trên trái khung chat.
    pub fn panel(&self) -> Option<R> { (self.has_board() && !self.settings && self.side.w() > 0.0).then_some(self.side) }
    fn menu_h(&self) -> f32 { self.models.len() as f32 * 30.0 + 12.0 }
    /// Chiều cao hàng tệp chờ gửi, nằm ngay trên ô nhập.
    fn files_h(&self) -> f32 { flow(&self.files, IN).1 }
    fn composer_h(&self) -> f32 { 6.0 + self.edits[0].height(2, 6) / self.s + 8.0 + 36.0 + 6.0 }
    /// Vẽ cả khung với góc trên trái phần nhìn thấy ở (x, y). Trả về số mili giây tới lần vẽ sau.
    pub fn paint(&mut self, dc: win::H, px: (i32, i32), x: f32, y: f32, sh: &Shape) -> u32 {
        if self.g.is_none() || !self.g().begin(dc, px.0, px.1) { self.g = None; return 200 }
        let t = self.now();
        let dt = (t - self.last).min(0.05);
        (self.last, self.moving, self.hole) = (t, false, None);
        self.zones.clear();
        self.places.clear();
        if self.retype.is_some_and(|r| t > r) { self.write() }
        let (phase, look) = (self.phase(), self.cfg.look.clone());
        let s = self.s;
        if self.chat {
            let card = rc(x, y, sh.w, sh.h);
            self.zones.push((card, Act::Grip));
            self.g().fill(card, 26.0, PANEL);
            self.g().frame(card, 26.0, LINE);
            let (ix, iy) = (x + PAD, y + PAD);
            let get = self.gets.iter().zip(["Poster", "Live"]).find_map(|(g, n)| g.as_ref().map(|g| format!("Tải {n} {}%", g.got))).unwrap_or_default();
            let word = if self.copied > t { "Đã sao chép" } else if !self.note.is_empty() { &*self.note.clone() } else { match phase { _ if self.busy && self.art.is_some() => "Đang làm ảnh…", Phase::Working => "Đợi chút…", Phase::Speaking => "Đang trả lời…", _ => &get } };
            let on = phase != Phase::Idle || self.ear.is_some();
            let old = rc(ix, iy, 32.0, 32.0);
            let on2 = self.hist;
            if self.zone(old, Act::Chats) || on2 { self.g().fill(old, 16.0, BOX) }
            self.g().icon("history", 18.0, old, if on2 { INK } else { DIM });
            orb::wave(self.g(), ix + 42.0, iy + 7.0, 18.0, t, on, &look);
            self.g().line(word, text(13), rc(ix + 42.0 + orb::WAVE + 8.0, iy, IN - 76.0 - 50.0 - orb::WAVE, 32.0), DIM);
            let gear = rc(ix + IN - 72.0, iy, 32.0, 32.0);
            let on = self.settings;
            if self.zone(gear, Act::Gear) || on { self.g().fill(gear, 16.0, BOX) }
            self.g().icon("gear", 18.0, gear, if on { INK } else { DIM });
            let small = rc(ix + IN - 32.0, iy, 32.0, 32.0);
            self.zone(small, Act::Close);
            orb::orb(self.g(), (small.x + 16.0, small.y + 16.0), 32.0, t, phase, &look, s, true);
            let top = iy + 42.0;
            self.chat_ui(ix, top, y + sh.h);
            if self.side.w() > 0.0 {
                let c = rc(x + self.side.x, y + self.side.y, self.side.w(), self.side.h());
                self.zones.push((c, Act::Grip));
                self.g().fill(c, 26.0, PANEL);
                self.g().frame(c, 26.0, LINE);
                let (sx, sy) = (c.x + PAD, c.y + PAD);
                if self.settings {
                    self.g().line("Cài đặt", med(16), rc(sx + 6.0, sy, 150.0, 32.0), INK);
                    let r = rc(sx + IN - 32.0, sy, 32.0, 32.0);
                    if self.zone(r, Act::Gear) { self.g().fill(r, 16.0, BOX) }
                    self.g().icon("x", 17.0, r, INK);
                    self.settings_ui(sx, sy + 42.0, dt, t)
                } else { let room = self.room; self.board_ui(sx, sy, room) }
            }
            self.copy_ui(card);
            if self.hist { self.chats_ui(ix, iy + 38.0, y + sh.h - PAD) }
        } else {
            let c = (x + ORB / 2.0, y + ORB / 2.0);
            let r = rc(x, y, ORB, ORB);
            let hot = self.zone(r, Act::Open) || rc(x - 6.0, y - 8.0, ORB + 14.0, ORB + 14.0).has(self.mouse);
            if phase != Phase::Idle { orb::wave(self.g(), x - 12.0 - orb::WAVE, c.1 - 13.0, 26.0, t, true, &look) }
            orb::orb(self.g(), c, ORB, t, phase, &look, s, true);
            // Rê chuột tới là khởi động Claude trước, bấm vào thì đã sẵn sàng.
            if hot { if self.worker.is_none() { let _ = self.warm(); } self.used = t; let q = rc(x + ORB - 11.0, y - 5.0, 16.0, 16.0); self.zone(q.pad(-2.0), Act::Quit); self.g().fill(q, 8.0, 0xdfe3ff); self.g().icon("x", 10.0, q, 0x2b2540) }
        }
        if !self.g().end() { self.g = None }
        self.rest();
        if self.moving { 15 } else if self.chat || phase != Phase::Idle { 33 } else { 50 }
    }
    /// Danh sách lịch sử: chat mới ở trên, rồi các cuộc đã có.
    fn chats_ui(&mut self, x: f32, y: f32, bottom: f32) {
        const ROW: f32 = 34.0;
        let can = (((bottom - y - 13.0) / ROW) as usize).saturating_sub(1).max(1);
        self.skip = self.skip.min(self.old.len().saturating_sub(can));
        let n = self.old.len().min(can);
        let r = rc(x, y, 260.0, (n + 1) as f32 * ROW + 13.0);
        (self.menu, self.hole) = (Some(r), Some(r));
        self.zones.push((r, Act::Nothing));
        self.g().fill(r, 14.0, 0x1f1f1f);
        self.g().frame(r, 14.0, 0x454545);
        let q = rc(r.x + 6.0, r.y + 6.0, r.w() - 12.0, ROW);
        if q.has(self.mouse) { self.g().fill(q, 9.0, HOVER) }
        self.g().icon("plus", 16.0, rc(q.x + 8.0, q.y, 18.0, ROW), INK);
        self.g().line("Chat mới", med(13), rc(q.x + 34.0, q.y, q.w() - 44.0, ROW), INK);
        self.zones.push((q, Act::New));
        if n > 0 { self.g().fill(rc(q.x + 8.0, q.b, q.w() - 16.0, 1.0), 0.0, LINE) }
        for (i, (id, first)) in self.old.iter().skip(self.skip).take(n).cloned().enumerate().collect::<Vec<_>>() {
            let q = rc(q.x, q.b + 1.0 + i as f32 * ROW, q.w(), ROW);
            if q.has(self.mouse) { self.g().fill(q, 9.0, HOVER) } else if id == self.id { self.g().fill(q, 9.0, BOX) }
            self.g().line(&chats::name(id), med(13), rc(q.x + 10.0, q.y, 74.0, ROW), INK);
            self.g().line(&first, text(12), rc(q.x + 86.0, q.y, q.w() - 98.0, ROW), DIM);
            self.zones.push((q, Act::Old(id)));
        }
        // Còn cuộc khuất thì hiện thanh cuộn.
        if self.old.len() > n { let (all, h, at) = (self.old.len() as f32, n as f32 * ROW, self.skip as f32); self.g().fill(rc(r.r - 5.0, q.b + 1.0 + h * at / all, 3.0, h * n as f32 / all), 1.5, 0x6a6a6a) }
    }
    fn chat_ui(&mut self, x: f32, top: f32, bottom: f32) {
        let v = rc(x, top, IN, self.view.h());
        if self.msgs.is_empty() && self.error.is_empty() { self.g().mid("Bạn muốn hỏi gì?", text(15), v, 0x7a7a7a) }
        if !self.msgs.is_empty() {
            let (mut y, max) = (top - self.max_scroll + self.scroll, self.max_scroll);
            self.g().clip(v);
            let msgs = std::mem::take(&mut self.msgs);
            self.spots.clear();
            for (i, m) in msgs.iter().enumerate() {
                // Như nhắn tin: mình bên phải, bot bên trái.
                let l = m.lay.as_ref().unwrap();
                let (fh, bh) = m.tall();
                if fh > 0.0 && y < v.b && y + fh > v.y {
                    let at = flow(&m.files, IN).0;
                    for (f, r) in m.files.iter().zip(&at) {
                        // Hàng tệp dồn sang phải như tin của mình.
                        let end = at.iter().filter(|o| o.y == r.y).fold(0.0f32, |e, o| e.max(o.r));
                        let r = rc(x + IN - end + r.x, y + r.y, r.w(), r.h());
                        if r.b <= v.y || r.y >= v.b { continue }
                        let hot = self.zone(rc(r.x, r.y.max(v.y), r.w(), r.b.min(v.b) - r.y.max(v.y)), Act::See(f.clone()));
                        self.tile(f, r, if hot { HOVER } else { 0x1f1f1f });
                    }
                }
                y += fh;
                if bh == 0.0 { y += 10.0; continue }
                let pad = if m.art.is_some() { 24.0 } else { 0.0 };
                let (w, h) = ((l.w + 24.0 + pad).min(IN), l.h + 14.0);
                if y < v.b && y + h > v.y {
                    let r = rc(if m.me { x + IN - w } else { x }, y, w, h);
                    let hot = m.art.as_ref().is_some_and(|f| self.zone(rc(x, y.max(v.y), w, (y + h).min(v.b) - y.max(v.y)), Act::Photo(f.clone())));
                    self.g().fill(r, 15.0, if m.me { 0x3d3d3d } else if hot { HOVER } else { 0x1f1f1f });
                    if pad > 0.0 { self.g().icon("image", 16.0, rc(r.x + 11.0, y, 18.0, h), DIM) }
                    let (tx, ty) = (r.x + 12.0 + pad, y + 7.0);
                    if m.art.is_none() {
                        self.zone(rc(r.x, y.max(v.y), w, (y + h).min(v.b) - y.max(v.y)), Act::Word(i));
                        self.spots.push((i, tx, ty));
                        if let Some((_, a, b)) = self.pick.filter(|p| p.0 == i && p.1 != p.2) { for c in l.cover(a.min(b), a.max(b), tx, ty) { self.g().dye(c, 2.0, 0x3a66b5) } }
                    }
                    self.g().draw(l, tx, ty, INK);
                }
                y += h + 10.0;
            }
            self.msgs = msgs;
            // Mờ dần ở mép còn chữ khuất.
            for i in 0..12 {
                let a = 0xff - i * 21;
                if max - self.scroll > 1.0 { self.g().fill(rc(x, v.y + i as f32 * 2.0, IN, 2.0), 0.0, a << 24 | PANEL) }
                if self.scroll > 1.0 { self.g().fill(rc(x, v.b - (i + 1) as f32 * 2.0, IN, 2.0), 0.0, a << 24 | PANEL) }
            }
            self.g().unclip();
        }
        let h = self.composer_h();
        let b = rc(x, bottom - PAD - h, IN, h);
        if !self.error.is_empty() { let e = self.error.clone(); let l = self.g().lay(&e, text(13), IN - 8.0); let mut y = b.y - self.files_h() - 10.0;
            if let Some(t) = self.fix() {
                y -= 38.0;
                let w = self.g().lay(t, med(13), 4000.0).w + 28.0;
                let r = rc(x + 4.0, y + 8.0, w, 30.0);
                let hot = self.zone(r, Act::Fix);
                self.g().fill(r, 15.0, if hot { 0xe1e1e1 } else { INK });
                self.g().mid(t, med(13), r, DARK);
            }
            self.g().draw(&l, x + 4.0, y - l.h, BAD)
        }
        self.g().fill(b, 18.0, BOX);
        let eh = self.edits[0].height(2, 6) / self.s;
        let files = self.files.clone();
        for (i, (f, r)) in files.iter().zip(flow(&files, IN).0).enumerate() {
            let r = rc(b.x + r.x, b.y - self.files_h() + r.y, r.w(), r.h());
            self.tile(f, r, BOX);
            let q = rc(r.r - 12.0, r.y - 2.0, 14.0, 14.0);
            let hot = self.zone(q.pad(-3.0), Act::Unfile(i));
            self.g().fill(q, 7.0, if hot { INK } else { DARK });
            self.g().icon("x", 9.0, q, if hot { DARK } else { INK });
        }
        let top = b.y + 10.0;
        self.places.push((0, rc(b.x + 14.0, top, IN - 30.0, eh)));
        // Dài quá 6 dòng thì hiện thanh cuộn ở mép phải.
        if let Some((at, part)) = self.edits[0].seen_part(eh * self.s) {
            let h = (eh * part).max(18.0);
            let r = rc(b.r - 9.0, top + (eh - h) * at, 4.0, h);
            let hot = self.zone(rc(b.r - 13.0, top, 12.0, eh), Act::Bar);
            self.g().fill(r, 2.0, if hot { 0xa6a6a6 } else { 0x6a6a6a });
        }
        let y = b.b - 42.0;
        let plus = rc(b.x + 6.0, y + 2.0, 32.0, 32.0);
        if self.zone(plus, Act::File) { self.g().fill(plus, 16.0, HOVER) }
        self.g().icon("plus", 20.0, plus, INK);
        let round = rc(b.r - 42.0, y, 36.0, 36.0);
        let empty = self.blank();
        let hot = self.zone(round, Act::Send);
        let busy = self.busy;
        let loud = self.ear.as_ref().map(|e| e.level());
        // Đang live: ô vuông dừng, vòng ngoài to theo tiếng nói, bấm lại là tắt.
        let live = self.live.is_some();
        let talk = self.cfg.live;
        let dim = empty && !talk;
        if live { let p = loud.unwrap_or(0.0) * 6.0; self.g().fill(round.pad(-p), 18.0 + p, 0x50 << 24 | INK) }
        self.g().fill(round, 18.0, if live { INK } else if busy || dim { 0x8a8a8a } else if hot { 0xe1e1e1 } else { INK });
        if live { self.g().fill(round.pad(11.5), 3.0, DARK) } else { self.g().icon(if empty && talk { "audio" } else { "up" }, 20.0, round, DARK) }
        let mic = rc(round.x - 38.0, y + 2.0, 32.0, 32.0);
        let hot = self.zone(mic, Act::Mic);
        // Đang nghe: nút đỏ, vòng ngoài to theo tiếng nói.
        if let Some(l) = loud.filter(|_| !live) { let p = l * 6.0; self.g().fill(mic.pad(-p), 16.0 + p, 0x50 << 24 | BAD); self.g().fill(mic, 16.0, BAD) } else if hot { self.g().fill(mic, 16.0, HOVER) }
        self.g().icon("mic", 19.0, mic, INK);
        self.model_pill(mic.x - 4.0, y + 4.0);
        if self.picking() { let r = rc(mic.x - 4.0 - 172.0, y - self.menu_h(), 172.0, self.menu_h()); self.menu_ui(r) }
    }
    /// Nút chọn model có mép phải ở `right`; model đang dùng được đánh dấu trong danh sách.
    fn model_pill(&mut self, right: f32, y: f32) {
        let w = self.g().lay("Model", med(13), 4000.0).w + 32.0;
        let r = rc(right - w, y, w, 28.0);
        let on = self.zone(r, Act::Menu) || self.picking();
        self.g().fill(r, 14.0, if on { HOVER } else { BOX });
        self.g().line("Model", med(13), rc(r.x + 10.0, y, w - 30.0, 28.0), INK);
        self.g().icon("down", 13.0, rc(r.r - 21.0, y, 14.0, 28.0), DIM);
    }
    fn menu_ui(&mut self, r: R) {
        (self.menu, self.hole) = (Some(r), Some(r));
        self.zones.push((r, Act::Grip));
        self.g().fill(r, 14.0, 0x1f1f1f);
        self.g().frame(r, 14.0, 0x454545);
        for (i, m) in self.models.clone().into_iter().enumerate() {
            let q = rc(r.x + 6.0, r.y + 6.0 + i as f32 * 30.0, r.w() - 12.0, 30.0);
            if q.has(self.mouse) { self.g().fill(q, 9.0, HOVER) }
            let on = self.cfg.model == m;
            self.g().line(&title(&m), if on { med(13) } else { text(13) }, rc(q.x + 10.0, q.y, q.w() - 38.0, 30.0), INK);
            if on { self.g().icon("check", 14.0, rc(q.r - 26.0, q.y, 20.0, 30.0), INK) }
            self.zones.push((q, Act::Model(m)));
        }
    }
}
/// Tên hiện ra của model: "opus" thành "Opus".
fn title(m: &str) -> String {
    if m == "haiku" { return "Haiku 5.5".into() }
    if let Some(r) = m.strip_prefix("gpt-") { return format!("GPT-{r}") }
    let mut c = m.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
}
/// Khung chat hiện chữ thường, nên bỏ các dấu Markdown.
fn clean(t: &str) -> String { t.trim().lines().map(|l| { let q = l.trim_start_matches('#'); if q.len() < l.len() { q.trim_start() } else { l }.replace("**", "").replace('`', "") }).collect::<Vec<_>>().join("\n") }

fn main() { if hermes::is_me() { std::process::exit(hermes::main()) } os::run() }

#[cfg(test)]
mod tests { use super::*;
    #[test] fn keeps_heard() {
        let t = "**Chào bạn!** Hôm nay trời đẹp. Bạn muốn đi đâu?";
        assert_eq!(&t[..told(t, "Hôm nay trời đẹp.")], "**Chào bạn!** Hôm nay trời đẹp.");
        assert_eq!((told(t, ""), told(t, "không có")), (0, 0));
    }
    #[test] fn six_files_one_row() {
        let l: Vec<String> = (0..7).map(|i| format!("{i}.pdf")).collect();
        WIDTHS.with(|w| for f in &l { w.borrow_mut().insert(f.clone(), 300.0); });
        let (six, seven) = (flow(&l[..6], IN), flow(&l, IN));
        assert!(six.0.iter().all(|r| r.y == 0.0 && r.r <= IN) && six.1 == SMALL + 6.0 && seven.0[6].y > 0.0 && seven.1 == 2.0 * six.1);
    }
    #[test] fn words() {
        assert_eq!(clean("## Hai\n**a** `b`\n  c\n"), "Hai\na b\n  c");
        assert_eq!((title("opus"), title("gpt-6-sol"), title("haiku")), ("Opus".into(), "GPT-6-sol".into(), "Haiku 5.5".into()));
    }
}
