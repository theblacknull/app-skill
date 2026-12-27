//! Cửa sổ lệnh: ô nhập nhiều dòng, gợi ý lệnh, lịch sử, gõ tiếp khi đang chạy, dừng bằng Esc hoặc Ctrl+C.
use crate::{agent::*, brain::*, cmd::{self, Act}, cron, store::*, util::*};
use crate::os::{cols, key, Con, K};
use std::{collections::VecDeque, io::Write, sync::{atomic::{AtomicBool, Ordering::SeqCst}, Arc, Mutex}, time::Duration};

const DIM: &str = "\x1b[90m";
const GOLD: &str = "\x1b[33m";
const END: &str = "\x1b[0m";
fn out(s: &str) { let mut o = std::io::stdout().lock(); let _ = o.write_all(s.as_bytes()).and_then(|_| o.flush()); }
fn width(c: char) -> usize { match c as u32 { 0x300..=0x36f | 0x200b..=0x200f | 0xfe00..=0xfe0f => 0, 0x1100..=0x115f | 0x2e80..=0xa4cf | 0xac00..=0xd7a3 | 0xf900..=0xfaff | 0xfe30..=0xfe6f | 0xff00..=0xff60 | 0x1f300..=0x1faff | 0x20000..=0x3fffd => 2, _ => 1 } }
#[derive(Default)]
struct Edit { t: Vec<char>, at: usize, row: usize, hist: Vec<String>, hi: usize, keep: String }
impl Edit {
    fn clear(&mut self) { if self.row > 0 { out(&format!("\x1b[{}A", self.row)) } out("\r\x1b[J"); self.row = 0 }
    fn draw(&mut self) {
        self.clear();
        let (w, mut s, mut x, mut y, mut pos) = (cols(), format!("{GOLD}❯{END} "), 2, 0, (0, 2));
        for (i, c) in self.t.iter().enumerate() {
            if i == self.at { pos = (y, x) }
            if *c == '\n' { s += "\r\n  "; y += 1; x = 2; continue }
            if x + width(*c) >= w { s += "\r\n  "; y += 1; x = 2; if i == self.at { pos = (y, x) } }
            s.push(*c);
            x += width(*c);
        }
        if self.at == self.t.len() { pos = (y, x) }
        let text: String = self.t.iter().collect();
        if text.starts_with('/') && !text.contains(char::is_whitespace) {
            for (n, d) in hints(&text).into_iter().take(6) { s += &format!("\r\n{DIM}  {}{END}", clip(&format!("{n:<16}{d}"), w.saturating_sub(5))); y += 1 }
        }
        out(&s);
        if y > pos.0 { out(&format!("\x1b[{}A", y - pos.0)) }
        out(&format!("\r\x1b[{}C", pos.1));
        self.row = pos.0;
    }
    fn put(&mut self, s: &str) { self.t = s.chars().collect(); self.at = self.t.len() }
    /// Trả về dòng đã gõ, hoặc None khi muốn thoát.
    fn press(&mut self, k: K) -> Option<Option<String>> {
        match k {
            K::Char(c) => { self.t.insert(self.at, c); self.at += 1 }
            K::Line => { self.t.insert(self.at, '\n'); self.at += 1 }
            K::Back => if self.at > 0 { self.at -= 1; self.t.remove(self.at); },
            K::Del => if self.at < self.t.len() { self.t.remove(self.at); },
            K::Left => self.at = self.at.saturating_sub(1), K::Right => self.at = (self.at + 1).min(self.t.len()),
            K::Home => while self.at > 0 && self.t[self.at - 1] != '\n' { self.at -= 1 }, K::End => while self.at < self.t.len() && self.t[self.at] != '\n' { self.at += 1 },
            K::KillWord => { while self.at > 0 && self.t[self.at - 1].is_whitespace() { self.at -= 1; self.t.remove(self.at); } while self.at > 0 && !self.t[self.at - 1].is_whitespace() { self.at -= 1; self.t.remove(self.at); } }
            K::KillLine | K::Esc => { self.t.clear(); self.at = 0 }
            K::Up => if self.hi > 0 { if self.hi == self.hist.len() { self.keep = self.t.iter().collect() } self.hi -= 1; let s = self.hist[self.hi].clone(); self.put(&s) },
            K::Down => if self.hi < self.hist.len() { self.hi += 1; let s = self.hist.get(self.hi).cloned().unwrap_or_else(|| self.keep.clone()); self.put(&s) },
            K::Tab => { let s: String = self.t.iter().collect(); if s.starts_with('/') { if let Some(h) = hints(&s).first() { let n = format!("{} ", h.0); self.put(&n) } } }
            K::Int => { if self.t.is_empty() { return Some(None) } self.t.clear(); self.at = 0 }
            K::Eof => if self.t.is_empty() { return Some(None) },
            K::Enter => {
                if self.at > 0 && self.at == self.t.len() && self.t[self.at - 1] == '\\' { self.t.pop(); self.t.push('\n'); return None }
                let s: String = self.t.iter().collect();
                self.t.clear();
                self.at = 0;
                if !s.trim().is_empty() && self.hist.last() != Some(&s) { self.hist.push(s.clone()) }
                self.hi = self.hist.len();
                return Some(Some(s));
            }
        }
        None
    }
}
fn hints(s: &str) -> Vec<(String, String)> {
    let q = &s[1..];
    let mut v: Vec<(String, String)> = cmd::LIST.iter().filter(|c| c.0.starts_with(q)).map(|c| (format!("/{}", c.0), c.3.to_string())).collect();
    v.extend(crate::skills::all().into_iter().filter(|k| k.name.starts_with(q)).map(|k| (format!("/{}", k.name), k.about)));
    v
}
/// Đang chạy: gom phím thành tin xếp hàng, Esc hoặc Ctrl+C là dừng.
struct Busy { on: AtomicBool, stop: Arc<AtomicBool>, queue: Mutex<VecDeque<String>>, session: Mutex<String> }
struct Term { con: Option<Con>, ed: Edit, busy: Arc<Busy>, col: bool, show: String }
impl Term {
    fn read(&mut self, idle: &mut dyn FnMut() -> (Vec<String>, Option<String>)) -> Option<String> {
        if self.con.is_none() { let mut s = String::new(); return match std::io::stdin().read_line(&mut s) { Ok(n) if n > 0 => Some(s.trim_end_matches(['\r', '\n']).into()), _ => None } }
        self.ed.row = 0;
        self.ed.draw();
        let mut t = std::time::Instant::now();
        loop {
            let mut changed = false;
            while let Some(k) = key() {
                changed = true;
                if let Some(r) = self.ed.press(k) { self.ed.clear(); if let Some(s) = &r { out(&format!("{GOLD}❯{END} {}\r\n", s.replace('\n', "\r\n  "))) } return r }
            }
            if changed { self.ed.draw() }
            if t.elapsed().as_millis() > 1000 {
                t = std::time::Instant::now();
                let (l, go) = idle();
                if !l.is_empty() { self.ed.clear(); for x in l { out(&format!("{}\r\n", x.replace('\n', "\r\n"))) } self.ed.draw() }
                if go.is_some() { self.ed.clear(); return go }
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    }
    fn fresh(&mut self) { if self.col { out("\r\n"); self.col = false } }
}
impl Ui for Term {
    fn delta(&mut self, s: &str) { if self.con.is_some() { out(&s.replace('\n', "\r\n")) } else { out(s) } self.col = !s.ends_with('\n') }
    fn tool(&mut self, n: &str, d: &str) { if self.show != "off" { self.fresh(); out(&format!("{DIM}┊ {n} {}{END}\r\n", clip(d, cols().saturating_sub(n.len() + 5)))) } }
    fn done(&mut self, _: &str, ok: bool, o: &str) {
        if self.show == "off" || ok && self.show != "verbose" { return }
        self.fresh();
        for l in o.lines().filter(|l| !l.trim().is_empty()).take(if ok { 12 } else { 3 }) { out(&format!("{}  {}{END}\r\n", if ok { DIM } else { "\x1b[31m" }, clip(l, cols().saturating_sub(4)))) }
    }
    fn notice(&mut self, s: &str) { self.fresh(); out(&format!("{DIM}{}{END}\r\n", s.replace('\n', "\r\n"))) }
    fn ask(&mut self, q: &Q) -> Option<String> {
        self.fresh();
        if q.why.is_empty() { out(&format!("{GOLD}? {}{END}\r\n", q.text.replace('\n', "\r\n"))); for (i, c) in q.choices.iter().enumerate() { out(&format!("  {}. {c}\r\n", i + 1)) } }
        else { out(&format!("{GOLD}⚠ {}{END}\r\n  {}\r\n{DIM}[c]ó · [p]hiên này · [l]uôn · [k]hông · hoặc gõ lời dặn{END}\r\n", q.why, q.text.replace('\n', "\r\n  "))) }
        self.busy.on.store(false, SeqCst);
        let stop = self.busy.stop.clone();
        let r = self.read(&mut || (vec![], None));
        self.busy.on.store(true, SeqCst);
        if r.is_none() && self.con.is_some() { stop.store(true, SeqCst) }
        r.map(|s| if q.why.is_empty() { s } else { match s.trim() { "c" => "có".into(), "p" => "phiên".into(), "l" => "luôn".into(), _ => s } })
    }
}
fn watcher(b: Arc<Busy>) {
    std::thread::spawn(move || { let mut line = Edit::default(); loop {
        std::thread::sleep(Duration::from_millis(30));
        if !b.on.load(SeqCst) { continue }
        while let Some(k) = key() {
            match k {
                K::Int => b.stop.store(true, SeqCst), K::Esc if line.t.is_empty() => b.stop.store(true, SeqCst),
                k => if let Some(Some(s)) = line.press(k) {
                    if let Some(x) = s.strip_prefix("/steer ") { if let Some(s) = Session::load(&b.session.lock().unwrap()) { s.steer(x) } out(&format!("\r\n{DIM}↪ {x}{END}\r\n")) }
                    else if s.trim() == "/stop" { b.stop.store(true, SeqCst) }
                    else if !s.trim().is_empty() { out(&format!("\r\n{DIM}⏳ {}{END}\r\n", clip(&s, 100))); b.queue.lock().unwrap().push_back(s) }
                }
            }
            if !b.on.load(SeqCst) { break }
        }
    } });
}
pub fn chat(s: Option<Session>, first: Option<String>) -> i32 {
    let back = s.is_some();
    let mut a = Agent::new(s.unwrap_or_else(|| Session::new("cli")), "cli");
    let con = Con::new();
    let real = con.is_some();
    let busy = Arc::new(Busy { on: AtomicBool::new(false), stop: a.stop.clone(), queue: Mutex::default(), session: Mutex::default() });
    let hf = home().join("history.txt");
    let hist: Vec<String> = read(hf.clone()).lines().map(|l| l.replace("\\n", "\n")).collect();
    let mut t = Term { con, ed: Edit { hi: hist.len(), hist, ..Default::default() }, busy: busy.clone(), col: false, show: config().s("tool_progress").into() };
    if real {
        watcher(busy.clone());
        out(&format!("{GOLD}☤ Hermes{END} {DIM}{} · {} · {} kỹ năng · {}{END}\r\n{DIM}/help xem lệnh · Esc dừng · Alt+Enter xuống dòng{END}\r\n\r\n", a.w.provider, if a.w.model.is_empty() { "model mặc định" } else { &a.w.model }, crate::skills::all().len(), a.w.cwd.display()));
        if back { out(&format!("{DIM}{}{END}\r\n\r\n", a.s.transcript(1500, false).replace('\n', "\r\n"))) }
        let _ = a.warm();
    }
    cmd::sweep();
    let mut first = first;
    loop {
        let q = first.take().or_else(|| busy.queue.lock().unwrap().pop_front());
        let line = match q { Some(l) => { if real { out(&format!("{GOLD}❯{END} {}\r\n", l.replace('\n', "\r\n  "))) } l } None => {
            let every = &mut a.every;
            match t.read(&mut || {
                cron::tick();
                crate::kanban::tick();
                let l = cron::inbox_take().iter().map(|m| format!("{GOLD}● {}{END} {}", m.s("name"), m.s("text"))).collect();
                (l, every.as_mut().and_then(|(ms, at, p)| (now() >= *at).then(|| { *at = now() + *ms; p.clone() })))
            }) { Some(l) => l, None => break }
        } };
        if line.trim().is_empty() { continue }
        if let Some(c) = &t.con { if line.trim() == "/prompt" { c.loose() } }
        let ask = match cmd::run(&mut a, &line, &mut t) {
            Act::Quit => break,
            Act::Say(s) => { if line.trim() == "/clear" && real { out("\x1b[2J\x1b[H") } if let Some(c) = &t.con { c.tight() } t.show = config().s("tool_progress").into(); out(&format!("{}\r\n\r\n", s.replace('\n', "\r\n"))); continue }
            Act::Ask(p) => p, Act::Not => line,
        };
        if let Some(c) = &t.con { c.tight() }
        let mut next = Some(ask);
        while let Some(p) = next.take() {
            *busy.session.lock().unwrap() = a.s.id.clone();
            busy.on.store(real, SeqCst);
            let r = a.turn(&p, &mut t);
            t.fresh();
            match r { Ok(r) if r.stopped => out(&format!("{DIM}Đã dừng.{END}\r\n")), Err(e) => out(&format!("\x1b[31m{e}{END}\r\n")), Ok(_) => if busy.queue.lock().unwrap().is_empty() { next = a.chase(&mut t) } }
            busy.on.store(false, SeqCst);
            out("\r\n");
        }
    }
    let l = &t.ed.hist;
    let _ = put(hf, &l[l.len().saturating_sub(500)..].iter().map(|s| s.replace('\n', "\\n") + "\n").collect::<String>());
    if real && !a.s.log().is_empty() { out(&format!("{DIM}Mở lại: hermes --resume {}{END}\r\n", a.s.id)) }
    0
}
#[cfg(test)]
mod tests { use super::*;
    #[test] fn editing() {
        let mut e = Edit::default();
        for c in "xin chao".chars() { e.press(K::Char(c)); }
        e.press(K::KillWord); e.press(K::Char('đ')); e.press(K::Left); e.press(K::Char('ạ')); e.press(K::End); e.press(K::Line); e.press(K::Char('2'));
        assert_eq!(e.press(K::Enter).unwrap().unwrap(), "xin ạđ\n2");
        e.press(K::Char('n')); e.press(K::Up); assert_eq!(e.t.iter().collect::<String>(), "xin ạđ\n2"); e.press(K::Down); assert_eq!(e.t, ['n']);
        e.press(K::Int); assert!(e.press(K::Int).unwrap().is_none());
        e.put("/mod"); e.press(K::Tab); assert_eq!(e.t.iter().collect::<String>(), "/model ");
    }
}
