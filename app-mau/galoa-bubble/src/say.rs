//! Đọc thành tiếng cho live chat: tải mô hình, cắt câu trả lời thành câu, đổi ra tiếng (`phone.rs`, `tts.rs`) rồi phát ra loa.
//! Mô hình VieNeu-TTS v3 Turbo (188 MB) tải một lần; chạy ngay trên máy, tắt live là trả lại bộ nhớ.
use crate::{config::dir, ear::{download, gunzip, sha256}, phone::{finish, longest, Phones}, tts::{fade, tokenizer, Pick, Tts, RATE}, win::*};
use std::{fs, path::PathBuf, ptr::null_mut, sync::{atomic::{AtomicBool, AtomicU32, Ordering::SeqCst}, mpsc::{channel, Receiver, Sender}, Arc, Mutex, OnceLock}, thread::sleep, time::Duration};

/// Bản mô hình cố định: cỡ và SHA-256.
/// Kho plugin giữ mô hình thành hai phần vì GitHub giới hạn 100 MB mỗi tệp.
const FROM: &str = "https://raw.githubusercontent.com/theblacknull/poster/953d19687f05320d5fc038786e998c22265814b5/tts/vieneu-v3-turbo-q8_0.gguf.";
const HALF: u64 = 94000000;
const BYTES: u64 = 187917664;
const HASH: &str = "a60569e5d7dd6f24cbb7bb2e7c472bb988ad19563a4e78f0cc67cc53fd189bb4";
pub fn home() -> PathBuf { dir().join("tts") }
fn model() -> PathBuf { home().join("vieneu-v3-turbo-q8_0.gguf") }

/// Giọng mẫu đi kèm: tên, nam hay nữ và vùng miền, 192 số tả chất giọng, mã của một câu mẫu.
pub struct Who { pub name: String, pub kind: String, pub who: Vec<f32>, pub codes: Vec<u16> }
pub fn voices() -> Vec<Who> {
    let b = gunzip(include_bytes!("../assets/giong.gz")).unwrap_or_default();
    let (mut o, mut p) = (vec![], 0);
    while p + 3 <= b.len() {
        let (l, n) = (b[p] as usize, u16::from_le_bytes([b[p + 1], b[p + 2]]) as usize * 32);
        let s = String::from_utf8_lossy(&b[p + 3..p + 3 + l]).into_owned();
        p += 3 + l;
        let (name, kind) = s.split_once('\t').unwrap_or((&s, ""));
        o.push(Who { name: name.into(), kind: kind.into(), who: b[p..p + 768].chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect(), codes: b[p + 768..p + 768 + n].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect() });
        p += 768 + n;
    }
    o
}
/// Tên và loại của các giọng: "Giọng nữ, Nam".
pub fn names() -> &'static [(String, String)] {
    static N: OnceLock<Vec<(String, String)>> = OnceLock::new();
    N.get_or_init(|| voices().into_iter().map(|v| { let (s, r) = v.kind.split_once(' ').unwrap_or((&v.kind, "")); (v.name, format!("Giọng {}, {r}", s.to_lowercase())) }).collect())
}
/// Số thứ tự của giọng; tên lạ hoặc rỗng thì lấy giọng mặc định của bản gốc.
pub fn index(name: &str) -> usize { names().iter().position(|n| n.0 == name).unwrap_or(4) }

// ---- Cắt câu ----
/// Một câu để đọc và khoảng nghỉ (giây) trước nó.
pub type Line = (String, f32);
/// Nhận câu trả lời tới dần, trả ra từng câu trọn vẹn.
#[derive(Default)] pub struct Cutter { line: String, code: bool, gap: f32, begun: bool }
impl Cutter {
    pub fn feed(&mut self, d: &str) -> Vec<Line> {
        self.line += d;
        let mut o = vec![];
        loop {
            let nl = self.line.find('\n');
            let l = &self.line[..nl.unwrap_or(self.line.len())];
            let mark = l.trim_start().starts_with("```");
            if self.code || mark {
                let Some(n) = nl else { return o };
                self.code ^= mark;
                self.line.drain(..=n);
                continue;
            }
            let (end, next) = match (cut(l, !self.begun), nl) { (Some(c), _) => c, (None, Some(_)) => (l.len(), 0.7), _ => return o };
            let s = l[..end].trim().replace('|', ", ");
            // Hết đoạn thì bỏ luôn dấu xuống dòng.
            self.line.drain(..end + (nl == Some(end)) as usize);
            let next = if self.line.is_empty() && nl.is_some() { 0.7 } else { next };
            if s.chars().any(char::is_alphanumeric) { o.push((s, self.gap)); (self.gap, self.begun) = (next, true) } else if !o.is_empty() || self.gap > 0.0 { self.gap = self.gap.max(next) }
        }
    }
}
/// Chỗ cắt đầu tiên trong dòng (byte) và khoảng nghỉ sau nó: hết câu từ 20 chữ trở lên, hoặc câu quá dài thì cắt ở dấu phẩy.
/// Câu mở đầu thì cắt sớm hơn, để có tiếng ngay.
fn cut(l: &str, first: bool) -> Option<(usize, f32)> {
    let c: Vec<(usize, char)> = l.char_indices().collect();
    for i in 0..c.len().min(256) {
        if first && i >= 30 && c[i].1 == ',' && c.get(i + 1).is_some_and(|x| x.1.is_whitespace()) { return Some((c[i + 1].0, 0.25)) }
        if !matches!(c[i].1, '.' | '!' | '?' | '…') || i < if first { 5 } else { 19 } || !c.get(i + 1).is_some_and(|x| x.1.is_whitespace()) { continue }
        // "TP. Hồ Chí Minh" chưa hết câu; "3. " là số thứ tự.
        let w: String = l[..c[i].0].chars().rev().take_while(|x| !x.is_whitespace()).collect();
        if c[i].1 == '.' && w.chars().count() <= 2 && w.chars().all(|x| x.is_uppercase() || x.is_ascii_digit()) { continue }
        return Some((c[i + 1].0, 0.5));
    }
    if c.len() <= 256 { return None }
    let at = |f: &dyn Fn(usize) -> bool| (60..256).rev().find(|i| f(*i)).map(|i| c[i + 1].0);
    Some((at(&|i| matches!(c[i].1, ',' | ';' | ':') && c[i + 1].1.is_whitespace()).or_else(|| at(&|i| c[i].1.is_whitespace())).unwrap_or(c[256].0), 0.3))
}

// ---- Loa ----
const SIZE: u32 = std::mem::size_of::<WAVEHDR>() as u32;
/// Loa mặc định, 48 kHz một kênh; các đoạn phát nối nhau.
/// `lines` là các câu đã đưa ra loa và chỗ bắt đầu; `done`, `total` là số mẫu đã phát và đã đưa.
struct Speaker { h: H, on: std::collections::VecDeque<(Box<WAVEHDR>, Vec<i16>)>, lines: Vec<(usize, String)>, done: usize, total: usize }
unsafe impl Send for Speaker {}
impl Speaker {
    fn open() -> Option<Speaker> {
        let (f, mut h) = (WAVEFORMAT { tag: 1, ch: 1, rate: RATE as u32, bytes: RATE as u32 * 2, align: 2, bits: 16, more: 0 }, null_mut());
        (unsafe { waveOutOpen(&mut h, u32::MAX, &f, 0, 0, 0) } == 0).then_some(Speaker { h, on: Default::default(), lines: vec![], done: 0, total: 0 })
    }
    fn play(&mut self, x: &[f32]) {
        self.sweep();
        if x.is_empty() { return }
        let mut d: Vec<i16> = x.iter().map(|v| (v.clamp(-1.0, 1.0) * 32767.0) as i16).collect();
        let mut w = Box::new(WAVEHDR { data: d.as_mut_ptr(), len: d.len() as u32 * 2, got: 0, user: 0, flags: 0, loops: 0, next: null_mut(), res: 0 });
        unsafe { waveOutPrepareHeader(self.h, &mut *w, SIZE); if waveOutWrite(self.h, &mut *w, SIZE) != 0 { waveOutUnprepareHeader(self.h, &mut *w, SIZE); return } }
        self.total += d.len();
        self.on.push_back((w, d));
    }
    /// Bỏ các đoạn đã phát; trả về còn đoạn nào không.
    fn sweep(&mut self) -> bool {
        while let Some((w, _)) = self.on.front_mut() {
            unsafe { if std::ptr::read_volatile(&w.flags) & 1 == 0 { return true } waveOutUnprepareHeader(self.h, &mut **w, SIZE); }
            if let Some((_, d)) = self.on.pop_front() { self.done += d.len() }
        }
        false
    }
    /// Im ngay; trả về các câu người nghe đã kịp nghe. Mới phát chưa tới một giây thì coi như chưa nghe.
    fn hush(&mut self) -> String {
        self.sweep();
        let heard = if self.done < RATE { String::new() } else { self.lines.iter().take_while(|l| l.0 < self.done).map(|l| &*l.1).collect::<Vec<_>>().join("\n") };
        unsafe { waveOutReset(self.h); waveOutRestart(self.h); }
        self.sweep();
        self.fresh();
        heard
    }
    fn fresh(&mut self) { self.lines.clear(); (self.done, self.total) = (0, 0) }
}
impl Drop for Speaker { fn drop(&mut self) { self.hush(); unsafe { waveOutClose(self.h); } } }
/// Số mẫu lặng ở đầu (đếm theo từng 10 mili giây, dưới -45 dB).
fn still<'a>(x: impl Iterator<Item = &'a [f32]>) -> usize { x.take_while(|c| c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32 <= 3.2e-5).map(<[f32]>::len).sum() }

// ---- Đọc ----
pub enum Said { Loading(u32), Ready, Quiet, Failed(String) }
type Out = Arc<Mutex<Option<Speaker>>>;
enum Order { Say(u32, Line), End(u32) }
/// Giọng đọc đang mở; bỏ đi thì im ngay và trả lại bộ nhớ.
pub struct Mouth { tx: Sender<Order>, turn: Arc<AtomicU32>, gone: Arc<AtomicBool>, busy: Arc<AtomicBool>, out: Out, pub rx: Receiver<Said> }
impl Drop for Mouth { fn drop(&mut self) { self.gone.store(true, SeqCst); self.hush(); } }
impl Mouth {
    pub fn start(voice: &str, wake: impl Fn() + Send + 'static) -> Mouth {
        let ((tx, orders), (back, rx)) = (channel(), channel());
        let (turn, gone, busy) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let out = Out::default();
        let (t, g, b, o, v) = (turn.clone(), gone.clone(), busy.clone(), out.clone(), index(voice));
        std::thread::spawn(move || {
            let say = |s| { let _ = back.send(s); wake() };
            if let Err(e) = fetch(&g, &say).and_then(|_| if g.load(SeqCst) { Ok(()) } else { work(v, &orders, &t, &b, &o, &say) }) { say(Said::Failed(e)) }
        });
        Mouth { tx, turn, gone, busy, out, rx }
    }
    pub fn say(&self, l: Line) { self.busy.store(true, SeqCst); let _ = self.tx.send(Order::Say(self.turn.load(SeqCst), l)); }
    /// Hết câu trả lời: đọc xong mọi câu thì báo `Quiet`.
    pub fn end(&self) { let _ = self.tx.send(Order::End(self.turn.load(SeqCst))); }
    /// Im ngay, bỏ các câu đang đợi; trả về các câu đã nghe được, mỗi câu một dòng.
    pub fn hush(&self) -> String {
        let mut o = self.out.lock().unwrap();
        self.turn.fetch_add(1, SeqCst);
        self.busy.store(false, SeqCst);
        o.as_mut().map(Speaker::hush).unwrap_or_default()
    }
    /// Dừng giữa chừng, hoặc nói tiếp từ đúng chỗ đó.
    pub fn pause(&self, on: bool) { if let Some(o) = &*self.out.lock().unwrap() { unsafe { if on { waveOutPause(o.h) } else { waveOutRestart(o.h) }; } } }
    pub fn talking(&self) -> bool { self.busy.load(SeqCst) }
}
fn fetch(stop: &AtomicBool, say: &dyn Fn(Said)) -> Result<(), String> {
    if model().is_file() { return Ok(()) }
    let part = home().join("vieneu.part");
    fs::create_dir_all(home()).map_err(|e| e.to_string())?;
    let last = std::cell::Cell::new(u32::MAX);
    let bits = [home().join("1.part"), home().join("2.part")];
    for (i, (b, size)) in bits.iter().zip([HALF, BYTES - HALF]).enumerate() {
        download(&format!("{FROM}{}", i + 1), b, size, stop, &|n| { let p = ((n + i as u64 * HALF) * 100 / BYTES) as u32; if last.replace(p) != p { say(Said::Loading(p)) } })?;
        if stop.load(SeqCst) { return Ok(()) }
    }
    let mut all = fs::File::create(&part).map_err(|e| e.to_string())?;
    for b in &bits { std::io::copy(&mut fs::File::open(b).map_err(|e| e.to_string())?, &mut all).map_err(|e| e.to_string())?; }
    drop(all);
    for b in &bits { let _ = fs::remove_file(b); }
    if sha256(&fs::read(&part).map_err(|e| e.to_string())?) != HASH { let _ = fs::remove_file(&part); return Err("Tệp giọng đọc tải về bị hỏng. Bấm nút live để tải lại.".into()) }
    fs::rename(&part, model()).map_err(|e| e.to_string())
}
/// Tải sẵn phần nghe và phần đọc khi bật live chat.
pub fn prepare(stop: &AtomicBool, say: &dyn Fn(u32)) -> Result<(), String> {
    crate::ear::fetch(stop, &|h| if let crate::ear::Heard::Loading(p) = h { say(p / 5) })?;
    if stop.load(SeqCst) { return Ok(()) }
    fetch(stop, &|s| if let Said::Loading(p) = s { say(20 + p * 4 / 5) })
}
pub fn ready() -> bool { model().is_file() && crate::ear::ready() }
fn work(voice: usize, orders: &Receiver<Order>, turn: &AtomicU32, busy: &AtomicBool, out: &Out, say: &dyn Fn(Said)) -> Result<(), String> {
    let bad = |_| { let _ = fs::remove_file(model()); "Tệp giọng đọc bị hỏng. Bấm nút live để tải lại.".to_string() };
    let phones = Phones::load(&tokenizer(&model()).map_err(bad)?)?;
    let tts = Tts::load(&model()).map_err(bad)?;
    let v = &voices()[voice];
    let v = tts.voice(&v.who, &v.codes);
    *out.lock().unwrap() = Some(Speaker::open().ok_or("Không mở được loa. Xem lại loa trong Settings của Windows.")?);
    // Giữ khoá khi phát, để câu đã bị ngắt không lọt ra loa.
    let with = |at: u32, f: &mut dyn FnMut(&mut Speaker) -> bool| { let mut o = out.lock().unwrap(); turn.load(SeqCst) == at && o.as_mut().is_some_and(f) };
    say(Said::Ready);
    // Số mẫu lặng ở cuối câu vừa đọc.
    let mut tail = 0;
    // Đọc nháp một tiếng cho nóng máy, câu đầu ra nhanh hơn.
    read(&phones, &tts, &v, "chào", 0.0, &mut 0, |_| false);
    while let Ok(o) = orders.recv() {
        let (Order::Say(at, _) | Order::End(at)) = &o;
        if turn.load(SeqCst) != *at { continue }
        match &o {
            Order::Say(_, (text, gap)) => { with(*at, &mut |o| { let n = o.total; o.lines.push((n, text.clone())); true }); read(&phones, &tts, &v, text, *gap, &mut tail, |x| with(*at, &mut |o| { o.play(x); true })) }
            Order::End(_) => { while with(*at, &mut |o| o.sweep()) { sleep(Duration::from_millis(20)) } if with(*at, &mut |o| { o.fresh(); busy.store(false, SeqCst); true }) { say(Said::Quiet) } }
        }
    }
    Ok(())
}
/// Đọc một câu, thêm khoảng nghỉ cho đủ `gap` giây kể cả phần lặng sẵn có ở hai đầu.
fn read(phones: &Phones, tts: &Tts, v: &crate::tts::Voice, text: &str, gap: f32, tail: &mut usize, mut play: impl FnMut(&[f32]) -> bool) {
    let mut w = phones.words(text);
    if w.is_empty() { return }
    finish(&mut w);
    let p = phones.phones(&w);
    let win = RATE / 100;
    // Giữ lại 10 mili giây cuối để làm êm khi hết câu.
    let (mut first, mut hold): (_, Vec<f32>) = (true, vec![]);
    let mut quiet = 0;
    let mut go = true;
    tts.speak(&phones.encode(&p), v, longest(&p), Pick::default(), |x| {
        if std::mem::take(&mut first) { let need = (gap * RATE as f32) as usize; hold = vec![0.0; need.saturating_sub(*tail + still(x.chunks_exact(win)))] }
        let s = still(x.rchunks_exact(win));
        quiet = if s == x.len() { quiet + s } else { s };
        hold.extend_from_slice(x);
        let n = hold.len() - win.min(hold.len());
        go = play(&hold[..n]);
        hold.drain(..n);
        go
    });
    *tail = quiet;
    if go { fade(&mut hold); play(&hold); }
}

#[cfg(test)]
mod tests { use super::*;
    #[test] fn cuts() {
        let mut c = Cutter::default();
        let mut o = vec![];
        for d in ["Chào bạn! Hôm nay trời", " đẹp quá. Nhà ở TP. Hồ Chí", " Minh.\n\n```rust\nlet a = 1. ;\n", "```\n1. Một\n"] { o.extend(c.feed(d)) }
        let s: Vec<_> = o.iter().map(|x| (&*x.0, x.1)).collect();
        assert_eq!(s, [("Chào bạn!", 0.0), ("Hôm nay trời đẹp quá.", 0.5), ("Nhà ở TP. Hồ Chí Minh.", 0.5), ("1. Một", 0.7)]);
        let long = "một hai ba bốn, ".repeat(40);
        assert!(Cutter::default().feed(&(long + "\n")).iter().all(|l| l.0.chars().count() <= 256));
        assert_eq!((names().len(), index(""), index("Ngọc Linh")), (25, 4, 15));
    }
    /// Đọc các câu trong `SAY_IN` ra WAV 48 kHz trong thư mục `SAY_OUT`.
    #[test] #[ignore] fn reads() {
        let m = PathBuf::from(std::env::var("TTS_GGUF").unwrap());
        let (p, t) = (Phones::load(&tokenizer(&m).unwrap()).unwrap(), Tts::load(&m).unwrap());
        let (vs, out) = (voices(), std::env::var("SAY_OUT").unwrap());
        for (i, l) in fs::read_to_string(std::env::var("SAY_IN").unwrap()).unwrap().lines().enumerate() {
            let w = &vs[i % vs.len()];
            let (mut x, mut tail, t0, mut first) = (vec![], 0, std::time::Instant::now(), None);
            for (s, gap) in Cutter::default().feed(&format!("{l}\n")) { read(&p, &t, &t.voice(&w.who, &w.codes), &s, gap, &mut tail, |a| { first.get_or_insert(t0.elapsed()); x.extend_from_slice(a); true }) }
            println!("{i} {} | tiếng đầu {:?}, {:?} cho {:.2}s", w.name, first.unwrap(), t0.elapsed(), x.len() as f32 / RATE as f32);
            let n = x.len() as u32 * 2;
            let mut b = [&b"RIFF"[..], &(n + 36).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes(), &[1, 0, 1, 0], &(RATE as u32).to_le_bytes(), &(RATE as u32 * 2).to_le_bytes(), &[2, 0, 16, 0], b"data", &n.to_le_bytes()].concat();
            b.extend(x.iter().flat_map(|v| ((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()));
            fs::write(format!("{out}/{i:02}.wav"), b).unwrap();
        }
    }
}
