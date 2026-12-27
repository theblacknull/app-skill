//! Chat với Hermes qua Telegram. Chỉ người đã được duyệt trên máy này mới dùng được.
use crate::{agent::*, brain::*, cmd::{self, Act}, json::{parse, V}, net, store::*, util::*};
use std::{collections::HashMap, sync::{atomic::{AtomicBool, Ordering::SeqCst}, mpsc::{channel, Receiver, Sender}, Arc}, time::{Duration, Instant}};

fn key() -> Option<String> { seal(config().at("telegram.token").str(), true).filter(|k| !k.is_empty()) }
pub fn set_key(k: &str) -> Result<(), String> { let k = k.trim(); if !(k.contains(':') && k.len() < 100 && k.bytes().all(|c| c.is_ascii_alphanumeric() || b":_-".contains(&c))) { return Err("Mã bot không đúng dạng".into()) } set("telegram.token", Some(V::from(seal(k, false).ok_or("Windows không mã hoá được")?))) }
fn call(key: &str, what: &str, body: V, ms: i32) -> Result<V, String> {
    // HERMES_TELEGRAM chỉ để thử với máy chủ giả trên máy này.
    let base = std::env::var("HERMES_TELEGRAM").ok().filter(|b| b.starts_with("http://127.0.0.1:")).unwrap_or("https://api.telegram.org".into());
    let mut r = net::send("POST", &format!("{base}/bot{key}/{what}"), &[("Content-Type", "application/json".into())], body.dump().as_bytes(), ms, &net::Abort::default())?;
    let v = parse(&r.text(8 << 20)).unwrap_or_default();
    if v.b("ok") { Ok(v.get("result").clone()) } else { Err(match r.status { 401 | 404 => "Mã bot Telegram không đúng".into(), 409 => "Bot này đang được chương trình khác dùng".into(), s => format!("Telegram báo lỗi {s}: {}", clip(v.s("description"), 200)) }) }
}
fn send(key: &str, chat: i64, s: &str) { let c: Vec<char> = s.chars().collect(); for p in c.chunks(2000) { let t: String = p.iter().collect(); if !t.trim().is_empty() { let _ = call(key, "sendMessage", obj! { "chat_id" => chat, "text" => t }, 30_000); } } }
fn allowed() -> Vec<i64> { config().at("telegram.allow").list().iter().filter_map(|x| x.num()).map(|x| x as i64).collect() }
pub fn broadcast(s: &str) { if let Some(k) = key() { for c in allowed() { send(&k, c, s) } } }
fn wait_file() -> std::path::PathBuf { home().join("pairing.json") }
/// Duyệt một người bằng mã hiện trên điện thoại của họ.
pub fn approve(code: &str) -> Result<String, String> {
    let l = parse(&read(wait_file())).unwrap_or_default();
    let p = l.list().iter().find(|p| p.s("code") == code.trim() && now() - p.i("at") < 3_600_000).ok_or("Mã không đúng hoặc đã quá một giờ")?.clone();
    let mut a = config().at("telegram.allow").clone();
    a.list_mut().push(p.get("chat").clone());
    set("telegram.allow", Some(a))?;
    let _ = std::fs::remove_file(wait_file());
    if let Some(k) = key() { send(&k, p.i("chat"), "Đã kết nối. Nhắn gì cũng được, /help để xem lệnh.") }
    Ok(format!("Đã duyệt {}", p.s("name")))
}
struct Chat<'a> { key: String, chat: i64, rx: &'a Receiver<String> }
impl Ui for Chat<'_> {
    fn notice(&mut self, s: &str) { send(&self.key, self.chat, s) }
    fn ask(&mut self, q: &Q) -> Option<String> {
        let mut t = if q.why.is_empty() { q.text.clone() } else { format!("{}:\n{}\n\nCho phép không? (có / luôn / không)", q.why, clip(&q.text, 1500)) };
        for (i, c) in q.choices.iter().enumerate() { t += &format!("\n{}. {c}", i + 1) }
        send(&self.key, self.chat, &t);
        self.rx.recv_timeout(Duration::from_secs(1800)).ok()
    }
}
fn talk(key: String, chat: i64, rx: Receiver<String>, stop: Arc<AtomicBool>) {
    let last = cmd::talks().into_iter().find(|s| s.meta.s("source") == "telegram" && s.meta.i("chat") == chat);
    let mut a = Agent::new(last.unwrap_or_else(|| Session::new("telegram")), "telegram");
    a.stop = stop;
    while let Ok(t) = rx.recv() {
        a.s.meta.set("chat", chat);
        let mut ui = Chat { key: key.clone(), chat, rx: &rx };
        let mut ask = match cmd::run(&mut a, &t, &mut ui) { Act::Not => t, Act::Ask(p) => p, Act::Say(s) => { send(&key, chat, &s); continue } Act::Quit => continue };
        loop {
            // Telegram tự tắt dòng "đang nhập" sau 5 giây.
            let on = Arc::new(AtomicBool::new(true));
            let (o, k) = (on.clone(), key.clone());
            std::thread::spawn(move || while o.load(SeqCst) { let _ = call(&k, "sendChatAction", obj! { "chat_id" => chat, "action" => "typing" }, 10_000); std::thread::sleep(Duration::from_secs(4)) });
            let r = a.turn(&ask, &mut ui);
            on.store(false, SeqCst);
            send(&key, chat, &match &r { Ok(r) if r.stopped => "Đã dừng.".into(), Ok(r) => r.text.clone(), Err(e) => format!("Lỗi: {e}") });
            match r { Ok(r) if !r.stopped => match a.chase(&mut ui) { Some(p) => ask = p, None => break }, _ => break }
        }
    }
}
/// Nhận tin mãi mãi. Mỗi người một luồng và một cuộc chat riêng.
pub fn listen() {
    let Some(k) = key() else { return };
    let (mut at, mut chats, mut bad) = (0i64, HashMap::<i64, (Sender<String>, Arc<AtomicBool>)>::new(), Instant::now() - Duration::from_secs(600));
    loop {
        let l = match call(&k, "getUpdates", obj! { "offset" => at, "timeout" => 25, "allowed_updates" => crate::arr!["message"] }, 40_000) { Ok(l) => l, Err(e) => { if bad.elapsed().as_secs() > 300 { println!("{e}"); bad = Instant::now() } std::thread::sleep(Duration::from_secs(5)); continue } };
        for u in l.list() {
            at = u.i("update_id") + 1;
            let m = u.get("message");
            let (chat, text) = (m.at("chat.id").num().unwrap_or(0.0) as i64, m.s("text").trim().to_string());
            // Nhóm thì ai cũng nhắn được, nên chỉ nhận chat riêng.
            if m.at("chat.type").str() != "private" || chat == 0 { continue }
            if !allowed().contains(&chat) {
                let mut w = parse(&read(wait_file())).unwrap_or_default();
                if w.list().iter().any(|p| p.i("chat") == chat && now() - p.i("at") < 3_600_000) || w.list().len() >= 5 { continue }
                let code = format!("{:06}", u32::from_le_bytes(random::<4>()) % 1_000_000);
                w.list_mut().retain(|p| now() - p.i("at") < 3_600_000);
                w.list_mut().push(obj! { "chat" => chat, "name" => clip(m.at("from.first_name").str(), 40), "code" => &code, "at" => now() });
                let _ = put(wait_file(), &w.dump());
                send(&k, chat, &format!("Mã ghép: {code}\nTrên máy tính gõ: hermes pairing {code}"));
                println!("{} muốn kết nối. Nếu đúng người của mình: hermes pairing {code}", m.at("from.first_name").str());
                continue;
            }
            if text.is_empty() { send(&k, chat, "Hiện chỉ đọc được chữ."); continue }
            if text == "/stop" { if let Some(c) = chats.get(&chat) { c.1.store(true, SeqCst); let _ = c.0.send("không".into()); } continue }
            let new = || { let ((tx, rx), s) = (channel(), Arc::new(AtomicBool::new(false))); let (k, s2) = (k.clone(), s.clone()); std::thread::spawn(move || talk(k, chat, rx, s2)); (tx, s) };
            let text = if text == "/start" { "/help".to_string() } else { text };
            if chats.entry(chat).or_insert_with(new).0.send(text.clone()).is_err() { let c = new(); let _ = c.0.send(text); chats.insert(chat, c); }
        }
    }
}
