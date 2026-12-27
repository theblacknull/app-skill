use crate::win::*;
use std::{fs, path::Path, ptr::null_mut, time::{SystemTime, UNIX_EPOCH}};

pub fn now() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64) }
pub fn random<const N: usize>() -> [u8; N] {
    let mut b = [0; N];
    // Không có số ngẫu nhiên an toàn thì dừng hẳn, không dùng tạm nguồn yếu.
    assert!(unsafe { BCryptGenRandom(null_mut(), b.as_mut_ptr(), N as u32, 2) } == 0);
    b
}
pub fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
pub fn uuid() -> String {
    let mut b = random::<16>();
    b[6] = b[6] & 15 | 64;
    b[8] = b[8] & 63 | 128;
    let h = hex(&b);
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}
const B64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
pub fn b64(d: &[u8]) -> String {
    let mut s = String::with_capacity(d.len() * 4 / 3 + 4);
    for c in d.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 { s.push(if i <= c.len() { B64[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }) }
    }
    s
}
pub fn unb64(s: &str) -> Vec<u8> {
    let (mut o, mut acc, mut n) = (vec![], 0u32, 0);
    for c in s.bytes().filter_map(|c| B64.iter().position(|x| *x == c)) {
        acc = acc << 6 | c as u32;
        n += 6;
        if n >= 8 { n -= 8; o.push((acc >> n) as u8) }
    }
    o
}
/// Mã hoá khoá API bằng DPAPI: chỉ đúng tài khoản Windows này giải được.
pub fn seal(s: &str, open: bool) -> Option<String> {
    unsafe {
        let mut d = if open { unb64(s) } else { s.as_bytes().to_vec() };
        let (i, mut o) = (BLOB { len: d.len() as u32, p: d.as_mut_ptr() }, BLOB { len: 0, p: null_mut() });
        let z = null_mut();
        let ok = if open { CryptUnprotectData(&i, z, z, z, z, 1, &mut o) } else { CryptProtectData(&i, std::ptr::null(), z, z, z, 1, &mut o) };
        if ok == 0 { return None }
        let r = std::slice::from_raw_parts(o.p, o.len as usize).to_vec();
        LocalFree(o.p as H);
        if open { String::from_utf8(r).ok() } else { Some(b64(&r)) }
    }
}
/// Đọc một dòng mà không hiện chữ đang gõ.
pub fn hidden(ask: &str) -> String {
    use std::io::Write;
    print!("{ask}");
    let _ = std::io::stdout().flush();
    let (mut m, mut s) = (0u32, String::new());
    unsafe {
        let h = GetStdHandle(-10i32 as u32);
        let on = GetConsoleMode(h, &mut m) != 0;
        if on { SetConsoleMode(h, m & !4); }
        let _ = std::io::stdin().read_line(&mut s);
        if on { SetConsoleMode(h, m); println!() }
    }
    s.trim_end_matches(['\r', '\n']).into()
}
/// Ghi nguyên tử: mất điện giữa chừng vẫn còn bản cũ.
pub fn save(p: &Path, d: &str) -> std::io::Result<()> { let t = p.with_extension("tmp"); fs::write(&t, d)?; fs::rename(t, p) }
pub fn clip(s: &str, n: usize) -> String { if s.chars().count() <= n { s.into() } else { s.chars().take(n).chain("…".chars()).collect() } }
/// Cắt theo byte nhưng không cắt giữa ký tự.
pub fn cut(s: &str, mut n: usize) -> &str { if n >= s.len() { return s } while !s.is_char_boundary(n) { n -= 1 } &s[..n] }
/// Chữ từ chương trình dòng lệnh: UTF-8 nếu được, không thì bảng mã OEM của máy.
pub fn console_text(b: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(b) { return s.into() }
    unsafe {
        let cp = GetOEMCP();
        let n = MultiByteToWideChar(cp, 0, b.as_ptr(), b.len() as i32, null_mut(), 0);
        let mut w = vec![0u16; n.max(0) as usize];
        MultiByteToWideChar(cp, 0, b.as_ptr(), b.len() as i32, w.as_mut_ptr(), n);
        String::from_utf16_lossy(&w)
    }
}

const EPOCH: i64 = 116_444_736_000_000_000;
pub fn systime(ms: i64, local: bool) -> SYSTEMTIME {
    unsafe {
        let (f, mut u, mut l) = ((ms * 10_000 + EPOCH) as u64, SYSTEMTIME::default(), SYSTEMTIME::default());
        FileTimeToSystemTime(&f, &mut u);
        if !local { return u }
        SystemTimeToTzSpecificLocalTime(null_mut(), &u, &mut l);
        l
    }
}
pub fn from_local(l: &SYSTEMTIME) -> i64 {
    unsafe {
        let (mut u, mut f) = (SYSTEMTIME::default(), 0u64);
        TzSpecificLocalTimeToSystemTime(null_mut(), l, &mut u);
        SystemTimeToFileTime(&u, &mut f);
        (f as i64 - EPOCH) / 10_000
    }
}
pub fn from_utc(l: &SYSTEMTIME) -> i64 { let mut f = 0u64; unsafe { SystemTimeToFileTime(l, &mut f) }; (f as i64 - EPOCH) / 10_000 }
pub fn local_text(ms: i64) -> String { let t = systime(ms, true); format!("{:04}-{:02}-{:02} {:02}:{:02}", t.y, t.mo, t.d, t.h, t.mi) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn codecs() {
        for s in ["", "a", "ab", "abc", "khoá"] { assert_eq!(unb64(&b64(s.as_bytes())), s.as_bytes()) }
        assert_eq!(b64(b"ab"), "YWI=");
        assert_eq!(seal(&seal("bí mật", false).unwrap(), true).unwrap(), "bí mật");
        assert_eq!(cut("đậm", 2), "đ"); assert_eq!(cut("đậm", 3), "đ");
    }
    #[test] fn time() { assert_eq!(from_utc(&systime(1798269198598, false)), 1798269198598); let t = systime(1798269198598, true); assert_eq!(from_local(&t), 1798269198598); }
}
