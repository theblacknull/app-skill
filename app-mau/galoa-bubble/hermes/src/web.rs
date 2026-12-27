//! Tìm và đọc trang web, không cần khoá.
use crate::{net, util::*};
use std::net::{IpAddr, ToSocketAddrs};

/// Tìm trên web: (tên, địa chỉ, tóm tắt). Bing trước, DuckDuckGo dự phòng.
pub fn search(q: &str, n: usize) -> Result<Vec<(String, String, String)>, String> {
    let enc: String = q.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    let get = |u: &str| net::send("GET", u, &[("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/143.0 Safari/537.36".into()), ("Accept-Language", "vi,en;q=0.8".into())], b"", 20_000, &net::Abort::default()).map(|mut r| (r.status, r.text(2 << 20)));
    let mut o = vec![];
    if let Ok((200, t)) = get(&format!("https://www.bing.com/search?format=rss&q={enc}")) {
        for i in t.split("<item>").skip(1) { let f = |k: &str| i.split_once(&format!("<{k}>")).and_then(|x| x.1.split_once(&format!("</{k}>"))).map_or(String::new(), |x| strip(&tidy(x.0)).replace('\n', " ")); o.push((f("title"), f("link"), f("description"))) }
    }
    if o.is_empty() {
        let (_, t) = get(&format!("https://html.duckduckgo.com/html/?q={enc}"))?;
        for i in t.split("class=\"result__a\"").skip(1) {
            let link = i.split_once("href=\"").and_then(|x| x.1.split_once('"')).map_or("", |x| x.0);
            let link = link.split_once("uddg=").map_or(link.to_string(), |x| unpercent(x.1.split('&').next().unwrap_or("")));
            let title = i.split_once('>').and_then(|x| x.1.split_once("</a>")).map_or("", |x| x.0);
            let text = i.split_once("result__snippet").and_then(|x| x.1.split_once('>')).and_then(|x| x.1.split_once("</a>")).map_or("", |x| x.0);
            o.push((strip(title), link, strip(text)));
        }
    }
    o.retain(|x| x.1.starts_with("http"));
    o.truncate(n);
    if o.is_empty() { Err("The search engines returned nothing; try other words or open a page directly".into()) } else { Ok(o) }
}
fn unpercent(s: &str) -> String {
    let (b, mut o, mut i) = (s.as_bytes(), vec![], 0);
    while i < b.len() { match (b[i], b.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok())) { (b'%', Some(h)) => { o.push(h); i += 3 } (c, _) => { o.push(c); i += 1 } } }
    String::from_utf8_lossy(&o).into_owned()
}
pub fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => !(v.is_loopback() || v.is_private() || v.is_link_local() || v.is_unspecified() || v.is_multicast() || v.is_broadcast() || v.octets()[0] == 100 && v.octets()[1] & 0xc0 == 64 || v.octets()[0] == 0),
        IpAddr::V6(v) => v.to_ipv4_mapped().map_or(!(v.is_loopback() || v.is_unspecified() || v.is_multicast() || v.segments()[0] & 0xfe00 == 0xfc00 || v.segments()[0] & 0xffc0 == 0xfe80), |m| public(IpAddr::V4(m))),
    }
}
pub fn fetch(u: &str) -> Result<String, String> {
    let (status, ty, b) = load(u, 3 << 20)?;
    let t = String::from_utf8_lossy(&b).into_owned();
    let t = if ty.contains("html") { strip(&t) } else if t.contains('\0') { return Err(format!("Not text ({ty})")) } else { t };
    let t = format!("{}{}", cut(&t, 40_000), if t.len() > 40_000 { "\n[cut]" } else { "" });
    if status < 400 { Ok(t) } else { Err(format!("HTTP {status}\n{}", cut(&t, 2000))) }
}
pub fn bytes(u: &str, max: usize) -> Result<Vec<u8>, String> { let (s, _, b) = load(u, max)?; if s < 400 { Ok(b) } else { Err(format!("HTTP {s}")) } }
fn load(u: &str, max: usize) -> Result<(u32, String, Vec<u8>), String> {
    let mut u = u.to_string();
    for _ in 0..6 {
        let p = net::url(&u).ok_or("Only http(s) addresses")?;
        // Không cho bot dùng công cụ này để dò mạng nội bộ.
        let ips: Vec<_> = (p.host.trim_matches(['[', ']']), p.port).to_socket_addrs().map_err(|_| "Host not found")?.collect();
        if ips.is_empty() || !ips.iter().all(|a| public(a.ip())) { return Err("That address is on this computer or the local network".into()) }
        let mut r = net::send("GET", &u, &[("User-Agent", "Mozilla/5.0 (compatible; Hermes)".into()), ("Accept", "text/html,text/plain,application/json,*/*;q=0.5".into())], b"", 30_000, &net::Abort::default())?;
        if matches!(r.status, 301 | 302 | 303 | 307 | 308) {
            let l = r.header("Location");
            u = if l.starts_with("http") { l } else { format!("{}://{}:{}{}{l}", if p.https { "https" } else { "http" }, p.host, p.port, if l.starts_with('/') { "" } else { "/" }) };
            continue;
        }
        let ty = r.header("Content-Type");
        return Ok((r.status, ty, r.bytes(max)));
    }
    Err("Too many redirects".into())
}
/// HTML thành chữ thuần.
pub fn strip(h: &str) -> String {
    let (mut o, mut i) = (String::new(), 0);
    let low = h.to_ascii_lowercase();
    while let Some(a) = h[i..].find('<') {
        o += &h[i..i + a];
        i += a;
        let skip = ["script", "style", "noscript", "svg", "head"].iter().find(|t| low[i + 1..].starts_with(**t) && !low.as_bytes().get(i + 1 + t.len()).is_some_and(|c| c.is_ascii_alphanumeric()));
        if let Some(t) = skip { match low[i..].find(&format!("</{t}")) { Some(e) => i += e, None => return tidy(&o) } }
        else if ["p", "/p", "br", "div", "/div", "li", "h1", "h2", "h3", "tr", "/tr", "/h"].iter().any(|t| low[i + 1..].starts_with(t)) { o.push('\n') }
        match h[i..].find('>') { Some(e) => i += e + 1, None => return tidy(&o) }
    }
    o += &h[i..];
    tidy(&o)
}
pub fn tidy(s: &str) -> String {
    let s = [("&nbsp;", " "), ("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&amp;", "&")].iter().fold(s.to_string(), |s, (a, b)| s.replace(a, b));
    s.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests { use super::*;
    #[test] fn local_is_closed() {
        for u in ["http://127.0.0.1/", "http://localhost:1/", "http://192.168.1.1/", "http://[::1]/", "file:///c:/x"] { assert!(fetch(u).is_err(), "{u}") }
        assert_eq!(strip("<head><title>x</title></head><p>A &amp; B</p><script>1<2</script><p>C"), "A & B\nC");
        assert_eq!(unpercent("a%20%C4%91%z"), "a đ%z");
    }
}
