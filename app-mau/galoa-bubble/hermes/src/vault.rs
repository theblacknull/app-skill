//! Tài khoản đăng nhập web do người dùng tự cất. Mật khẩu khoá bằng kho khoá của máy, chỉ được gõ thẳng vào trang; model không bao giờ thấy.
use crate::{json::{parse, V}, net, store::*, util::*};
use std::path::PathBuf;

fn file() -> PathBuf { home().join("vault.json") }
pub fn all() -> Vec<V> { parse(&read(file())).unwrap_or_default().list().to_vec() }
/// Tên máy chủ của trang, kèm cổng nếu không phải cổng thường. Chỉ nhận https hoặc chính máy này.
pub fn host(u: &str) -> Result<String, String> {
    let u = net::url(&if u.contains("://") { u.trim().to_string() } else { format!("https://{}", u.trim()) }).ok_or("Not a web address")?;
    if !u.https && !net::loopback(&u.host) { return Err("This page is not https; a password must not be sent to it".into()) }
    let h = u.host.to_lowercase();
    Ok(if u.port == if u.https { 443 } else { 80 } { h } else { format!("{h}:{}", u.port) })
}
/// Đúng máy chủ đã lưu, chỉ bỏ qua "www.".
pub fn fits(v: &V, h: &str) -> bool { let w = |s: &str| s.strip_prefix("www.").unwrap_or(s).to_string(); w(v.s("host")) == w(h) }
pub fn find(id: &str) -> Option<V> { all().into_iter().find(|v| v.s("id") == id) }
pub fn label(id: &str) -> String { find(id).map_or("(không có)".into(), |v| format!("{} · {}", v.s("host"), v.s("user"))) }
pub fn secret(v: &V) -> Option<String> { seal(v.s("pass"), true) }
fn add(l: &mut Vec<V>, site: &str, user: &str, pass: &str) -> Result<(), String> {
    let h = host(site)?;
    if pass.is_empty() { return Err("Mật khẩu trống".into()) }
    l.retain(|v| v.s("host") != h || v.s("user") != user);
    l.push(obj! { "id" => format!("acc_{}", hex(&random::<4>())), "host" => h, "user" => user, "pass" => seal(pass, false).ok_or("Không mã hoá được")? });
    Ok(())
}
fn save(l: Vec<V>) -> Result<(), String> { put(file(), &V::Arr(l).dump()) }
pub fn listing() -> String { let l = all(); if l.is_empty() { "Chưa có tài khoản nào.".into() } else { l.iter().map(|v| format!("  {} · {} · {}", v.s("id"), v.s("host"), v.s("user"))).collect::<Vec<_>>().join("\n") } }
pub fn remove(id: &str) -> Result<String, String> { let mut l = all(); let n = l.len(); l.retain(|v| v.s("id") != id); if l.len() == n { return Err("Không có mã đó".into()) } save(l)?; Ok("Đã xoá.".into()) }
pub fn manage(a: &[&str]) -> Result<String, String> {
    match a.first().copied().unwrap_or("") {
        "add" => {
            let line = |p: &str| { use std::io::Write; print!("{p}"); let _ = std::io::stdout().flush(); let mut s = String::new(); let _ = std::io::stdin().read_line(&mut s); s.trim().to_string() };
            let site = a.get(1).map_or_else(|| line("Trang đăng nhập (ví dụ github.com): "), |s| s.to_string());
            let h = host(&site)?;
            let user = line("Tên đăng nhập: ");
            let pass = hidden("Mật khẩu (không hiện khi gõ): ");
            let mut l = all();
            add(&mut l, &site, &user, &pass)?;
            save(l)?;
            Ok(format!("Đã cất cho {h}. Hermes hỏi bạn mỗi khi muốn dùng."))
        }
        "import" => {
            let f = a.get(1).ok_or("Cho tên tệp .csv xuất từ Edge, Chrome hoặc Firefox")?;
            let rows = csv(&std::fs::read_to_string(f).map_err(|e| e.to_string())?);
            let at = |k: &str| rows.first().and_then(|r| r.iter().position(|c| c.trim().eq_ignore_ascii_case(k)));
            let (u, n, p) = (at("url").ok_or("Tệp không có cột url")?, at("username").ok_or("Tệp không có cột username")?, at("password").ok_or("Tệp không có cột password")?);
            let mut l = all();
            let ok = rows[1..].iter().filter(|r| r.len() > u.max(n).max(p) && add(&mut l, &r[u], &r[n], &r[p]).is_ok()).count();
            save(l)?;
            Ok(format!("Đã cất {ok} tài khoản, bỏ qua {}. Hãy xoá tệp {f}: mật khẩu trong đó không được khoá.", rows.len() - 1 - ok))
        }
        "remove" => remove(a.get(1).unwrap_or(&"")),
        _ => Ok(listing() + "\nThêm: hermes vault add trang · Nhập từ trình duyệt: hermes vault import tệp.csv · Xoá: hermes vault remove mã"),
    }
}
fn csv(t: &str) -> Vec<Vec<String>> {
    let (mut o, mut r, mut c, mut quoted) = (vec![], vec![], String::new(), false);
    let mut i = t.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(x) = i.next() {
        match x {
            '"' if quoted && i.peek() == Some(&'"') => { i.next(); c.push('"') }
            '"' => quoted = !quoted,
            ',' if !quoted => r.push(std::mem::take(&mut c)),
            '\r' if !quoted => {}
            '\n' if !quoted => { r.push(std::mem::take(&mut c)); o.push(std::mem::take(&mut r)) }
            x => c.push(x),
        }
    }
    if !c.is_empty() || !r.is_empty() { r.push(c); o.push(r) }
    o
}
#[cfg(test)]
mod tests { use super::*;
    #[test] fn keeps_secret() {
        crate::store::tests::data();
        let f = std::env::temp_dir().join(format!("hermes-{}.csv", uuid()));
        std::fs::write(&f, "name,url,username,password,note\r\nA,https://www.a.vn/login,toi,\"x\"\"y,z\",\r\nB,http://b.vn/,toi,p,\r\n").unwrap();
        assert!(manage(&["import", &f.display().to_string()]).unwrap().contains("Đã cất 1 tài khoản, bỏ qua 1"));
        std::fs::remove_file(f).unwrap();
        let v = all().into_iter().find(|v| v.s("host") == "www.a.vn").unwrap();
        assert!(secret(&v).unwrap() == "x\"y,z" && !read(file()).contains("y,z") && !listing().contains("y,z"));
        assert!(fits(&v, "a.vn") && !fits(&v, "x.a.vn") && !fits(&v, "a.vn.evil.com") && !fits(&v, "a.vn:8443"));
        assert!(host("http://a.vn").is_err() && host("http://localhost:81/x").unwrap() == "localhost:81" && host("https://A.vn/x").unwrap() == "a.vn");
        remove(v.s("id")).unwrap();
    }
}
