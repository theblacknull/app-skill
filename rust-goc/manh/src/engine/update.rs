//! Tự cập nhật từ GitHub Releases. Kho lấy từ dòng `repository` trong Cargo.toml.
//! Lúc mở app gọi `ready()` trước khi hiện cửa sổ; sau đó gọi `fetch()` ở luồng phụ. Người dùng bấm cập nhật ngay thì gọi `ready()` lần nữa.
use crate::{engine::{json::parse, net, store}, win::*};
use std::{fs, path::PathBuf, process::Command};

const HERE: &str = env!("CARGO_PKG_VERSION");
const MOST: usize = 200 << 20;
pub struct New { pub version: String, url: String, sha: String }

fn numbers(v: &str) -> Option<[u32; 3]> { let mut o = [0; 3]; let v = v.trim_start_matches('v'); if v.split('.').count() > 3 { return None } for (i, x) in v.split('.').enumerate() { o[i] = x.parse().ok()? } Some(o) }
fn newer(a: &str, b: &str) -> bool { matches!((numbers(a), numbers(b)), (Some(a), Some(b)) if a > b) }
fn sha(b: &[u8]) -> String { let mut o = [0u8; 32]; let ok = unsafe { BCryptHash(0x41, std::ptr::null(), 0, b.as_ptr(), b.len() as u32, o.as_mut_ptr(), 32) } == 0; if ok { o.iter().map(|x| format!("{x:02x}")).collect() } else { String::new() } }
fn trusted(u: &str) -> bool { net::url(u).is_some_and(|u| u.https && u.port == 443 && (matches!(&*u.host, "github.com" | "api.github.com") || u.host.ends_with(".githubusercontent.com"))) }
/// Tải về bộ nhớ, tự theo chuyển hướng nhưng chỉ trong GitHub và chỉ qua https.
fn get(u: &str, most: usize) -> Result<Vec<u8>, String> {
    let mut u = u.to_string();
    for _ in 0..5 {
        if !trusted(&u) { return Err("Địa chỉ tải không phải của GitHub".into()) }
        let mut r = net::send("GET", &u, &[], &[], 60_000, &Default::default())?;
        match r.status { 200 => return Ok(r.bytes(most)), 301 | 302 | 303 | 307 | 308 => u = r.header("Location"), s => return Err(format!("GitHub trả lời {s}")) }
    }
    Err("Chuyển hướng quá nhiều lần".into())
}
/// Bản phát hành mới nhất trong kho `repo` ("tên/kho"), lấy tệp có đuôi `end`. None nếu tệp thiếu mã kiểm tra.
fn latest(repo: &str, end: &str) -> Result<Option<New>, String> {
    let v = parse(&String::from_utf8_lossy(&get(&format!("https://api.github.com/repos/{repo}/releases/latest"), 4 << 20)?)).ok_or("GitHub trả lời sai dạng")?;
    Ok(v.get("assets").list().iter().find(|a| a.s("name").ends_with(end)).and_then(|a| Some(New { version: v.s("tag_name").trim_start_matches('v').into(), url: a.s("browser_download_url").into(), sha: a.s("digest").strip_prefix("sha256:")?.to_lowercase() })))
}
fn load(n: &New) -> Result<Vec<u8>, String> { let b = get(&n.url, MOST)?; if n.sha.len() == 64 && sha(&b) == n.sha { Ok(b) } else { Err("Tệp tải về bị hỏng".into()) } }
fn dir() -> PathBuf { store::dir().join("update") }

/// Tìm bản mới và tải sẵn. Trả về số phiên bản nếu đã sẵn sàng cài.
pub fn fetch() -> Result<Option<String>, String> {
    let repo = env!("CARGO_PKG_REPOSITORY").trim_start_matches("https://github.com/").trim_matches('/');
    if repo.is_empty() { return Ok(None) }
    let Some(n) = latest(repo, "-Setup.exe")?.filter(|n| newer(&n.version, HERE)) else { return Ok(None) };
    let (exe, info) = (dir().join("Setup.exe"), store::load("update/info.json"));
    if !(info.s("sha") == n.sha && fs::read(&exe).is_ok_and(|b| sha(&b) == n.sha)) {
        store::put(&exe, &load(&n)?).map_err(|e| e.to_string())?;
        store::save("update/info.json", &crate::obj! { "version" => &n.version, "sha" => &n.sha }).map_err(|e| e.to_string())?;
    }
    Ok(Some(n.version))
}
/// Có bản đã tải sẵn thì chạy nó và trả về true: app phải thoát ngay, bộ cài lo phần còn lại.
pub fn ready() -> bool {
    let (exe, info) = (dir().join("Setup.exe"), store::load("update/info.json"));
    // Bỏ giấy ghi trước khi chạy: cài hỏng thì lần sau mở bản cũ như thường, không lặp mãi.
    let _ = fs::remove_file(dir().join("info.json"));
    if newer(info.s("version"), HERE) && fs::read(&exe).is_ok_and(|b| sha(&b) == info.s("sha")) { return Command::new(&exe).spawn().is_ok() }
    let _ = fs::remove_dir_all(dir());
    false
}
#[cfg(test)]
mod tests { use super::*;
    #[test] fn knows_newer() { assert!(newer("v0.10.0", "0.9.9") && newer("1.0", "0.9") && !newer("0.9.9", "0.9.9") && !newer("0.1.0", "0.2.0") && !newer("abc", "0.1.0") && !newer("1.2.3.4", "0.1.0")) }
    #[test] fn only_github() { for (u, ok) in [("https://github.com/a/b", true), ("https://objects.githubusercontent.com/x", true), ("http://github.com/a", false), ("https://github.com.evil.vn/", false), ("https://evilgithubusercontent.com/", false)] { assert_eq!(trusted(u), ok, "{u}") } }
    #[test] fn hashes() { assert_eq!(sha(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad") }
    /// Cần mạng: đọc bản phát hành thật, theo chuyển hướng, so mã kiểm tra.
    #[test] #[ignore] fn reads_github() { let mut n = latest("jqlang/jq", "sha256sum.txt").unwrap().unwrap(); assert!(numbers(&n.version).is_some() || !n.version.is_empty()); assert!(!load(&n).unwrap().is_empty()); n.sha = "0".repeat(64); assert!(load(&n).is_err()) }
}
