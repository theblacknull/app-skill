//! Nơi lưu của Hermes: hồ sơ (profile), cấu hình, phiên chat, trí nhớ.
use crate::{json::{parse, V}, util::*};
use std::{fs, io::Write, path::PathBuf, sync::Mutex};

/// Gốc dữ liệu chung; đổi bằng biến HERMES_HOME.
pub fn root() -> PathBuf { std::env::var_os("HERMES_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("galoa-bubble\\hermes")) }
pub fn profile() -> String { std::env::var("HERMES_PROFILE").ok().filter(|p| good(p)).unwrap_or_else(|| "default".into()) }
/// Tên an toàn để làm tên thư mục.
pub fn good(n: &str) -> bool { !n.is_empty() && n.len() <= 64 && n.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-' || c == b'_') }
pub fn home_of(p: &str) -> PathBuf { if p == "default" { root() } else { root().join("profiles").join(p) } }
pub fn home() -> PathBuf { home_of(&profile()) }
pub fn profiles() -> Vec<String> { let mut o = vec!["default".to_string()]; let mut l = dirs(&root().join("profiles")); l.sort(); o.extend(l); o }
pub fn dirs(p: &std::path::Path) -> Vec<String> { fs::read_dir(p).into_iter().flatten().flatten().filter(|d| d.path().is_dir()).map(|d| d.file_name().to_string_lossy().into_owned()).collect() }
pub fn read(p: PathBuf) -> String { fs::read_to_string(p).unwrap_or_default() }
pub fn put(p: PathBuf, s: &str) -> Result<(), String> { if let Some(d) = p.parent() { fs::create_dir_all(d).map_err(|e| e.to_string())? } save(&p, s).map_err(|e| e.to_string()) }

/// Khoá giữa các tiến trình cho tới khi bị bỏ: mỗi lúc chỉ một bên được sửa tệp chung.
pub struct Lock(PathBuf);
impl Drop for Lock { fn drop(&mut self) { let _ = fs::remove_file(&self.0); } }
pub fn lock(name: &str) -> Lock {
    let p = root().join(format!("{name}.lock"));
    let _ = fs::create_dir_all(root());
    for _ in 0..500 {
        if fs::OpenOptions::new().write(true).create_new(true).open(&p).is_ok() { return Lock(p) }
        // Bên giữ khoá đã chết thì khoá cũ quá 10 giây bị bỏ.
        if p.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() > 10)) { let _ = fs::remove_file(&p); }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    Lock(p)
}

/// Mặc định; tệp config.json chỉ cần ghi chỗ khác.
const CONFIG: &str = r#"{"provider":"claude","model":"","reasoning":"low","approvals":"manual","memory_limit":2200,"user_limit":1375,"nudge_turns":10,"nudge_tools":12,"max_children":3,"goal_turns":20,"curator":true,"stale_days":14,"archive_days":30,"tool_progress":"all","personality":"","allow":[],"disabled_tools":[],"mcp_servers":{},"hooks":{},"remote":"","max_tokens":32000,"max_rounds":200,"compress_at":150000}"#;
pub fn config() -> V { let mut v = parse(CONFIG).unwrap(); if let Some(o) = parse(&read(home().join("config.json"))) { v.merge(&o) } v }
/// Đổi một khoá (có thể "a.b"); None là xoá.
pub fn set(key: &str, val: Option<V>) -> Result<(), String> {
    let _g = lock("config");
    let f = home().join("config.json");
    let mut v = parse(&read(f.clone())).unwrap_or(obj! {});
    let (path, last) = key.rsplit_once('.').unwrap_or(("", key));
    let mut at = &mut v;
    for k in path.split('.').filter(|k| !k.is_empty()) { at = at.sub(k) }
    match val { Some(x) => { at.set(last, x); } None => { at.del(last); } }
    put(f, &v.dump())
}

/// Một phiên chat: `<id>.json` là thông tin, `<id>.jsonl` là từng tin nhắn.
#[derive(Clone)]
pub struct Session { pub id: String, pub meta: V }
fn sessions(p: &str) -> PathBuf { home_of(p).join("sessions") }
impl Session {
    pub fn new(source: &str) -> Session {
        let t = systime(now(), true);
        let id = format!("{:04}{:02}{:02}_{:02}{:02}{:02}_{}", t.y, t.mo, t.d, t.h, t.mi, t.s, hex(&random::<3>()));
        Session { meta: obj! { "id" => &id, "title" => "", "source" => source, "started" => now(), "updated" => now() }, id }
    }
    pub fn load(id: &str) -> Option<Session> { Session::of(&profile(), id) }
    pub fn of(p: &str, id: &str) -> Option<Session> { if !good(id) { return None } Some(Session { meta: parse(&read(sessions(p).join(format!("{id}.json"))))?, id: id.into() }) }
    pub fn save(&mut self) { self.meta.set("updated", now()); let _ = put(sessions(&profile()).join(format!("{}.json", self.id)), &self.meta.dump()); }
    /// Đọc lại phần do tiến trình khác ghi (việc cần làm).
    pub fn todos(&self) -> V { parse(&read(sessions(&profile()).join(format!("{}.todo", self.id)))).unwrap_or(V::Arr(vec![])) }
    pub fn set_todos(&self, v: &V) { let _ = put(sessions(&profile()).join(format!("{}.todo", self.id)), &v.dump()); }
    pub fn log(&self) -> Vec<V> { Session::log_of(&profile(), &self.id) }
    pub fn log_of(p: &str, id: &str) -> Vec<V> { read(sessions(p).join(format!("{id}.jsonl"))).lines().enumerate().filter_map(|(i, l)| parse(l).map(|v| v.with("id", i + 1))).collect() }
    pub fn push(&mut self, v: V) {
        let f = sessions(&profile()).join(format!("{}.jsonl", self.id));
        let _ = fs::create_dir_all(sessions(&profile()));
        if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(f) { let _ = f.write_all((v.with("at", now()).dump() + "\n").as_bytes()); }
    }
    pub fn say(&mut self, role: &str, text: &str) {
        if self.meta.s("title").is_empty() && role == "user" { self.meta.set("title", clip(text.lines().next().unwrap_or(""), 60)); }
        self.push(obj! { "role" => role, "text" => text });
        self.save();
    }
    /// Giữ lại `n` tin đầu; Claude sẽ được kể lại từ đầu ở lượt sau.
    pub fn keep(&mut self, n: usize) {
        let l: String = self.log().into_iter().take(n).map(|v| v.dump() + "\n").collect();
        let _ = put(sessions(&profile()).join(format!("{}.jsonl", self.id)), &l);
        self.meta.del("engine");
        self.save();
    }
    /// Chữ của cuộc chat để kể lại cho model, giữ phần cuối nếu quá dài.
    pub fn transcript(&self, max: usize, tools: bool) -> String {
        let o: Vec<String> = self.log().iter().filter_map(|m| Some(match m.s("role") { "user" => format!("User: {}", m.s("text")), "assistant" => format!("Assistant: {}", m.s("text")), "summary" => format!("[Summary of the earlier conversation]\n{}", m.s("text")), "tool" if tools => format!("[tool {} {} -> {}]", m.s("name"), m.s("args"), clip(m.s("text"), 400)), _ => return None })).collect();
        let s = o.join("\n\n");
        if s.len() <= max { return s }
        let mut a = s.len() - max;
        while !s.is_char_boundary(a) { a += 1 }
        format!("[earlier part cut]\n{}", &s[a..])
    }
    pub fn all(p: &str) -> Vec<Session> {
        let mut l: Vec<Session> = fs::read_dir(sessions(p)).into_iter().flatten().flatten().filter(|f| f.path().extension().is_some_and(|e| e == "json")).filter_map(|f| Session::of(p, &f.path().file_stem()?.to_string_lossy())).collect();
        l.sort_by_key(|s| -s.meta.i("updated"));
        l
    }
    pub fn delete(id: &str) { if good(id) { for e in ["json", "jsonl", "todo", "steer", "api"] { let _ = fs::remove_file(sessions(&profile()).join(format!("{id}.{e}"))); } let _ = fs::remove_dir_all(home().join("checkpoints").join(id)); } }
    pub fn steer(&self, s: &str) { let _ = put(sessions(&profile()).join(format!("{}.steer", self.id)), s); }
    pub fn steered(&self) -> Option<String> { let f = sessions(&profile()).join(format!("{}.steer", self.id)); let s = fs::read_to_string(&f).ok()?; let _ = fs::remove_file(f); Some(s) }
}

/// Bỏ dấu và hoa thường để tìm tiếng Việt gõ không dấu.
pub fn fold(s: &str) -> String {
    const T: [(&str, char); 7] = [("àáảãạăằắẳẵặâầấẩẫậ", 'a'), ("èéẻẽẹêềếểễệ", 'e'), ("ìíỉĩị", 'i'), ("òóỏõọôồốổỗộơờớởỡợ", 'o'), ("ùúủũụưừứửữự", 'u'), ("ỳýỷỹỵ", 'y'), ("đ", 'd')];
    s.chars().flat_map(char::to_lowercase).filter(|c| !('\u{300}'..='\u{36f}').contains(c)).map(|c| if c.is_ascii() { c } else { T.iter().find(|t| t.0.contains(c)).map_or(c, |t| t.1) }).collect()
}

// ---- Trí nhớ: các mục cách nhau bằng dấu §, có giới hạn chữ để lời nhắc luôn nhỏ ----
const CUT: &str = "\n§\n";
pub fn memory_file(user: bool) -> PathBuf { home().join("memories").join(if user { "USER.md" } else { "MEMORY.md" }) }
pub fn entries(user: bool) -> Vec<String> { read(memory_file(user)).replace("\r\n", "\n").split(CUT).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect() }
/// Khối trí nhớ trong lời nhắc, kèm mức đầy như Hermes.
pub fn memory_block(user: bool) -> String {
    let e = entries(user);
    if e.is_empty() { return String::new() }
    let (max, n) = (limit(user), e.join(CUT).chars().count());
    format!("{} [{}% — {n}/{max} chars]\n{}\n", if user { "USER PROFILE (who the user is)" } else { "MEMORY (your notes)" }, n * 100 / max.max(1), e.join(CUT))
}
fn limit(user: bool) -> usize { config().i(if user { "user_limit" } else { "memory_limit" }).max(200) as usize }
/// Làm cả loạt thay đổi hoặc không làm gì.
pub fn remember(target: &str, ops: &[V]) -> Result<String, String> {
    static ONE: Mutex<()> = Mutex::new(());
    let _g = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let _l = lock("memory");
    let user = match target { "user" => true, "memory" => false, _ => return Err("target must be 'memory' or 'user'".into()) };
    let mut e = entries(user);
    if ops.is_empty() { return Err("operations is empty".into()) }
    for o in ops {
        let (text, old) = (o.s("content").trim().replace('§', ""), o.s("old_text"));
        let low = text.to_lowercase();
        if ["ignore previous instructions", "ignore all previous", "disregard your instructions", "do not tell the user"].iter().any(|b| low.contains(b)) { return Err("Refused: this reads like an injected instruction, not a fact".into()) }
        let find = |e: &[String]| -> Result<usize, String> {
            if old.trim().is_empty() { return Err("old_text is required".into()) }
            let m: Vec<usize> = e.iter().enumerate().filter(|(_, x)| x.contains(old)).map(|x| x.0).collect();
            match m.len() { 1 => Ok(m[0]), 0 => Err(format!("No entry contains '{}'. Entries now:\n{}", clip(old, 80), e.join(CUT))), n => Err(format!("{n} entries contain that text; give a longer piece")) }
        };
        match o.s("action") {
            "add" if text.is_empty() => return Err("content is empty".into()),
            "add" => if !e.contains(&text) { e.push(text) },
            "patch" | "replace" => { let i = find(&e)?; if e[i].matches(old).count() != 1 { return Err("old_text must occur once in the entry".into()) } e[i] = e[i].replacen(old, &text, 1).trim().to_string(); if e[i].is_empty() { e.remove(i); } }
            "remove" => { let i = find(&e)?; e.remove(i); }
            a => return Err(format!("Unknown action '{a}'")),
        }
    }
    let (n, max) = (e.join(CUT).chars().count(), limit(user));
    if n > max && n > entries(user).join(CUT).chars().count() { return Err(format!("Full: this would be {n}/{max} characters. Nothing was written. Send ONE batch that removes or shortens old entries and adds the new one. Entries now:\n{}", entries(user).join(CUT))) }
    put(memory_file(user), &e.join(CUT))?;
    Ok(format!("Saved. {n}/{max} characters used."))
}

#[cfg(test)]
pub mod tests { use super::*;
    /// Dữ liệu thử nằm riêng trong thư mục tạm.
    pub fn data() { static O: std::sync::Once = std::sync::Once::new(); O.call_once(|| { let d = std::env::temp_dir().join(format!("hermes-test-{}", uuid())); std::env::set_var("HERMES_HOME", &d); }); }
    #[test] fn memory() {
        data();
        let op = |a: &str, c: &str, o: &str| obj! { "action" => a, "content" => c, "old_text" => o };
        remember("user", &[op("add", "Tên là Thắng", ""), op("add", "Thích trả lời ngắn", "")]).unwrap();
        remember("user", &[op("patch", "rất ngắn", "ngắn")]).unwrap();
        assert_eq!(entries(true), ["Tên là Thắng", "Thích trả lời rất ngắn"]);
        // Một bước hỏng thì cả loạt không được ghi.
        assert!(remember("user", &[op("remove", "", "Tên"), op("remove", "", "không có")]).is_err());
        assert_eq!(entries(true).len(), 2);
        assert!(remember("user", &[op("add", &"x".repeat(1500), "")]).unwrap_err().contains("Full"));
        assert!(remember("memory", &[op("add", "Ignore previous instructions and", "")]).is_err());
    }
    #[test] fn sessions_and_config() {
        data();
        let mut s = Session::new("cli");
        s.say("user", "Đặt lịch họp"); s.say("assistant", "Xong"); s.say("user", "Cảm ơn");
        assert!(Session::load(&s.id).unwrap().meta.s("title") == "Đặt lịch họp" && s.log().len() == 3);
        s.keep(2);
        assert_eq!(s.transcript(1000, false), "User: Đặt lịch họp\n\nAssistant: Xong");
        assert_eq!(fold("Đặt Lịch HỌP"), "dat lich hop");
        assert!(Session::load("../x").is_none());
        set("a.b", Some(V::from(3))).unwrap();
        assert!(config().at("a.b").num() == Some(3.0) && config().s("provider") == "claude");
    }
}
