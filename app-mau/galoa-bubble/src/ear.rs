//! Nút micro: nghe rồi ghi thành chữ ngay trên máy (xem `voice.rs`). Tiếng nói không gửi đi đâu.
//! Mô hình tiếng Việt của Telegram (35 MB) tải một lần ở lần bấm đầu tiên; bộ nhớ của nó được trả lại khi nghe xong.
use crate::{config::dir, echo::Echo, fix::{upper, Fix}, voice::{Model, Word, RATE}, win::*};
use std::{fs, os::windows::process::CommandExt, path::{Path, PathBuf}, process::{Command, Stdio}, ptr::{null, null_mut}, sync::{atomic::{AtomicBool, AtomicU32, Ordering::SeqCst}, mpsc::{channel, Receiver, TryRecvError}, Arc}, thread::sleep, time::{Duration, Instant}};

/// Bản mô hình cố định: cỡ và SHA-256 của tệp nén.
const FROM: &str = "https://huggingface.co/TelegramMessenger/TinyASR/resolve/7a22af6ecb5b28aab96afb92be6b528b079a4d7d/models/vi.tzf.gz";
const SIZE_GZ: u64 = 36794068;
const HASH: &str = "57435cb0ccc03aabd571b15fe550dcb5474f7abc75d4e7f541aaa7d5cf6d25fe";
/// Im lặng chừng này giây thì tự tắt micro.
const QUIET: u64 = 20;
const DEAD: &str = "Micro không có tiếng. Xem micro có bị tắt không và quyền micro trong Settings của Windows.";
const NO_MIC: &str = "Không mở được micro. Xem lại micro và quyền micro trong Settings của Windows.";

/// `Voice`, `Nothing`, `Turn` chỉ có trong live: có người đang nói, hoá ra không nói gì, nói xong một lượt.
pub enum Heard { Loading(u32), Ready, Text(String), Voice, Nothing, Turn(String), Failed(String), Done }
/// Một lượt nghe; bỏ đi thì micro tắt.
/// `hold` là Galoa đang đọc, `work` là đang nghĩ.
pub struct Ear { stop: Arc<AtomicBool>, pub hold: Arc<AtomicBool>, pub work: Arc<AtomicBool>, level: Arc<AtomicU32>, pub rx: Receiver<Heard> }
impl Drop for Ear { fn drop(&mut self) { self.stop() } }
impl Ear {
    /// `live` thì nghe mãi, báo từng lượt nói.
    pub fn start(live: bool, wake: impl Fn() + Send + 'static) -> Ear {
        let (tx, rx) = channel();
        let (stop, hold, work, level) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)), Arc::new(AtomicU32::new(0)));
        let (s, h, b, l) = (stop.clone(), hold.clone(), work.clone(), level.clone());
        std::thread::spawn(move || {
            let say = |h| { let _ = tx.send(h); wake() };
            if let Err(e) = fetch(&s, &say).and_then(|_| if live { converse(&s, &h, &b, &l, &say) } else { listen(&s, &l, &say) }) { say(Heard::Failed(e)) }
            say(Heard::Done);
        });
        Ear { stop, hold, work, level, rx }
    }
    /// Thôi nghe; chữ cuối cùng vẫn tới trước `Done`.
    pub fn stop(&self) { self.stop.store(true, SeqCst) }
    /// Độ to của tiếng, 0 tới 1.
    pub fn level(&self) -> f32 { f32::from_bits(self.level.load(SeqCst)) }
}
pub fn home() -> PathBuf { dir().join("asr") }

// ---- Tải mô hình ----
pub fn ready() -> bool { home().join("vi.tzf").is_file() }
pub fn fetch(stop: &AtomicBool, say: &dyn Fn(Heard)) -> Result<(), String> {
    let (to, part, tmp) = (home().join("vi.tzf"), home().join("vi.part"), home().join("vi.tmp"));
    if to.is_file() { return Ok(()) }
    fs::create_dir_all(home()).map_err(|e| e.to_string())?;
    download(FROM, &part, SIZE_GZ, stop, &|n| say(Heard::Loading((n * 100 / SIZE_GZ) as u32)))?;
    if stop.load(SeqCst) { return Ok(()) }
    let raw = fs::read(&part).map_err(|e| e.to_string())?;
    let _ = fs::remove_file(&part);
    let out = if sha256(&raw) == HASH { gunzip(&raw) } else { None };
    fs::write(&tmp, out.ok_or("Tệp giọng nói tải về bị hỏng. Bấm micro để tải lại.")?).and_then(|_| fs::rename(&tmp, &to)).map_err(|e| e.to_string())
}
/// Tải bằng curl có sẵn của Windows; đứt giữa chừng thì lần sau tải tiếp.
pub fn download(url: &str, to: &Path, size: u64, stop: &AtomicBool, say: &dyn Fn(u64)) -> Result<(), String> {
    let have = || fs::metadata(to).map_or(0, |m| m.len());
    if have() > size { let _ = fs::remove_file(to); }
    if have() == size { return Ok(()) }
    let bad = || "Không tải được giọng nói. Kiểm tra mạng rồi bấm lại.".to_string();
    let curl = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default()).join(r"System32\curl.exe");
    let mut c = Command::new(curl).args(["-sfL", "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "20", "--speed-limit", "1000", "--speed-time", "30", "--retry", "2", "-C", "-", "-o"]).arg(to).arg(url)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(0x0800_0000).spawn().map_err(|_| bad())?;
    loop {
        say(have());
        if stop.load(SeqCst) { let _ = c.kill(); let _ = c.wait(); return Ok(()) }
        match c.try_wait() { Ok(None) => sleep(Duration::from_millis(200)), Ok(Some(s)) if s.success() && have() == size => return Ok(()), _ => return Err(bad()) }
    }
}
pub fn sha256(b: &[u8]) -> String {
    let mut o = [0u8; 32];
    let ok = unsafe { BCryptHash(0x41, null(), 0, b.as_ptr(), b.len() as u32, o.as_mut_ptr(), 32) } == 0;
    if ok { o.iter().map(|x| format!("{x:02x}")).collect() } else { String::new() }
}
/// Giải nén gzip (RFC 1951, 1952).
pub fn gunzip(b: &[u8]) -> Option<Vec<u8>> {
    if b.len() < 18 || b[..3] != [31, 139, 8] { return None }
    let mut p = 10;
    if b[3] & 4 != 0 { p += 2 + u16::from_le_bytes([b[10], b[11]]) as usize }
    for f in [8, 16] { if b[3] & f != 0 { p += b.get(p..)?.iter().position(|x| *x == 0)? + 1 } }
    if b[3] & 2 != 0 { p += 2 }
    let size = u32::from_le_bytes(b[b.len() - 4..].try_into().ok()?) as usize;
    let out = inflate(b.get(p..b.len() - 8)?, size)?;
    (out.len() == size).then_some(out)
}
struct Bits<'a> { b: &'a [u8], p: usize, v: u64, n: u32 }
impl Bits<'_> {
    fn fill(&mut self) { while self.n <= 48 { self.v |= (self.b.get(self.p).copied().unwrap_or(0) as u64) << self.n; self.p += 1; self.n += 8 } }
    fn get(&mut self, k: u32) -> usize { self.fill(); let r = self.v & ((1 << k) - 1); self.v >>= k; self.n -= k; r as usize }
    fn sym(&mut self, t: &[u16]) -> Option<usize> { self.fill(); let e = t[self.v as usize & 0x7fff]; let k = (e & 15) as u32; self.v >>= k; self.n -= k; (k > 0).then_some((e >> 4) as usize) }
}
/// Bảng tra 15 bit: mỗi ô là mã chữ và độ dài của nó.
fn table(len: &[u8]) -> Option<Vec<u16>> {
    let (mut t, mut code) = (vec![0u16; 1 << 15], 0usize);
    for l in 1..=15usize {
        for (s, _) in len.iter().enumerate().filter(|x| *x.1 as usize == l) {
            if code >> l != 0 { return None }
            let mut i = code.reverse_bits() >> (usize::BITS as usize - l);
            while i < 1 << 15 { t[i] = (s as u16) << 4 | l as u16; i += 1 << l }
            code += 1;
        }
        code <<= 1;
    }
    Some(t)
}
fn inflate(b: &[u8], size: usize) -> Option<Vec<u8>> {
    let mut o: Vec<u8> = Vec::with_capacity(size);
    let mut r = Bits { b, p: 0, v: 0, n: 0 };
    loop {
        let last = r.get(1) == 1;
        let (lit, dist) = match r.get(2) {
            0 => {
                r.get(r.n % 8);
                let n = r.get(16);
                if n ^ 0xffff != r.get(16) { return None }
                // Trả lại các byte đã đọc trước.
                let from = r.p - r.n as usize / 8;
                o.extend_from_slice(b.get(from..from + n)?);
                (r.p, r.v, r.n) = (from + n, 0, 0);
                if last { return Some(o) }
                continue;
            }
            1 => { let mut l = [8u8; 288]; l[144..256].fill(9); l[256..280].fill(7); (table(&l)?, table(&[5; 30])?) }
            2 => {
                let (hl, hd, hc) = (r.get(5) + 257, r.get(5) + 1, r.get(4) + 4);
                let mut c = [0u8; 19];
                for i in [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15].into_iter().take(hc) { c[i] = r.get(3) as u8 }
                let (t, mut l) = (table(&c)?, vec![]);
                while l.len() < hl + hd {
                    let (v, n) = match r.sym(&t)? { 16 => (*l.last()?, r.get(2) + 3), 17 => (0, r.get(3) + 3), 18 => (0, r.get(7) + 11), s => (s as u8, 1) };
                    l.resize(l.len() + n, v);
                }
                if l.len() != hl + hd { return None }
                (table(&l[..hl])?, table(&l[hl..])?)
            }
            _ => return None,
        };
        loop {
            match r.sym(&lit)? {
                s @ 0..=255 => o.push(s as u8),
                256 => break,
                s => {
                    let s = s - 257;
                    let n = match s { 0..=7 => s + 3, 28 => 258, 8..=27 => { let e = s / 4 - 1; ((4 + s % 4) << e) + 3 + r.get(e as u32) } _ => return None };
                    let d = r.sym(&dist)?;
                    let d = match d { 0..=3 => d + 1, 4..=29 => { let e = d / 2 - 1; ((2 + d % 2) << e) + 1 + r.get(e as u32) } _ => return None };
                    let from = o.len().checked_sub(d)?;
                    if d >= n { o.extend_from_within(from..from + n) } else { for i in 0..n { o.push(o[from + i]) } }
                }
            }
            if o.len() > size || r.p > b.len() + 16 { return None }
        }
        if last { return Some(o) }
    }
}

// ---- Micro ----
const BUF: usize = RATE / 10;
/// Micro mặc định, 16 kHz một kênh, ghi vòng tròn 4 giây.
pub struct Mic { h: H, heads: Vec<WAVEHDR>, _data: Vec<Vec<i16>>, next: usize }
impl Mic {
    pub fn open() -> Option<Mic> {
        unsafe {
            let (f, mut h) = (WAVEFORMAT { tag: 1, ch: 1, rate: RATE as u32, bytes: RATE as u32 * 2, align: 2, bits: 16, more: 0 }, null_mut());
            if waveInOpen(&mut h, u32::MAX, &f, 0, 0, 0) != 0 { return None }
            let mut data = vec![vec![0i16; BUF]; 40];
            let heads = data.iter_mut().map(|d| WAVEHDR { data: d.as_mut_ptr(), len: BUF as u32 * 2, got: 0, user: 0, flags: 0, loops: 0, next: null_mut(), res: 0 }).collect();
            let mut m = Mic { h, heads, _data: data, next: 0 };
            for w in &mut m.heads { waveInPrepareHeader(h, w, SIZE); waveInAddBuffer(h, w, SIZE); }
            (waveInStart(h) == 0).then_some(m)
        }
    }
    /// Những gì đã thu từ lần đọc trước.
    pub fn read(&mut self, last: bool) -> Vec<f32> {
        let mut o = vec![];
        unsafe {
            if last { waveInReset(self.h); }
            for _ in 0..self.heads.len() {
                let w: *mut WAVEHDR = &mut self.heads[self.next];
                if std::ptr::read_volatile(&(*w).flags) & 1 == 0 { break }
                o.extend(std::slice::from_raw_parts((*w).data, (*w).got as usize / 2).iter().map(|s| *s as f32 / 32768.0));
                self.next = (self.next + 1) % self.heads.len();
                if last { (*w).flags &= !1 } else { waveInAddBuffer(self.h, w, SIZE); }
            }
        }
        o
    }
}
const SIZE: u32 = std::mem::size_of::<WAVEHDR>() as u32;
impl Drop for Mic { fn drop(&mut self) { unsafe { waveInReset(self.h); for w in &mut self.heads { waveInUnprepareHeader(self.h, w, SIZE); } waveInClose(self.h); } } }

// ---- Nghe ----
/// Đoạn đang nói được nghe lại từ đầu mỗi lần có thêm tiếng, nên chữ cứ đúng dần; ngừng đủ lâu thì chốt và sang đoạn mới.
struct Talk<'a> { m: &'a Model, fix: Fix, end: bool, x: Vec<f32>, done: String, open: Vec<Word>, heard: usize, wait: usize, pause: f32 }
/// Ngừng nói chừng này giây thì hết câu.
const PAUSE: f32 = 1.5;
/// Đoạn dài hơn thế này (giây) thì cắt ở chỗ nghỉ dài nhất phía cuối.
const LONG: usize = 15;
fn join(w: &[Word]) -> String { w.iter().map(|w| &*w.text).collect::<Vec<_>>().join(" ") }
impl<'a> Talk<'a> {
    fn new(m: &'a Model) -> Self { Talk { m, fix: Fix::load(), end: false, x: vec![], done: String::new(), open: vec![], heard: 0, wait: RATE / 2, pause: PAUSE } }
    fn text(&self) -> String { self.fix.run(&self.raw(), self.end) }
    fn raw(&self) -> String { let o = self.cap(join(&self.open)); if self.done.is_empty() { o } else if o.is_empty() { self.done.clone() } else { format!("{} {o}", self.done) } }
    /// Viết hoa chữ đầu câu.
    fn cap(&self, t: String) -> String { if !self.done.is_empty() && !self.done.ends_with(['.', '?', '!', '…']) { return t } upper(&t) }
    fn close(&mut self, n: usize, stop: bool) {
        let t = self.cap(join(&self.open[..n]));
        if t.is_empty() { return }
        if !self.done.is_empty() { self.done.push(' ') }
        self.done += &t;
        if stop && !t.ends_with(['.', '?', '!', '…', ',', ':']) { self.done.push('.') }
        self.open.drain(..n);
    }
    /// Thêm tiếng; trả về cả bài nói nếu chữ vừa đổi.
    fn push(&mut self, x: &[f32], end: bool) -> Option<String> {
        self.x.extend_from_slice(x);
        let (was, t) = (self.text(), Instant::now());
        self.end = end;
        if self.x.len() == self.heard { let now = self.text(); return (now != was).then_some(now) }
        if self.x.len() - self.heard < self.wait && !end { return None }
        // Im phăng phắc thì khỏi nghe.
        let loud = self.x.chunks(BUF).any(|c| c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32 > 1e-6);
        self.open = if loud { self.m.hear(&self.x) } else { vec![] };
        self.heard = self.x.len();
        // Máy chậm thì nghe lại thưa hơn, để dùng nhiều nhất một phần ba thời gian.
        self.wait = ((t.elapsed().as_secs_f32() * 3.0 * RATE as f32) as usize).max(RATE / 2);
        let long = self.x.len() as f32 / RATE as f32;
        let cut = match self.open.last() {
            None => self.x.len().saturating_sub(RATE),
            Some(w) if long - w.end > self.pause => { let at = ((w.end + 1.0) * RATE as f32) as usize; self.close(self.open.len(), true); at }
            Some(_) if self.x.len() > LONG * RATE => {
                let gap = |i: usize| self.open[i].start - self.open[i - 1].end;
                match (1..self.open.len()).filter(|i| self.open[*i].start > long * 0.5).max_by(|a, b| gap(*a).total_cmp(&gap(*b))) {
                    Some(i) => { let at = (self.open[i].start - gap(i).min(0.4) / 2.0) * RATE as f32; self.close(i, false); at as usize }
                    None => { self.close(self.open.len(), false); self.x.len() }
                }
            }
            _ => 0,
        };
        self.x.drain(..cut.min(self.x.len()));
        self.heard = self.heard.min(self.x.len());
        let now = self.text();
        (now != was).then_some(now)
    }
}
fn model() -> Result<Model, String> { Model::load(&home().join("vi.tzf")).map_err(|_| { let _ = fs::remove_file(home().join("vi.tzf")); "Tệp giọng nói bị hỏng. Bấm micro để tải lại.".into() }) }
pub fn loud(x: &[f32]) -> f32 { (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt() }
fn listen(stop: &AtomicBool, level: &AtomicU32, say: &dyn Fn(Heard)) -> Result<(), String> {
    if stop.load(SeqCst) { return Ok(()) }
    // Mở micro trước khi nạp mô hình để không mất tiếng đầu.
    let mut mic = Mic::open().ok_or(NO_MIC)?;
    say(Heard::Ready);
    let m = model()?;
    let (mut talk, mut last, mut any, t0) = (Talk::new(&m), Instant::now(), false, Instant::now());
    loop {
        let end = stop.load(SeqCst) || last.elapsed().as_secs() >= QUIET;
        let x = mic.read(end);
        if !x.is_empty() {
            any |= x.iter().any(|v| *v != 0.0);
            level.store((loud(&x) * 9.0).min(1.0).to_bits(), SeqCst);
            if let Some(t) = talk.push(&x, false) { last = Instant::now(); say(Heard::Text(t)) }
        }
        // Windows chặn quyền thì micro vẫn mở nhưng chỉ toàn số 0.
        if !any && t0.elapsed().as_secs() >= 4 { return Err(DEAD.into()) }
        if end { break }
        sleep(Duration::from_millis(30));
    }
    drop(mic);
    if let Some(t) = talk.push(&[], true) { say(Heard::Text(t)) }
    Ok(())
}

// ---- Nghe trong live ----
// Các mốc theo quy tắc lượt nói của LiveKit, tính bằng giây.
/// Nói liền chừng này mới tính là ngắt lời.
const CUT_IN: f32 = 0.5;
/// Im chừng này là nghe lại cả câu. Câu đã trọn thì gửi luôn cho AI nghĩ trước; người dùng nói tiếp thì câu đó được rút về, gộp lại. Chưa có dấu chấm hoặc còn lửng thì đợi thêm.
const REST: f32 = 0.35;
const REST_BARE: f32 = 0.8;
const REST_LONG: f32 = 2.5;
/// Dừng loa vì có tiếng mà im chừng này không ra chữ nào thì đọc tiếp.
const FALSE: f32 = 2.0;
/// Loa chỉ được dừng chừng này để đợi chữ, dù phòng còn ồn.
const HOLD: f32 = 1.0;
/// Nói tiếp trong chừng này sau khi hết lượt là vừa bị cướp lời: các lượt sau đợi lâu hơn.
const AGAIN: f32 = 1.5;
/// Phần tiếng giữ lại trước lúc nhận ra có người nói.
const LEAD: usize = RATE / 2;
/// Tiếng dừng ở các từ này thì người nói chưa hết ý.
const OPEN: &[&str] = &["và", "thì", "là", "của", "nhưng", "vì", "nếu", "mà", "để", "với", "cho", "hoặc", "hay", "những", "các", "một", "bởi", "tại", "do", "khi", "ở", "từ", "như", "rằng", "về", "trong", "ừm", "ờ", "à", "kiểu"];
pub fn unfinished(t: &str) -> bool { !t.ends_with(['.', '?', '!']) && t.split_whitespace().last().is_some_and(|w| { let w = w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase(); OPEN.contains(&&*w) }) }
/// Tiếng đệm như "ừ", "vâng": người nghe đang theo dõi chứ không ngắt lời.
pub fn nod(t: &str) -> bool {
    let t = t.to_lowercase();
    let w: Vec<&str> = t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    w.len() <= 3 && w.iter().all(|w| ["ừ", "ừm", "ờ", "à", "ạ", "vâng", "dạ", "ok", "okay", "oke", "rồi", "đúng", "hả", "uh", "ồ"].contains(w))
}
/// Micro nghe lại chính tiếng Galoa: từ bốn chữ trở lên và phần lớn là một đoạn liền trong câu đang đọc.
pub fn echoed(t: &str, said: &str) -> bool {
    let w = |s: &str| s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect::<Vec<_>>();
    let (t, said) = (w(t), w(said));
    let run = (0..t.len()).flat_map(|i| (0..said.len()).map(move |j| (i, j))).map(|(i, j)| t[i..].iter().zip(&said[j..]).take_while(|(a, b)| a == b).count()).max().unwrap_or(0);
    t.len() >= 4 && run * 4 >= t.len() * 3
}
/// Có người nói hay không, theo độ to so với tiếng nền; nền tự chỉnh theo phòng.
struct Gate { floor: f32, run: usize }
impl Gate {
    fn hears(&mut self, x: &[f32]) -> bool {
        let v = loud(x);
        self.floor = if v < self.floor { self.floor * 0.7 + v * 0.3 } else { (self.floor * 1.004).min(v) }.max(0.0004);
        // 60 mili giây liền mới tính, để tiếng gõ phím không lọt vào.
        self.run = if v > (self.floor * 3.0).max(0.002) { self.run + 1 } else { 0 };
        self.run >= 3
    }
}
/// Một lượt nói đang nghe, đo bằng số mẫu.
struct Turns<'a> { talk: Talk<'a>, gate: Gate, lead: Vec<f32>, rest: Vec<f32>, on: bool, told: bool, spoke: usize, quiet: usize, /** Từ lúc báo có người nói; từ lúc hết lượt trước; đợi thêm (giây). */ held: Option<usize>, since: usize, slow: f32 }
impl<'a> Turns<'a> {
    fn new(m: &'a Model) -> Self { let mut talk = Talk::new(m); talk.pause = 9.0; Turns { talk, gate: Gate { floor: 0.002, run: 0 }, lead: vec![], rest: vec![], on: false, told: false, spoke: 0, quiet: 0, held: None, since: usize::MAX / 2, slow: 0.0 } }
    fn clear(&mut self) { let t = &mut self.talk; t.x.clear(); t.done.clear(); t.open.clear(); (t.heard, t.wait, t.end) = (0, RATE / 2, false); (self.on, self.told, self.spoke, self.quiet, self.held) = (false, false, 0, 0, None) }
    fn push(&mut self, x: &[f32], say: &dyn Fn(Heard)) {
        const STEP: usize = RATE / 50;
        self.rest.extend_from_slice(x);
        let x: Vec<f32> = self.rest.drain(..self.rest.len() / STEP * STEP).collect();
        for c in x.chunks_exact(STEP) {
            if self.gate.hears(c) { (self.on, self.quiet) = (true, 0) } else { self.quiet += STEP }
            self.lead.extend_from_slice(c);
            if self.on { self.spoke += STEP }
            self.since = self.since.saturating_add(STEP);
            if let Some(h) = &mut self.held { *h += STEP }
        }
        let secs = |n: usize| n as f32 / RATE as f32;
        if self.on {
            let new = std::mem::take(&mut self.lead);
            let end = secs(self.quiet) >= REST;
            if !self.told && secs(self.spoke.saturating_sub(self.quiet)) >= CUT_IN {
                (self.told, self.held) = (true, Some(0));
                if secs(self.since.saturating_sub(self.spoke)) < AGAIN { self.slow = (self.slow + 0.4).min(1.2) }
                say(Heard::Voice)
            }
            if let Some(t) = self.talk.push(&new, end) { say(Heard::Text(t)) }
            if self.held.is_some_and(|h| secs(h) >= HOLD) { self.held = None; if self.talk.text().is_empty() { say(Heard::Nothing) } }
            self.on = !end;
            if !end { return }
            self.spoke = 0;
        } else { let n = self.lead.len().saturating_sub(LEAD); self.lead.drain(..n); }
        let t = self.talk.text();
        let wait = if t.is_empty() { FALSE } else if unfinished(&t) { REST_LONG } else if t.ends_with(['.', '?', '!']) { REST + self.slow } else { REST_BARE + self.slow };
        if secs(self.quiet) < wait { return }
        if !t.is_empty() { self.clear(); (self.since, self.slow) = (0, (self.slow - 0.1).max(0.0)); say(Heard::Turn(t)) } else if !self.talk.x.is_empty() { let told = self.told; self.clear(); if told { say(Heard::Nothing) } }
    }
}
/// Micro cho live: có khử tiếng loa thì nghe cả khi Galoa đang đọc, không thì chỉ nghe lúc Galoa im.
enum Source { Clean(Receiver<Vec<f32>>), Plain(Mic) }
fn converse(stop: &AtomicBool, hold: &AtomicBool, work: &AtomicBool, level: &AtomicU32, say: &dyn Fn(Heard)) -> Result<(), String> {
    if stop.load(SeqCst) { return Ok(()) }
    let mut mic = match Echo::start() { Some(e) => Source::Clean(e), None => Source::Plain(Mic::open().ok_or(NO_MIC)?) };
    let m = model()?;
    say(Heard::Ready);
    let (mut turns, mut last, mut any, t0) = (Turns::new(&m), Instant::now(), false, Instant::now());
    while !stop.load(SeqCst) && last.elapsed().as_secs() < QUIET * 3 {
        let busy = hold.load(SeqCst);
        let x = match &mut mic {
            Source::Clean(e) => {
                let mut x = vec![];
                loop { match e.try_recv() { Ok(v) => x.extend(v), Err(TryRecvError::Empty) => break x, Err(_) => { mic = Source::Plain(Mic::open().ok_or(NO_MIC)?); break x } } }
            }
            Source::Plain(m) => { let x = m.read(false); if busy { turns.clear(); turns.lead.clear(); vec![] } else { x } }
        };
        any |= busy || x.iter().any(|v| *v != 0.0);
        if !any && t0.elapsed().as_secs() >= 4 { return Err(DEAD.into()) }
        if !x.is_empty() { level.store((loud(&x) * 9.0).min(1.0).to_bits(), SeqCst); turns.push(&x, say) }
        if busy || work.load(SeqCst) || !turns.talk.text().is_empty() { last = Instant::now() }
        sleep(Duration::from_millis(30));
    }
    Ok(())
}

#[cfg(test)]
mod tests { use super::*;
    /// WAV 16 kHz một kênh trong thư mục ASR_WAV, đọc từng 0,1 giây như micro.
    #[test] #[ignore] fn hears() {
        fetch(&AtomicBool::new(false), &|h| if let Heard::Loading(p) = h { eprint!("{p}% ") }).unwrap();
        let t = Instant::now();
        let m = Model::load(&home().join("vi.tzf")).unwrap();
        eprintln!("\nnạp {:?}", t.elapsed());
        for f in fs::read_dir(std::env::var("ASR_WAV").unwrap()).unwrap().flatten().take(12) {
            let b = fs::read(f.path()).unwrap();
            let x: Vec<f32> = b[44..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect();
            let t = Instant::now();
            let whole = join(&m.hear(&x));
            let (one, t, mut worst, mut n, mut k) = (t.elapsed(), Instant::now(), Duration::ZERO, 0, Talk::new(&m));
            for c in x.chunks(BUF) { let t = Instant::now(); n += k.push(c, false).is_some() as i32; worst = worst.max(t.elapsed()) }
            k.push(&[], true);
            eprintln!("{} | {:.1}s tiếng, nghe một lượt {one:?}; nói tới đâu ghi tới đó {:?}, chậm nhất {worst:?}, đổi {n} lần\nMOT {whole}\nDAN {}", f.file_name().to_string_lossy(), x.len() as f32 / 16000.0, t.elapsed(), k.text());
        }
    }
    /// Ghi chữ thô của mọi tệp trong ASR_WAV (phần ASR_PART trên 4) ra ASR_OUT.
    #[test] #[ignore] fn dumps() {
        use std::io::Write;
        let part: usize = std::env::var("ASR_PART").unwrap().parse().unwrap();
        let m = Model::load(&home().join("vi.tzf")).unwrap();
        let mut o = fs::File::create(format!("{}{part}.tsv", std::env::var("ASR_OUT").unwrap())).unwrap();
        let mut fs: Vec<_> = fs::read_dir(std::env::var("ASR_WAV").unwrap()).unwrap().flatten().map(|f| f.path()).collect();
        fs.sort();
        for f in fs.iter().skip(part).step_by(4) {
            let x: Vec<f32> = std::fs::read(f).unwrap()[44..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0).collect();
            writeln!(o, "{}\t{}", f.file_stem().unwrap().to_string_lossy(), join(&m.hear(&x))).unwrap();
        }
    }
    /// Ba câu cách nhau 2 giây rì rầm rồi 6 giây chỉ có tiếng ồn.
    #[test] #[ignore] fn pauses() {
        let m = Model::load(&home().join("vi.tzf")).unwrap();
        let mut seed = 1u32;
        let mut hiss = |n: usize| (0..n * RATE).map(|_| { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); (seed >> 16) as f32 / 65536.0 * 0.006 - 0.003 }).collect::<Vec<f32>>();
        let mut x = hiss(3);
        for f in fs::read_dir(std::env::var("ASR_WAV").unwrap()).unwrap().flatten().take(3) { x.extend(fs::read(f.path()).unwrap()[44..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)); x.extend(hiss(2)) }
        x.extend(hiss(6));
        let (mut k, t, mut top) = (Talk::new(&m), Instant::now(), 0);
        for c in x.chunks(BUF) { k.push(c, false); top = top.max(k.x.len()) }
        k.push(&[], true);
        eprintln!("NGHI {}s tiếng, xử lý {:?}, đoạn dài nhất {:.1}s: {}", x.len() / RATE, t.elapsed(), top as f32 / RATE as f32, k.text());
        assert!(k.done.matches('.').count() >= 3 && k.x.len() < 3 * RATE);
    }
    #[test] fn manners() {
        assert!(nod("Ừ.") && nod("Vâng ạ") && nod("dạ đúng rồi") && !nod("Dừng lại") && !nod("à cho hỏi chút"));
        assert!(unfinished("Tôi muốn hỏi về") && unfinished("Hôm nay trời đẹp và") && !unfinished("Hôm nay trời đẹp") && !unfinished("Là gì?"));
        assert!(echoed("trời hôm nay đẹp quá", "Trời hôm nay đẹp quá, bạn nhỉ?") && !echoed("Đà Lạt", "Đà Lạt hay Sa Pa?") && !echoed("hôm nay tôi muốn đi chơi", "Trời hôm nay đẹp quá"));
    }
    /// Các tệp trong ASR_WAV, cách nhau 3 giây có tiếng nền: mỗi câu phải ra đúng một lượt; tiếng gõ thì không.
    #[test] #[ignore] fn turns() {
        let m = model().unwrap();
        let mut seed = 1u32;
        let mut hiss = |n: usize, g: f32| (0..n * RATE / 10).map(|_| { seed = seed.wrapping_mul(1664525).wrapping_add(1013904223); ((seed >> 16) as f32 / 65536.0 - 0.5) * g }).collect::<Vec<f32>>();
        let (mut x, mut ends) = (hiss(20, 0.004), vec![]);
        let mut fs: Vec<_> = fs::read_dir(std::env::var("ASR_WAV").unwrap()).unwrap().flatten().map(|f| f.path()).collect();
        fs.sort();
        for f in fs.iter().take(8) { x.extend(fs::read(f).unwrap()[44..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)); ends.push(x.len() as f32 / RATE as f32); x.extend(hiss(30, 0.004)) }
        x.extend(hiss(8, 0.3));
        x.extend(hiss(40, 0.004));
        let (mut t, at, log) = (Turns::new(&m), std::cell::Cell::new(0), std::cell::RefCell::new(vec![]));
        for c in x.chunks(480) { at.set(at.get() + c.len()); t.push(c, &|h| { let s = at.get() as f32 / RATE as f32; match h { Heard::Voice => println!("{s:.2} có tiếng"), Heard::Nothing => { println!("{s:.2} không nói gì"); log.borrow_mut().push(false) } Heard::Turn(t) => { println!("{s:.2} LƯỢT {t}"); log.borrow_mut().push(true) } _ => {} } }) }
        println!("hết tiếng ở {ends:.2?}");
        assert_eq!(log.borrow().iter().filter(|x| **x).count(), ends.len());
    }
    #[test] fn unpacks() {
        // Mã cố định, rồi khối không nén.
        assert_eq!(inflate(&[75, 76, 132, 129, 164, 100, 0], 12).unwrap(), b"aaaaaaaaaabc");
        assert_eq!(inflate(&[1, 2, 0, 253, 255, 104, 105], 2).unwrap(), b"hi");
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
