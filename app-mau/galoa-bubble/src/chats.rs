//! Lịch sử chat: mỗi cuộc một tệp `%APPDATA%\galoa-bubble\chats\01.json`. Cuộc chưa nhắn gì thì không có tệp nên tự mất.
use crate::{json::{parse, V}, obj, Msg};
use std::{fs, path::{Path, PathBuf}};

/// Một cuộc chat đọc lại từ tệp. `session` chỉ dùng được với đúng `cli` đã tạo ra nó.
pub struct Chat { pub session: String, pub cli: String, pub msgs: Vec<Msg> }
pub fn dir() -> PathBuf { crate::config::dir().join("chats") }
pub fn name(id: u32) -> String { format!("Poster {id:02}") }
fn ids(d: &Path) -> Vec<u32> {
    let mut l: Vec<u32> = fs::read_dir(d).into_iter().flatten().flatten().filter_map(|f| f.file_name().to_str()?.strip_suffix(".json")?.parse().ok()).collect();
    l.sort_by(|a, b| b.cmp(a));
    l
}
/// Số cho cuộc chat mới.
pub fn next(d: &Path) -> u32 { ids(d).first().map_or(1, |n| n + 1) }
/// Các cuộc đã có, mới nhất trước, kèm câu đầu người dùng nhắn.
pub fn list(d: &Path) -> Vec<(u32, String)> { ids(d).into_iter().filter_map(|i| { let c = load(d, i)?; let m = c.msgs.iter().find(|m| m.me).or(c.msgs.first())?; let t = if m.text.trim().is_empty() { m.files.iter().map(|f| crate::file_name(f)).collect::<Vec<_>>().join(", ") } else { m.text.clone() }; Some((i, t.lines().next().unwrap_or("").into())) }).collect() }
pub fn save(d: &Path, id: u32, session: &str, cli: &str, msgs: &[Msg]) -> std::io::Result<()> {
    let l: Vec<V> = msgs.iter().map(|m| obj! { "me" => m.me, "text" => &m.text, "art" => m.art.clone().unwrap_or_default(), "files" => m.files.iter().map(V::from).collect::<Vec<_>>() }).collect();
    fs::create_dir_all(d)?;
    let t = d.join(format!("{id:02}.tmp"));
    fs::write(&t, obj! { "session" => session, "cli" => cli, "msgs" => l }.dump())?;
    fs::rename(t, d.join(format!("{id:02}.json")))
}
pub fn load(d: &Path, id: u32) -> Option<Chat> {
    let v = parse(&fs::read_to_string(d.join(format!("{id:02}.json"))).ok()?)?;
    let msgs = v.get("msgs").list().iter().map(|m| Msg { me: m.b("me"), text: m.s("text").into(), lay: None, art: Some(m.s("art").to_string()).filter(|a| !a.is_empty()), files: m.get("files").list().iter().map(|f| f.str().to_string()).collect() }).collect();
    Some(Chat { session: v.s("session").into(), cli: v.s("cli").into(), msgs })
}

#[cfg(test)]
mod tests { use super::*;
    #[test] fn keeps_and_numbers() {
        let d = std::env::temp_dir().join(format!("galoa-chats-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        assert_eq!((next(&d), list(&d).len(), name(1)), (1, 0, "Poster 01".into()));
        let m = |me, t: &str, f: &[&str]| Msg { me, text: t.into(), lay: None, art: None, files: f.iter().map(|x| x.to_string()).collect() };
        save(&d, 1, "s1", "hermes", &[m(true, "chào \"bạn\"\nhai", &[r"C:\a\b.pdf"]), m(false, "Chào!", &[])]).unwrap();
        save(&d, 2, "", "codex", &[m(true, "hai", &[])]).unwrap();
        assert_eq!((next(&d), list(&d)), (3, vec![(2, "hai".into()), (1, "chào \"bạn\"".into())]));
        let c = load(&d, 1).unwrap();
        assert_eq!((&*c.session, &*c.cli, c.msgs.len(), &*c.msgs[0].text, &*c.msgs[0].files[0]), ("s1", "hermes", 2, "chào \"bạn\"\nhai", r"C:\a\b.pdf"));
        fs::remove_dir_all(&d).unwrap();
    }
}
