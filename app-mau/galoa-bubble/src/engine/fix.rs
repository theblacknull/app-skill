//! Soát lại chữ sau khi nhận giọng: sửa từ hay nghe nhầm, đổi số đọc bằng chữ thành chữ số, thêm dấu hỏi.
//! Từ hay nhầm nằm ở `assets/sua-tu.txt`; người dùng thêm từ riêng vào `%APPDATA%\galoa-bubble\sua-tu.txt`, mỗi dòng một cặp `nghe sai => đúng`.
use std::{collections::HashMap, fs};

/// Cụm nghe sai (chữ thường) thành cụm đúng, và số từ của cụm dài nhất.
pub struct Fix { map: HashMap<String, String>, most: usize }
impl Fix {
    pub fn load() -> Fix {
        let own = super::config::dir().join("sua-tu.txt");
        if !own.exists() { let _ = fs::write(&own, "\u{feff}# Từ micro hay nghe nhầm. Mỗi dòng một cặp, lưu lại rồi bấm micro là có tác dụng. Ví dụ:\r\n# mọi sở cách => mãi xa cách\r\n"); }
        Fix::new(&[include_str!("../../assets/sua-tu.txt"), &fs::read_to_string(own).unwrap_or_default()])
    }
    fn new(files: &[&str]) -> Fix {
        let map: HashMap<String, String> = files.iter().flat_map(|f| f.trim_start_matches('\u{feff}').lines()).filter(|l| !l.trim_start().starts_with('#')).filter_map(|l| l.split_once("=>"))
            .map(|(a, b)| (a.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase(), b.trim().to_string())).filter(|(a, _)| !a.is_empty()).collect();
        Fix { most: map.keys().map(|k| k.split(' ').count()).max().unwrap_or(0), map }
    }
    /// `end`: đã nói xong, nên câu cuối chưa có dấu mà là câu hỏi thì thêm dấu hỏi.
    pub fn run(&self, t: &str, end: bool) -> String {
        let w: Vec<Tok> = t.split_whitespace().map(Tok::new).collect();
        let mut t = numbers(self.words(w)).iter().map(|t| t.all()).collect::<Vec<_>>().join(" ");
        if end && t.ends_with(char::is_alphanumeric) && question(&t.to_lowercase()) { t.push('?') }
        ask(&t)
    }
    /// Ưu tiên cụm dài nhất; dấu câu chỉ được nằm ở cuối cụm.
    fn words(&self, w: Vec<Tok>) -> Vec<Tok> {
        let (mut o, mut i) = (vec![], 0);
        while i < w.len() {
            let hit = (1..=self.most.min(w.len() - i)).rev().find_map(|n| {
                let s = &w[i..i + n];
                if s[..n - 1].iter().any(|t| !t.end.is_empty()) { return None }
                self.map.get(&s.iter().map(|t| &*t.low).collect::<Vec<_>>().join(" ")).map(|to| (n, to))
            });
            let Some((n, to)) = hit else { o.push(w[i].clone()); i += 1; continue };
            let mut new: Vec<Tok> = to.split_whitespace().map(Tok::new).collect();
            // Đầu câu viết hoa thì giữ viết hoa.
            if let Some(f) = new.first_mut() { if w[i].text.starts_with(char::is_uppercase) { f.text = upper(&f.text) } }
            if let Some(l) = new.last_mut() { l.end += &w[i + n - 1].end }
            o.extend(new);
            i += n;
        }
        o
    }
}
/// Một từ và dấu câu dính sau nó.
#[derive(Clone)] struct Tok { text: String, low: String, end: String }
impl Tok {
    fn new(s: &str) -> Tok { let t = s.trim_end_matches([',', '.', '?', '!', ':', ';', '…']); Tok { text: t.into(), low: t.to_lowercase(), end: s[t.len()..].into() } }
    fn all(&self) -> String { format!("{}{}", self.text, self.end) }
}
pub fn upper(t: &str) -> String { let mut c = t.chars(); c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect()) }

fn digit(w: &str) -> Option<u64> { ["không", "một", "hai", "ba", "bốn", "năm", "sáu", "bảy", "tám", "chín"].iter().position(|d| *d == w).map(|d| d as u64).or(match w { "bẩy" => Some(7), _ => None }) }
fn big(w: &str) -> bool { matches!(w, "nghìn" | "ngàn" | "triệu" | "tỷ" | "tỉ") }
/// Số dưới 1000 ở đầu `w`: giá trị, số từ đã đọc, có từ chỉ hàng (mươi, trăm) không.
fn small(w: &[&str]) -> Option<(u64, usize, bool)> {
    let at = |i: usize| w.get(i).copied().unwrap_or("");
    // Chữ số hàng đơn vị sau "mươi", "mười". "năm" thường là năm tháng, chỉ là 5 khi đứng trước nghìn, triệu, phần trăm; "hai mươi ba mươi" là hai số.
    let tail = |i: usize| match at(i) { _ if matches!(at(i + 1), "mươi" | "trăm") => None, "lăm" | "nhăm" => Some(5), "năm" if big(at(i + 1)) || (at(i + 1), at(i + 2)) == ("phần", "trăm") => Some(5), d => digit(d).filter(|d| *d != 0 && *d != 5) };
    let two = |i: usize| -> Option<(u64, usize)> {
        if at(i) == "mười" { return (at(i + 1) != "mươi").then(|| tail(i + 1).map_or((10, 1), |t| (10 + t, 2))) }
        let d = digit(at(i)).filter(|d| *d > 0)?;
        if at(i + 1) == "mươi" { return Some(match at(i + 2) { "mốt" => Some(1), "tư" => Some(4), _ => tail(i + 2) }.map_or((d * 10, 2), |t| (d * 10 + t, 3))) }
        // "hai mốt", "ba lăm" nói tắt.
        match at(i + 1) { "mốt" if d > 1 => Some((d * 10 + 1, 2)), "lăm" => Some((d * 10 + 5, 2)), _ => None }
    };
    if let (Some(h), "trăm") = (digit(at(0)), at(1)) {
        if matches!(at(2), "linh" | "lẻ") { if let Some(d) = digit(at(3)).or((at(3) == "tư").then_some(4)) { return Some((h * 100 + d, 4, true)) } }
        if let Some((v, n)) = two(2) { return Some((h * 100 + v, 2 + n, true)) }
        // "một trăm hai": 102 hay 120 không rõ.
        if digit(at(2)).is_some_and(|d| d != 0 && d != 5) && !matches!(at(3), "trăm" | "mươi") { return None }
        return Some((h * 100, 2, true));
    }
    two(0).map(|(v, n)| (v, n, true)).or_else(|| digit(at(0)).map(|d| (d, 1, false)))
}
/// Số dài nhất ở đầu `w`, đã viết thành chữ số.
fn number(w: &[&str]) -> Option<(String, usize)> {
    let (mut sum, mut i, mut last, mut unit) = (0u64, 0, u64::MAX, false);
    loop {
        let odd = i > 0 && matches!(w.get(i), Some(&("linh" | "lẻ")));
        let Some((v, n, u)) = small(&w[i + odd as usize..]) else { break };
        let j = i + odd as usize + n;
        let size = match w.get(j) { Some(&("nghìn" | "ngàn")) => 1000, Some(&"triệu") => 1_000_000, Some(&("tỷ" | "tỉ")) => 1_000_000_000, _ => 1 };
        // "bảy mươi hai nghìn không trăm sáu mươi tám tỷ".
        if size > last && last == 1000 && v < 1000 { return Some((format!("{} {}", dots(sum + v), w[j]), j + 1)) }
        if size >= last { break }
        // "hai nghìn ba": không rõ là 2003 hay 2300 nên để nguyên cả cụm.
        if size == 1 && i > 0 && !u && !odd { return None }
        (sum, last, unit, i) = (sum + v * size, size, unit || u || size > 1, j + (size > 1) as usize);
        if size == 1 { break }
    }
    if !unit || sum == 0 { return None }
    // Tròn triệu, tròn tỷ thì giữ chữ cho dễ đọc.
    for (k, name) in [(1_000_000_000, "tỷ"), (1_000_000, "triệu")] { if sum >= k && sum % k == 0 { return Some((format!("{} {name}", split(sum / k)), i)) } }
    Some((dots(sum), i))
}
/// Từ 10.000 trở lên thì chấm hàng nghìn.
fn dots(n: u64) -> String { if n < 10_000 { n.to_string() } else { split(n) } }
fn split(n: u64) -> String {
    let s = n.to_string();
    s.char_indices().flat_map(|(i, c)| (i > 0 && (s.len() - i) % 3 == 0).then_some('.').into_iter().chain([c])).collect()
}
/// Năm đọc từng chữ số: "một bảy năm năm", "hai không hai sáu", "một chín bốn lăm".
fn year(w: &[&str]) -> Option<(String, usize)> {
    let (a, b) = (digit(w.first()?)?, digit(w.get(1)?)?);
    if !(a == 1 && b > 4 || a == 2 && b < 2) { return None }
    match small(&w[2..]) { Some((v @ 10..=99, n, true)) => return Some((format!("{a}{b}{v}"), n + 2)), _ => {} }
    Some((format!("{a}{b}{}{}", digit(w.get(2)?)?, digit(w.get(3)?)?), 4))
}
fn numbers(w: Vec<Tok>) -> Vec<Tok> {
    let (mut o, mut i) = (Vec::<Tok>::new(), 0);
    while i < w.len() {
        // Một số không vắt qua dấu câu.
        let n = w[i..].iter().position(|t| !t.end.is_empty()).map_or(w.len() - i, |p| p + 1);
        let low: Vec<&str> = w[i..i + n].iter().map(|t| &*t.low).collect();
        let was = o.last().is_some_and(|t| t.end.is_empty() && t.text.ends_with(|c: char| c.is_ascii_digit()));
        // "hai phẩy năm triệu", "ba phẩy mười bốn", "không phẩy không năm".
        let whole = o.last().filter(|t| t.end.is_empty()).and_then(|t| if was { Some(t.text.clone()) } else { digit(&t.low).map(|d| d.to_string()) });
        if let (Some(a), "phẩy") = (whole, low[0]) {
            let one = low[1..].iter().map_while(|d| digit(d)).map(|d| d.to_string()).collect::<String>();
            let (b, k) = match small(&low[1..]) { Some((v, k, true)) => (v.to_string(), k), _ => (one.clone(), one.len()) };
            if k > 0 { let l = o.last_mut().unwrap(); l.text = format!("{a},{b}"); l.low = l.text.clone(); l.end = w[i + k].end.clone(); i += k + 1; continue }
        }
        // "mấy trăm năm mươi", "bảy tám nghìn", "mười mấy": không rõ là bao nhiêu nên để nguyên.
        let vague = o.last().is_some_and(|t| t.end.is_empty() && matches!(&*t.low, "trăm" | "nghìn" | "ngàn" | "triệu" | "tỷ" | "tỉ" | "mươi" | "chục" | "một" | "hai" | "ba" | "bốn" | "sáu" | "bảy" | "tám" | "chín")) || low.get(1) == Some(&"mấy");
        let after = o.last().is_some_and(|t| t.end.is_empty() && t.low == "năm");
        let (text, n) = if vague { o.push(w[i].clone()); i += 1; continue }
            else if let Some(y) = after.then(|| year(&low)).flatten() { y }
            else if let (Some(d), Some(&["phần", "trăm"])) = (digit(low[0]), low.get(1..3)) { (format!("{d}%"), 3) }
            else if let Some((s, n)) = number(&low) {
                // "năm sáu mươi người" (50, 60 hay năm 60), "một triệu rưỡi": giữ chữ.
                if after && s.len() < 3 || low.get(n) == Some(&"rưỡi") && s.len() > 2 { o.extend_from_slice(&w[i..i + n]); i += n; continue }
                (s, n)
            }
            else if was && low.starts_with(&["phần", "trăm"]) { let l = o.last_mut().unwrap(); l.text.push('%'); l.end = w[i + 1].end.clone(); i += 2; continue }
            else { o.push(w[i].clone()); i += 1; continue };
        o.push(Tok { low: text.clone(), text, end: w[i + n - 1].end.clone() });
        i += n;
    }
    o
}
/// Câu hỏi mà kết bằng dấu chấm thì đổi thành dấu hỏi.
fn ask(t: &str) -> String {
    let mut o = String::with_capacity(t.len() + 4);
    for s in t.split_inclusive(". ") {
        let body = s.trim_end();
        match body.strip_suffix('.') { Some(q) if !q.ends_with('.') && question(&q.to_lowercase()) => { o += q; o.push('?'); o += &s[body.len()..] } _ => o += s }
    }
    o
}
fn question(s: &str) -> bool {
    let s = s.rsplit(['.', '?', '!', ',']).next().unwrap_or(s).trim();
    let has = |k: &str| format!(" {s} ").contains(&format!(" {k} "));
    let ends = |k: &str| s == k || s.ends_with(&format!(" {k}"));
    // "Tôi không biết ... hay không" là câu kể.
    if ["không biết", "chưa biết", "chẳng biết", "không hiểu", "xem", "hỏi", "xác định", "cho biết", "không khác"].iter().any(|k| has(k)) { return false }
    ["à", "hả", "nhỉ", "hở", "thế nào", "ra sao", "bao nhiêu", "bao giờ", "khi nào", "ở đâu", "đi đâu", "là gì", "làm gì", "cái gì", "tại sao", "vì sao", "là ai", "phải không", "đúng không", "được không", "hay không", "hay chưa"].iter().any(|k| ends(k))
        || ends("không") && ["có", "được"].iter().any(|k| has(k)) || ends("chưa") && has("đã")
}

#[cfg(test)]
mod tests { use super::*;
    #[test] fn fixes() {
        let f = Fix::new(&["# x => y\nCon vôi => con voi\nsở cách => xa cách", "vôi và hũ câu cổ=>voi và hươu cao cổ"]);
        for (a, b) in [
            ("Con vôi, quét vôi. Con vôi.", "Con voi, quét vôi. Con voi."), ("Vôi và hũ câu cổ.", "Voi và hươu cao cổ."),
            ("mười lăm người, hai mươi mốt hai mươi", "15 người, 21 20"), ("Năm hai nghìn không trăm hai mươi sáu", "Năm 2026"), ("năm một nghìn chín trăm bảy mươi lăm.", "năm 1975."),
            ("một trăm linh năm phần trăm", "105%"), ("tăng tám phần trăm so", "tăng 8% so"), ("ba mươi phẩy năm độ", "30,5 độ"), ("hai triệu ba trăm nghìn đồng", "2.300.000 đồng"), ("năm mươi triệu", "50 triệu"),
            ("hàng trăm người, một người, ba mẹ, vài chục, năm nay", "hàng trăm người, một người, ba mẹ, vài chục, năm nay"), ("hai nghìn ba", "hai nghìn ba"), ("năm một bảy năm năm", "năm 1755"), ("mấy trăm năm mươi", "mấy trăm năm mươi"),
            ("hai mươi ba mươi người, mười mươi", "20 30 người, mười mươi"), ("hai mươi năm phần trăm, hai mươi năm", "25%, 20 năm"), ("hai phẩy năm triệu, ba phẩy mười bốn, không phẩy không năm", "2,5 triệu, 3,14, 0,05"),
            ("năm một chín bốn lăm, năm hai không hai sáu, năm một chín bảy mươi lăm", "năm 1945, năm 2026, năm 1975"), ("một trăm hai, một triệu rưỡi, mười giờ rưỡi", "một trăm hai, một triệu rưỡi, 10 giờ rưỡi"),
            ("năm sáu mươi người, mỗi năm một hai ba bốn lần", "năm sáu mươi người, mỗi năm một hai ba bốn lần"), ("bảy tỷ hai trăm tám mươi triệu", "7.280 triệu"), ("bảy mươi hai nghìn không trăm sáu mươi tám tỷ", "72.068 tỷ"), ("bảy tám ngàn, hơn mười mấy", "bảy tám ngàn, hơn mười mấy"), ("mười năm tỷ, hai mươi năm nghìn, mười năm", "15 tỷ, 25.000, 10 năm"), ("ba mốt và bốn lăm", "31 và 45"),
            ("Có phải ngày mai không. Xin chào. Lịch ngày mai như thế nào.", "Có phải ngày mai không? Xin chào. Lịch ngày mai như thế nào?"), ("Tôi không biết có đúng không.", "Tôi không biết có đúng không."), ("Tôi không.", "Tôi không."), ("", ""),
        ] { assert_eq!(f.run(a, false), b) }
        assert_eq!((f.run("Bạn có khỏe không", true), f.run("Tôi khỏe", true)), ("Bạn có khỏe không?".into(), "Tôi khỏe".into()));
    }
}
