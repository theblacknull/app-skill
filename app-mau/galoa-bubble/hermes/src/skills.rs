//! Kỹ năng: mỗi kỹ năng một thư mục có SKILL.md, đúng dạng agentskills.io. Lời nhắc chỉ mang tên và mô tả, nội dung đọc khi cần.
use crate::{json::{parse, V}, net, store::*, util::*};
use std::{collections::HashSet, fs, path::{Path, PathBuf}, sync::Mutex};

pub struct Skill { pub name: String, pub about: String, pub group: String, pub dir: PathBuf }
fn base() -> PathBuf { home().join("skills") }
/// (tên, mô tả) trong phần đầu của SKILL.md.
fn front(t: &str) -> (String, String) {
    let mut l = t.trim_start_matches('\u{feff}').lines();
    if l.next().map(str::trim) != Some("---") { return Default::default() }
    let (mut n, mut d, mut more) = (String::new(), String::new(), false);
    for x in l.take_while(|x| x.trim() != "---") {
        let clean = |s: &str| s.trim().trim_matches(['"', '\'']).to_string();
        if let Some(v) = x.strip_prefix("name:") { n = clean(v); more = false }
        else if let Some(v) = x.strip_prefix("description:") { d = clean(v); more = matches!(&*d, "" | ">" | "|" | ">-" | "|-"); if more { d.clear() } }
        else if more && x.starts_with(' ') { if !d.is_empty() { d.push(' ') } d += x.trim() } else { more = false }
    }
    (n, d)
}
pub fn all() -> Vec<Skill> {
    let mut o = vec![];
    fn walk(d: &Path, group: &str, depth: u8, o: &mut Vec<Skill>) {
        for n in dirs(d) {
            if n.starts_with('.') { continue }
            let p = d.join(&n);
            if let Ok(t) = fs::read_to_string(p.join("SKILL.md")) { let (name, about) = front(&t); o.push(Skill { name: if name.is_empty() { n } else { name }, about, group: group.into(), dir: p }) }
            else if depth < 3 { walk(&p, &n, depth + 1, o) }
        }
    }
    walk(&base(), "", 0, &mut o);
    o.sort_by(|a, b| (&a.group, &a.name).cmp(&(&b.group, &b.name)));
    o
}
pub fn get(n: &str) -> Result<Skill, String> { all().into_iter().find(|s| s.name == n).ok_or_else(|| format!("No skill named '{n}'. Use skills_list.")) }
/// Danh sách trong lời nhắc.
pub fn index() -> String { all().iter().map(|s| format!("- {}: {}\n", s.name, clip(&s.about, 120))).collect() }

static SEEN: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);
fn seen(p: &Path, add: bool) -> bool { let mut g = SEEN.lock().unwrap(); let s = g.get_or_insert_with(HashSet::new); if add { s.insert(p.into()) } else { s.contains(p) } }
/// Tệp phụ chỉ được nằm trong bốn thư mục chuẩn.
fn inner(s: &Skill, f: &str) -> Result<PathBuf, String> {
    let p: Vec<&str> = f.split(['/', '\\']).collect();
    if p.len() < 2 || !["references", "templates", "scripts", "assets"].contains(&p[0]) || p.iter().any(|x| x.is_empty() || x.starts_with('.') || x.contains(':')) { return Err("file_path must be inside references/, templates/, scripts/ or assets/".into()) }
    Ok(s.dir.join(p.iter().collect::<PathBuf>()))
}
fn files(s: &Skill) -> Vec<String> {
    fn go(d: &Path, pre: &str, o: &mut Vec<String>) { for f in fs::read_dir(d).into_iter().flatten().flatten() { let n = format!("{pre}/{}", f.file_name().to_string_lossy()); if f.path().is_dir() { go(&f.path(), &n, o) } else { o.push(n) } } }
    let mut o = vec![];
    for d in ["references", "templates", "scripts", "assets"] { go(&s.dir.join(d), d, &mut o) }
    o
}
pub fn view(n: &str, file: &str) -> Result<String, String> {
    let s = get(n)?;
    let p = if file.is_empty() || file == "SKILL.md" { s.dir.join("SKILL.md") } else { inner(&s, file)? };
    let t = fs::read_to_string(&p).map_err(|_| format!("Cannot read {file}. Files: {}", files(&s).join(", ")))?;
    seen(&p, true);
    used(n, "uses");
    let l = files(&s);
    Ok(if file.is_empty() && !l.is_empty() { format!("{t}\n\n[Skill folder: {}]\n[Linked files, open with file_path: {}]", s.dir.display(), l.join(", ")) } else { t })
}
/// Đếm lần dùng và lần sửa để biết kỹ năng nào đã cũ.
pub fn usage() -> V { parse(&read(base().join(".usage.json"))).unwrap_or(obj! {}) }
fn used(n: &str, k: &str) { let _g = lock("usage"); let mut u = usage(); let e = u.sub(n); let c = e.i(k) + 1; e.set(k, c).set("last", now()); if !e.has("made") { e.set("made", now()); } let _ = put(base().join(".usage.json"), &u.dump()); }
pub fn mark(n: &str, k: &str, v: bool) -> Result<(), String> { get(n)?; let _g = lock("usage"); let mut u = usage(); u.sub(n).set(k, v); put(base().join(".usage.json"), &u.dump()) }

/// Công cụ skill_manage: tạo, sửa, xoá, thêm tệp phụ.
pub fn manage(op: &V) -> Result<String, String> {
    let (n, a) = (op.s("name"), op.s("action"));
    if !good(n) { return Err("name: a-z, 0-9, - and _, at most 64".into()) }
    let check = |t: &str| -> Result<(), String> { let (_, d) = front(t); if d.is_empty() { return Err("SKILL.md needs YAML frontmatter with name and description".into()) } if t.len() > 100_000 { return Err("Too long; move depth into references/".into()) } Ok(()) };
    if a != "create" && usage().at(n).b("locked") { return Err("The user locked this skill. Do not retry; put the suggestion in your answer".into()) }
    match a {
        "create" => {
            if get(n).is_ok() { return Err("It already exists; view it and patch it".into()) }
            check(op.s("content"))?;
            let g = op.s("category");
            if !g.is_empty() && !good(g) { return Err("category: a-z, 0-9, -".into()) }
            put(if g.is_empty() { base() } else { base().join(g) }.join(n).join("SKILL.md"), op.s("content"))?;
            used(n, "edits");
            return Ok(format!("Created {n}"));
        }
        "patch" | "edit" => {
            let s = get(n)?;
            let p = if op.s("file_path").is_empty() || op.s("file_path") == "SKILL.md" { s.dir.join("SKILL.md") } else { inner(&s, op.s("file_path"))? };
            if !seen(&p, false) { return Err("Call skill_view on this file first, then base the change on what it returns".into()) }
            let main = p.ends_with("SKILL.md");
            let t = read(p.clone()).replace("\r\n", "\n");
            let new = if op.has("content") { op.s("content").to_string() } else {
                let k = if op.s("old_string").is_empty() { 0 } else { t.matches(op.s("old_string")).count() };
                if k == 0 { return Err("old_string was not found".into()) }
                if k > 1 && !op.b("replace_all") { return Err(format!("old_string occurs {k} times; add surrounding text")) }
                t.replace(op.s("old_string"), op.s("new_string"))
            };
            if main { check(&new)? }
            put(p, &new)?;
        }
        "write_file" => { let s = get(n)?; let p = inner(&s, op.s("file_path"))?; if p.exists() && !seen(&p, false) { return Err("This file exists; view it first".into()) } put(p, op.s("file_content"))? }
        "remove_file" => { let s = get(n)?; let p = inner(&s, op.s("file_path"))?; if !seen(&p, false) { return Err("View this file first".into()) } fs::remove_file(p).map_err(|e| e.to_string())? }
        "delete" => { archive(n)?; return Ok(format!("Moved {n} to .archive (can be restored)")) }
        _ => return Err(format!("Unknown action '{a}'")),
    }
    used(n, "edits");
    Ok(format!("Updated {n}"))
}
/// Không xoá hẳn: chuyển vào .archive để lấy lại được.
pub fn archive(n: &str) -> Result<(), String> {
    let s = get(n)?;
    let to = base().join(".archive");
    fs::create_dir_all(&to).map_err(|e| e.to_string())?;
    if to.join(n).exists() { fs::rename(to.join(n), to.join(format!("{n}-{}", now()))).map_err(|e| e.to_string())? }
    fs::rename(&s.dir, to.join(n)).map_err(|e| e.to_string())
}
pub fn archived() -> Vec<String> { dirs(&base().join(".archive")) }
pub fn restore(n: &str) -> Result<(), String> { if !good(n) || !archived().iter().any(|x| x == n) { return Err(format!("Không có '{n}' trong kho lưu")) } if get(n).is_ok() { return Err("Đang có kỹ năng cùng tên".into()) } fs::rename(base().join(".archive").join(n), base().join(n)).map_err(|e| e.to_string()) }
/// Cất kỹ năng lâu không dùng. Kỹ năng được ghim hoặc lịch đang dùng thì để yên.
pub fn tidy_old() -> Vec<String> {
    let (u, days) = (usage(), config().i("archive_days").max(7));
    let jobs = crate::cron::jobs();
    let mut o = vec![];
    for s in all() {
        let m = u.at(&s.name);
        let last = m.i("last").max(s.dir.join("SKILL.md").metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64));
        // Chỉ đụng kỹ năng bot tự viết (có ghi lần sửa), không đụng kỹ năng người dùng cài.
        if m.i("edits") == 0 || m.b("pinned") || m.b("locked") || jobs.iter().any(|j| j.get("skills").list().iter().any(|x| x.str() == s.name)) { continue }
        if now() - last > days * 86_400_000 && archive(&s.name).is_ok() { o.push(s.name) }
    }
    o
}

fn api(u: &str) -> Result<String, String> {
    let mut r = net::send("GET", u, &[("User-Agent", "hermes".into()), ("Accept", "application/vnd.github+json".into())], b"", 30_000, &net::Abort::default())?;
    if r.status != 200 { return Err(format!("GitHub trả lời {} cho {u}", r.status)) }
    Ok(r.text(20 << 20))
}
const HUB: &str = "NousResearch/hermes-agent";
/// Các kỹ năng tải được từ một kho GitHub (mặc định là kho của Hermes): đường dẫn thư mục.
pub fn hub(repo: &str) -> Result<Vec<String>, String> {
    let v = parse(&api(&format!("https://api.github.com/repos/{}/git/trees/HEAD?recursive=1", if repo.is_empty() { HUB } else { repo }))?).ok_or("GitHub trả lời lạ")?;
    Ok(v.get("tree").list().iter().filter_map(|t| t.s("path").strip_suffix("/SKILL.md").map(String::from)).collect())
}
/// Cài từ `chủ/kho/đường/dẫn`, hoặc chỉ tên kỹ năng trong kho của Hermes. Trả về cả nội dung để người dùng xem.
pub fn install(what: &str) -> Result<String, String> {
    let p: Vec<&str> = what.trim_start_matches("https://github.com/").trim_matches('/').split('/').collect();
    let (repo, path) = if p.len() >= 3 { (p[..2].join("/"), p[2..].join("/").replace("tree/main/", "")) } else {
        let l = hub("")?;
        (HUB.to_string(), l.into_iter().find(|x| x.rsplit('/').next() == Some(what)).ok_or_else(|| format!("Không thấy kỹ năng '{what}'"))?)
    };
    let name = path.rsplit('/').next().unwrap_or("").to_lowercase();
    if !good(&name) || path.contains("..") { return Err("Tên kỹ năng không hợp lệ".into()) }
    if get(&name).is_ok() { return Err("Đã có kỹ năng này".into()) }
    let v = parse(&api(&format!("https://api.github.com/repos/{repo}/git/trees/HEAD?recursive=1"))?).ok_or("GitHub trả lời lạ")?;
    let list: Vec<&V> = v.get("tree").list().iter().filter(|t| t.s("type") == "blob" && t.s("path").starts_with(&format!("{path}/"))).take(60).collect();
    if list.is_empty() { return Err("Thư mục này không có kỹ năng".into()) }
    let mut got = vec![];
    for t in list {
        let rel = &t.s("path")[path.len() + 1..];
        if rel.split('/').any(|x| x.is_empty() || x.starts_with('.') || x.contains([':', '\\'])) || t.i("size") > 2 << 20 { continue }
        let mut r = net::send("GET", &format!("https://raw.githubusercontent.com/{repo}/HEAD/{}", t.s("path").replace(' ', "%20")), &[("User-Agent", "hermes".into())], b"", 30_000, &net::Abort::default())?;
        if r.status != 200 { return Err(format!("Không tải được {rel}")) }
        got.push((rel.to_string(), r.bytes(2 << 20)));
    }
    if !got.iter().any(|g| g.0 == "SKILL.md") { return Err("Thiếu SKILL.md".into()) }
    for (rel, b) in &got { let f = base().join(&name).join(rel); fs::create_dir_all(f.parent().unwrap()).and_then(|_| fs::write(f, b)).map_err(|e| e.to_string())? }
    Ok(name)
}

#[cfg(test)]
mod tests { use super::*;
    #[test] fn life() {
        crate::store::tests::data();
        let m = |v: V| manage(&v);
        assert!(m(obj! { "action" => "create", "name" => "a", "content" => "x" }).is_err());
        m(obj! { "action" => "create", "name" => "dat-lich", "category" => "work", "content" => "---\nname: dat-lich\ndescription: >\n  Cách đặt\n  lịch\n---\nBước 1" }).unwrap();
        assert_eq!(get("dat-lich").unwrap().about, "Cách đặt lịch");
        let fix = obj! { "action" => "patch", "name" => "dat-lich", "old_string" => "Bước 1", "new_string" => "Bước một" };
        assert!(manage(&fix).unwrap_err().contains("skill_view"));
        view("dat-lich", "").unwrap();
        manage(&fix).unwrap();
        m(obj! { "action" => "write_file", "name" => "dat-lich", "file_path" => "references/x.md", "file_content" => "sâu" }).unwrap();
        assert!(m(obj! { "action" => "write_file", "name" => "dat-lich", "file_path" => "references/../../x", "file_content" => "" }).is_err());
        assert!(view("dat-lich", "").unwrap().contains("references/x.md") && view("dat-lich", "references/x.md").unwrap() == "sâu");
        mark("dat-lich", "locked", true).unwrap(); assert!(manage(&fix).is_err()); mark("dat-lich", "locked", false).unwrap();
        m(obj! { "action" => "delete", "name" => "dat-lich" }).unwrap();
        assert!(get("dat-lich").is_err()); restore("dat-lich").unwrap(); assert!(get("dat-lich").is_ok());
    }
}
