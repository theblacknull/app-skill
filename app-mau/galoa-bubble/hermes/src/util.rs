use crate::os;
use std::{fs, path::Path, time::{SystemTime, UNIX_EPOCH}};

pub fn now() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64) }
pub fn random<const N: usize>() -> [u8; N] { let mut b = [0; N]; os::random(&mut b); b }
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
/// Khoá chữ bí mật bằng kho khoá của máy: chỉ đúng tài khoản này mở được.
pub fn seal(s: &str, open: bool) -> Option<String> { if open { String::from_utf8(os::crypt(&mut unb64(s), true)?).ok() } else { Some(b64(&os::crypt(&mut s.as_bytes().to_vec(), false)?)) } }
/// Đọc một dòng mà không hiện chữ đang gõ.
pub fn hidden(ask: &str) -> String {
    use std::io::Write;
    print!("{ask}");
    let _ = std::io::stdout().flush();
    let mut s = String::new();
    let hid = os::echo(false);
    let _ = std::io::stdin().read_line(&mut s);
    if hid { os::echo(true); println!() }
    s.trim_end_matches(['\r', '\n']).into()
}
/// Ghi nguyên tử: mất điện giữa chừng vẫn còn bản cũ.
pub fn save(p: &Path, d: &str) -> std::io::Result<()> { let t = p.with_extension("tmp"); fs::write(&t, d)?; fs::rename(t, p) }
pub fn clip(s: &str, n: usize) -> String { if s.chars().count() <= n { s.into() } else { s.chars().take(n).chain("…".chars()).collect() } }
/// Cắt theo byte nhưng không cắt giữa ký tự.
pub fn cut(s: &str, mut n: usize) -> &str { if n >= s.len() { return s } while !s.is_char_boundary(n) { n -= 1 } &s[..n] }
/// Chữ từ chương trình dòng lệnh: UTF-8 nếu được, không thì theo bảng mã của máy.
pub fn console_text(b: &[u8]) -> String { std::str::from_utf8(b).map_or_else(|_| os::console_text(b), Into::into) }

/// Ngày giờ trên lịch. `dow` là thứ, 0 là Chủ nhật.
#[derive(Clone, Copy, Default, Debug)] pub struct Time { pub y: u16, pub mo: u16, pub dow: u16, pub d: u16, pub h: u16, pub mi: u16, pub s: u16, pub ms: u16 }
const DAY: i64 = 86_400_000;
/// Mốc thời gian (mili giây từ 1970) thành ngày giờ, theo giờ máy hoặc giờ UTC.
pub fn systime(ms: i64, local: bool) -> Time {
    let ms = if local { ms + os::offset(ms) } else { ms };
    let (days, t) = (ms.div_euclid(DAY), ms.rem_euclid(DAY));
    // Lịch 400 năm, bắt đầu từ 1/3 để ngày nhuận nằm cuối năm.
    let z = days + 719_468;
    let (era, e) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (e - e / 1460 + e / 36_524 - e / 146_096) / 365;
    let doy = e - (365 * yoe + yoe / 4 - yoe / 100);
    let k = (5 * doy + 2) / 153;
    let mo = if k < 10 { k + 3 } else { k - 9 };
    Time { y: (yoe + era * 400 + (mo <= 2) as i64) as u16, mo: mo as u16, dow: (days + 4).rem_euclid(7) as u16, d: (doy - (153 * k + 2) / 5 + 1) as u16, h: (t / 3_600_000) as u16, mi: (t / 60_000 % 60) as u16, s: (t / 1000 % 60) as u16, ms: (t % 1000) as u16 }
}
pub fn from_utc(l: &Time) -> i64 {
    let (y, m) = (l.y as i64 - (l.mo <= 2) as i64, l.mo as i64);
    let (era, yoe) = (y.div_euclid(400), y.rem_euclid(400));
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + l.d as i64 - 1;
    (era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468) * DAY + l.h as i64 * 3_600_000 + l.mi as i64 * 60_000 + l.s as i64 * 1000 + l.ms as i64
}
pub fn from_local(l: &Time) -> i64 { let t = from_utc(l); t - os::offset(t - os::offset(t)) }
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
    #[test] fn calendar() { for (s, t) in [("1970-01-01 4", 0), ("2000-02-29 2", 951_782_400_000), ("2100-03-01 1", 4_107_542_400_000), ("2026-12-31 4", 1_798_675_200_000)] { let l = systime(t, false); assert_eq!((format!("{:04}-{:02}-{:02} {}", l.y, l.mo, l.d, l.dow), from_utc(&l)), (s.into(), t)) } }
    #[test] fn time() { assert_eq!(from_utc(&systime(1798269198598, false)), 1798269198598); let t = systime(1798269198598, true); assert_eq!(from_local(&t), 1798269198598); }
}
