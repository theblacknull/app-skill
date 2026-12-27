//! Đổi câu chữ thành phiên âm cho giọng đọc: đọc số, ngày giờ, đơn vị, viết tắt ra lời, rồi tra phiên âm từng từ.
//! Bảng phiên âm `assets/phien-am.gz` có mọi tiếng Việt và các từ tiếng Anh hay gặp; cách đọc viết tắt nằm ở `assets/doc-chu.txt`.
use super::ear::gunzip;
use crate::json::parse;
use std::collections::{HashMap, HashSet};

// ---- Số ra lời ----
const DIGIT: [&str; 10] = ["không", "một", "hai", "ba", "bốn", "năm", "sáu", "bảy", "tám", "chín"];
fn dig(c: u8) -> &'static str { DIGIT[(c - b'0') as usize % 10] }
/// Đọc rời từng chữ số.
fn singly(n: &str) -> String { n.bytes().filter(u8::is_ascii_digit).map(dig).collect::<Vec<_>>().join(" ") }
/// Phần sau dấu phẩy: đọc rời, số 5 cuối thành "lăm".
fn after(n: &str) -> String {
    let b = n.as_bytes();
    b.iter().enumerate().map(|(i, c)| if *c == b'5' && i > 0 && i == b.len() - 1 && b[i - 1] != b'0' { "lăm" } else { dig(*c) }).collect::<Vec<_>>().join(" ")
}
fn three(g: &str) -> String {
    let full = g.len() == 3;
    let n = format!("{g:0>3}");
    let [h, t, u] = *n.as_bytes() else { return String::new() };
    let mut o = vec![];
    if h != b'0' || full { o.extend([dig(h), "trăm"]) }
    match t { b'0' => if u != b'0' && (h != b'0' || full) { o.push("lẻ") }, b'1' => o.push("mười"), _ => o.extend([dig(t), "mươi"]) }
    match (t, u) { (_, b'0') => {} (b'2'.., b'1') => o.push("mốt"), (b'1'.., b'5') => o.push("lăm"), _ => o.push(dig(u)) }
    o.join(" ")
}
/// Số nguyên thành lời.
fn count(n: &str) -> String {
    let n: String = n.chars().filter(char::is_ascii_digit).collect();
    if n.len() == 2 && n.starts_with('0') { return format!("không {}", dig(n.as_bytes()[1])) }
    let n = n.trim_start_matches('0');
    if n.is_empty() { return "không".into() }
    let (mut o, mut end, mut k) = (vec![], n.len(), 0);
    while end > 0 {
        let from = end.saturating_sub(3);
        let g = &n[from..end];
        if g != "000" { o.push(format!("{}{}{}", three(g), ["", " nghìn", " triệu"][k % 3], " tỷ".repeat(k / 3))) }
        (end, k) = (from, k + 1);
    }
    o.reverse();
    o.join(" ")
}
/// Số có thể kèm dấu chấm, dấu phẩy. `unit`: có đơn vị hay tiền theo sau, nên "1,299" là một nghìn hai trăm chín mươi chín.
fn number(s: &str, unit: bool) -> String {
    let (dots, commas) = (s.matches('.').count(), s.matches(',').count());
    let groups = |c: char| s.split(c).skip(1).all(|g| g.len() == 3) && s.split(c).next().is_some_and(|g| (1..=3).contains(&g.len()));
    let part = |c: char, name: &str, trim: bool| {
        let clean = s.replace(if c == '.' { ',' } else { '.' }, "");
        let (a, b) = clean.split_once(c).unwrap_or((&clean, ""));
        let b = if trim { b.trim_end_matches('0') } else { b };
        if b.is_empty() { count(a) } else { format!("{} {name} {}", count(a), after(b)) }
    };
    match (dots, commas) {
        (0, 0) if !unit && (s.len() >= 7 || s.len() > 1 && s.starts_with('0')) => singly(s),
        (0, 0) => count(s),
        (0, 1) if !(unit && groups(',')) => part(',', "phẩy", true),
        (1, 0) if !groups('.') => part('.', "chấm", unit),
        (0, _) if groups(',') => count(s),
        (_, 0) if groups('.') => count(s),
        (0, _) => s.split(',').map(after).collect::<Vec<_>>().join(" phẩy "),
        (_, 0) => s.split('.').map(singly).collect::<Vec<_>>().join(" chấm "),
        _ => part(if s.rfind('.') > s.rfind(',') { '.' } else { ',' }, "phẩy", true),
    }
}

// ---- Cắt câu thành mẩu ----
#[derive(Clone, Copy, PartialEq, Debug)] enum K { Num, Word, Sym }
/// Một mẩu: số, chữ hoặc dấu; `gap` là có khoảng trắng ngay trước.
#[derive(Clone, Copy)] struct Tok<'a> { k: K, s: &'a str, gap: bool, at: usize }

const EXCLUDE: &str = " điều khoản chương mục phần điểm tiết tập quyển hồi kỳ kì quý tháng ngày năm tuần từ khoảng trong bài câu trang dòng khóa khoá ";
const CHOICE: &str = " anh chị em ông bà cô chú bác dì cậu nam nữ có không và hoặc cha mẹ bố con cháu thầy trò bạn and or he she his her đúng sai ";
const DAYS: &str = " vào ngày hôm mai sinh lễ tết thứ tuần tháng năm phiên mùng mồng ";
const MATH: &str = " cộng trừ nhân chia bằng sin cos tan log sqrt suất lệ ";
const WEEK: &str = " sáng trưa chiều tối đêm hôm ngày từ đến tới vào mỗi hằng nghỉ ";
const SCORE: &str = " thắng thua hòa hoà số cuộc bại ";
const VESSEL: &str = " chai bình thùng can xô bồn két lu ấm nồi tích chứa đựng đổ uống ";
const AND: &str = " R&D M&A S&P P&G AT&T H&M F&B Q&A ";
const BY_DIGIT: &str = " đài hotline đầu mã số ";
fn within(list: &str, w: &str) -> bool { !w.is_empty() && list.contains(&format!(" {w} ")) }
fn valid(d: &str, m: &str) -> bool { let (d, m): (usize, usize) = (d.parse().unwrap_or(0), m.parse().unwrap_or(0)); (1..=12).contains(&m) && d >= 1 && d <= [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][m - 1] }
fn month(m: &str) -> String { let n = m.trim_start_matches('0'); if n == "4" { "tư".into() } else { count(n) } }
fn roman(s: &str) -> usize { let v: Vec<usize> = s.chars().map(|c| match c { 'I' => 1, 'V' => 5, 'X' => 10, 'L' => 50, 'C' => 100, 'D' => 500, 'M' => 1000, _ => 0 }).collect(); if v.contains(&0) { return 0 } let (mut a, mut b) = (0, 0); for i in 0..v.len() { if v.get(i + 1).is_some_and(|n| *n > v[i]) { b += v[i] } else { a += v[i] } } a.saturating_sub(b) }
fn caps(s: &str) -> bool { s.chars().any(char::is_uppercase) && !s.chars().any(char::is_lowercase) }
fn is_mark(w: &str) -> bool { matches!(w, "," | "." | "!" | "?") }

pub struct Phones {
    /// Mỗi dòng: từ, phiên âm tiếng Việt, phiên âm tiếng Anh; xếp theo thứ tự byte. Dấu * là từ tiếng Anh thông dụng.
    dict: String,
    /// Viết tắt theo chữ đầu, dài trước; tên hãng; đơn vị; ký hiệu; tên chữ cái; tiền.
    abbr: HashMap<char, Vec<(&'static str, &'static str)>>, brand: Vec<(&'static str, &'static str)>, unit: HashMap<&'static str, &'static str>, sign: HashMap<char, &'static str>, letter: HashMap<char, &'static str>, coin: HashMap<char, &'static str>,
    lead: HashSet<&'static str>, kings: HashSet<&'static str>, atoms: HashSet<&'static str>,
    ids: HashMap<String, u16>, merges: HashMap<(String, String), usize>,
}

impl Phones {
    /// `tokenizer` là tệp tokenizer.json nằm trong mô hình.
    pub fn load(tokenizer: &str) -> Result<Phones, String> {
        let bad = || "Bảng phiên âm bị hỏng".to_string();
        let dict = gunzip(include_bytes!("../../assets/phien-am.gz")).and_then(|b| String::from_utf8(b).ok()).ok_or_else(bad)?;
        let v = parse(tokenizer).ok_or_else(bad)?;
        let crate::json::V::Obj(vocab) = v.at("model.vocab") else { return Err(bad()) };
        let ids = vocab.iter().filter_map(|(k, v)| if let crate::json::V::Num(n) = v { Some((k.clone(), *n as u16)) } else { None }).collect();
        let merges = v.at("model.merges").list().iter().enumerate().filter_map(|(i, p)| match p.list() { [a, b] => Some(((a.str().to_string(), b.str().to_string()), i)), _ => p.str().split_once(' ').map(|(a, b)| ((a.into(), b.into()), i)) }).collect();
        let mut p = Phones { dict, abbr: HashMap::new(), brand: vec![], unit: HashMap::new(), sign: HashMap::new(), letter: HashMap::new(), coin: HashMap::new(), lead: HashSet::new(), kings: HashSet::new(), atoms: HashSet::new(), ids, merges };
        for l in include_str!("../../assets/doc-chu.txt").lines() {
            let mut f = l.split('\t');
            let (Some(t), Some(k), v) = (f.next(), f.next(), f.next().unwrap_or("")) else { continue };
            let c = k.chars().next().unwrap_or(' ');
            match t {
                "a" => p.abbr.entry(c).or_default().push((k, v)), "b" => p.brand.push((k, v)), "u" => { p.unit.insert(k, v); } "s" => { p.sign.insert(c, v); } "l" => { p.letter.insert(c, v); } "$" => { p.coin.insert(c, v); }
                "d" => { p.lead.insert(k); } "r" => { p.kings.insert(k); } "c" => p.atoms.extend(k.split(' ')), _ => {}
            }
        }
        for v in p.abbr.values_mut() { v.sort_by_key(|x| std::cmp::Reverse(x.0.len())) }
        p.brand.sort_by_key(|x| std::cmp::Reverse(x.0.len()));
        Ok(p)
    }

    // ---- Chữ viết ra lời nói ----
    fn cut<'a>(&self, s: &'a str) -> Vec<Tok<'a>> {
        let c: Vec<(usize, char)> = s.char_indices().collect();
        let end = |i: usize| c.get(i).map_or(s.len(), |x| x.0);
        let alpha = |i: usize| c.get(i).is_some_and(|x| x.1.is_alphabetic() && !self.sign.contains_key(&x.1));
        let digit = |i: usize| c.get(i).is_some_and(|x| x.1.is_ascii_digit());
        let (mut o, mut i, mut gap) = (vec![], 0, true);
        while i < c.len() {
            if c[i].1.is_whitespace() { gap = true; i += 1; continue }
            let from = i;
            let k = if digit(i) {
                while digit(i) || digit(i + 1) && matches!(c[i].1, '.' | ',') { i += 1 }
                K::Num
            } else if alpha(i) {
                while alpha(i) || alpha(i + 1) && matches!(c[i].1, '\'' | '’') { i += 1 }
                K::Word
            } else { i += 1; K::Sym };
            o.push(Tok { k, s: &s[c[from].0..end(i)], gap, at: c[from].0 });
            gap = false;
        }
        o
    }
    fn spell(&self, w: &str) -> String { w.chars().filter_map(|c| if c.is_ascii_digit() { Some(dig(c as u8).to_string()) } else { let l = c.to_lowercase().next()?; Some(self.letter.get(&l).map_or(l.to_string(), |s| s.to_string())) }).collect::<Vec<_>>().join(" ") }
    /// Công thức hoá học: từ hai ký hiệu nguyên tố trở lên.
    fn formula(&self, w: &str) -> bool {
        let c: Vec<char> = w.chars().collect();
        let (mut i, mut n) = (0, 0);
        while i < c.len() {
            if c[i].is_ascii_digit() { i += 1; continue }
            let two = c.get(i + 1).is_some_and(|x| x.is_ascii_lowercase());
            let s: String = c[i..i + 1 + two as usize].iter().collect();
            if !self.atoms.contains(&*s) { return false }
            (i, n) = (i + 1 + two as usize, n + 1);
        }
        n > 1
    }
    /// Một cụm chữ liền, không số.
    fn word(&self, w: &str, english: bool, o: &mut Vec<String>) {
        let low = w.to_lowercase().replace('’', "'");
        let n = w.chars().count();
        if n == 1 { let l = low.chars().next().unwrap(); o.push(if english { low.clone() } else { self.letter.get(&l).map_or(low.clone(), |s| s.to_string()) }); return }
        if !w.chars().skip(1).any(char::is_uppercase) { o.push(low); return }
        if caps(w) {
            let viet = self.find(&low).is_some_and(|(v, _)| !v.is_empty());
            if viet && syllable(&low) { o.push(low) } else if english { if self.find(&low).is_some() { o.push(low) } else { o.extend(low.chars().map(|c| format!("^{c}"))) } } else { o.extend(self.spell(w).split(' ').map(String::from)) }
            return;
        }
        if self.formula(w) { o.extend(self.spell(w).split(' ').map(String::from)); return }
        // Chữ hoa giữa từ: tách ra rồi đọc từng phần.
        let c: Vec<char> = w.chars().collect();
        let mut from = 0;
        for i in 1..=c.len() {
            if i < c.len() && !(c[i].is_uppercase() && (c[i - 1].is_lowercase() || c.get(i + 1).is_some_and(|x| x.is_lowercase()))) { continue }
            let p: String = c[from..i].iter().collect();
            if p != w { self.part(&p, english, o) } else { o.push(low.clone()) }
            from = i;
        }
    }
    fn part(&self, p: &str, english: bool, o: &mut Vec<String>) {
        if let Some(v) = self.brand.iter().find(|x| x.0.eq_ignore_ascii_case(p)).or_else(|| p.chars().next().and_then(|c| self.abbr.get(&c)).and_then(|l| l.iter().find(|x| x.0 == p))) { o.extend(v.1.split(' ').map(String::from)) } else { self.word(p, english, o) }
    }
    /// Câu viết thành các từ đọc được; `^` đứng trước từ phải đọc kiểu Anh, dấu câu là từ riêng.
    pub fn words(&self, text: &str) -> Vec<String> {
        let text = &plain(text).replace('℃', "°C").replace('℉', "°F").replace(['‐', '‑', '−'], "-").replace("...", ".").replace(['…', '‥'], ".").replace("->", "→").replace("=>", "→").replace("<>", "≠").replace(['‘', '’'], "'");
        let text = &fold(text);
        let t = self.cut(text);
        let sums = text.contains(" = ");
        let latin: Vec<&Tok> = t.iter().filter(|x| x.k == K::Word).collect();
        let shout = !latin.is_empty() && latin.iter().all(|x| caps(x.s)) && latin.iter().any(|x| !x.s.is_ascii());
        let english = !sums && !latin.iter().any(|x| !x.s.is_ascii()) && latin.iter().filter(|x| x.s.len() > 1 && x.s.bytes().all(|c| c.is_ascii_lowercase()) && self.common(x.s)).count() >= 2;
        let mut o: Vec<String> = vec![];
        let none = Tok { k: K::Sym, s: "", gap: true, at: text.len() };
        let at = |i: usize| t.get(i).copied().unwrap_or(none);
        let sym = |i: usize, s: &str| at(i).k == K::Sym && at(i).s == s;
        let glued = |i: usize| i < t.len() && !at(i).gap;
        let low = |i: usize| if at(i).k == K::Word { at(i).s.to_lowercase() } else { String::new() };
        let whole = |i: usize, max: usize| at(i).k == K::Num && at(i).s.len() <= max && at(i).s.bytes().all(|c| c.is_ascii_digit());
        let dash = |i: usize| sym(i, "-") || sym(i, "–") || sym(i, "—");
        let mut i = 0;
        macro_rules! say { ($s:expr) => { o.extend($s.split(' ').filter(|x| !x.is_empty()).map(String::from)) } }
        // Đề mục La Mã đầu dòng: "II. Cơ cấu".
        if t.len() > 2 && caps(t[0].s) && sym(1, ".") && at(2).k == K::Word && (1..=30).contains(&roman(t[0].s)) && (t[0].s.len() > 1 || at(2).s.chars().take(2).filter(|c| c.is_uppercase()).count() == 2) { say!(count(&roman(t[0].s).to_string())); i = 1 }
        'next: while i < t.len() {
            let (c, prev) = (t[i], if i > 0 { at(i - 1) } else { none });
            let before = if i > 0 { low(i - 1) } else { String::new() };
            let free = i == 0 || c.gap || prev.k == K::Sym;
            // Địa chỉ mạng: chỉ đọc tên miền.
            let chunk = text[c.at..].split_whitespace().next().unwrap_or("");
            if c.gap && c.k == K::Word && (chunk.contains("://") || chunk.starts_with("www.") || chunk.contains('@') && chunk.contains('.')) {
                let host = chunk.split_once("://").map_or(chunk, |x| x.1).trim_start_matches("www.");
                let host = if chunk.contains("://") || chunk.starts_with("www.") { host.split('/').next().unwrap_or(host) } else { host };
                let core = host.trim_end_matches(|c: char| !c.is_alphanumeric());
                self.address(core, &mut o);
                let end = c.at + chunk.trim_end_matches(['.', ',', '!', '?', ';', ':', ')', '"']).len();
                while i < t.len() && t[i].at < end { i += 1 }
                continue;
            }
            // Bảng viết tắt và tên hãng, khớp trọn từ.
            if c.k != K::Sym && free {
                let rest = &text[c.at..];
                let ends = |n: usize| !rest[n..].chars().next().is_some_and(char::is_alphanumeric);
                let hit = self.brand.iter().find(|x| rest.get(..x.0.len()).is_some_and(|r| r.eq_ignore_ascii_case(x.0)) && ends(x.0.len()))
                    .or_else(|| c.s.chars().next().and_then(|f| self.abbr.get(&f)).and_then(|l| l.iter().find(|x| rest.starts_with(x.0) && ends(x.0.len()))).filter(|_| !shout || !self.find(&low(i)).is_some()));
                if let Some((k, v)) = hit.filter(|x| x.0 != "CN" && !(english && x.1.contains(' ') && !x.1.contains('^'))) {
                    say!(v);
                    // Dấu chấm của "v.v." khi còn chữ sau thì không phải hết câu.
                    let end = c.at + k.len();
                    while i < t.len() && t[i].at < end { i += 1 }
                    if matches!(*k, "TS" | "GS" | "BS" | "ThS" | "PGS" | "KS") && sym(i, ".") && at(i + 1).k == K::Word { i += 1 }
                    continue;
                }
                if let Some(a) = AND.split(' ').find(|a| !a.is_empty() && rest.starts_with(a) && ends(a.len())) {
                    let (l, r) = a.split_once('&').unwrap();
                    for c in l.chars() { o.push(format!("^{}", c.to_lowercase())) }
                    o.push("and".into());
                    o.push(format!("^{}", r.to_lowercase()));
                    i += 3;
                    continue;
                }
            }
            match c.k {
                K::Num if english => {
                    if whole(i, 2) && sym(i + 1, ":") && glued(i + 1) && glued(i + 2) && whole(i + 2, 2) { say!(english_number(c.s)); if at(i + 2).s != "00" { say!(english_number(at(i + 2).s)) } i += 3 }
                    else { say!(english_number(c.s)); i += 1; if sym(i, "%") { o.push("percent".into()); i += 1 } }
                }
                K::Num => {
                    // Biển số xe.
                    if whole(i, 2) && c.s.len() == 2 && glued(i + 1) && at(i + 1).k == K::Word && caps(at(i + 1).s) && at(i + 1).s.len() <= 2 {
                        let d = i + 2 + (glued(i + 2) && whole(i + 2, 1)) as usize;
                        let tail = at(d + 1).s;
                        if dash(d) && at(d + 1).k == K::Num && (tail.len() == 6 && tail.find('.') == Some(3) || whole(d + 1, 5) && tail.len() > 1) {
                            say!(format!("{} {}", count(c.s), self.spell(at(i + 1).s)));
                            if d > i + 2 { say!(singly(at(i + 2).s)) }
                            say!(tail.split('.').map(singly).collect::<Vec<_>>().join(" chấm "));
                            i = d + 2;
                            continue;
                        }
                    }
                    // 1.5e-3.
                    if low(i + 1) == "e" && glued(i + 1) && glued(i + 2) && (whole(i + 2, 3) || dash(i + 2) && glued(i + 3) && whole(i + 3, 3)) {
                        let (a, b) = c.s.split_once(['.', ',']).unwrap_or((c.s, ""));
                        say!(count(a));
                        if !b.is_empty() { o.push(if c.s.contains(',') { "phẩy" } else { "chấm" }.into()); say!(after(b)) }
                        say!("nhân mười mũ");
                        i += 2;
                        if dash(i) { o.push("trừ".into()); i += 1 }
                        say!(count(at(i).s));
                        i += 1;
                        continue;
                    }
                    // Số điện thoại, số thẻ: các nhóm cách nhau bằng cùng một dấu.
                    let sep = if at(i + 1).k == K::Num { "" } else if dash(i + 1) && glued(i + 1) { "-" } else { "." };
                    let mut g: Vec<&str> = c.s.split('.').collect();
                    let mut j = i + 1;
                    if whole(i, 10) && sep != "." { while if sep.is_empty() { whole(j, 4) } else { dash(j) && glued(j) && glued(j + 1) && whole(j + 1, 10) } { j += !sep.is_empty() as usize; g.push(at(j).s); j += 1 } }
                    let phone = c.s.starts_with('0') && c.s.len() > 1 || prev.s == "+" || prev.s == ")";
                    let year = |s: &str| s.len() == 4 && matches!(&s[..2], "19" | "20");
                    if g.len() >= 3 && sep.is_empty() && j == i + g.len() && !c.s.starts_with('0') && c.s.len() <= 3 && !matches!(prev.s, "+" | ")") && g[1..].iter().all(|x| x.len() == 3) { say!(count(&g.concat())); i = j; continue }
                    let area = matches!(prev.s, "+" | ")");
                    if (g.len() >= 3 || area && g.len() == 2) && !g.iter().any(|x| x.contains(',')) {
                        let date = g.len() == 3 && (valid(g[0], g[1]) && year(g[2]) || g[0].len() == 4 && valid(g[2], g[1]));
                        if !date && (sep == "-" || phone && (sep.is_empty() || g[1].len() != 3 || g[0].len() > 3) && g[1..].iter().all(|x| (3 - area as usize..=4).contains(&x.len()))) {
                            for (k, x) in g.iter().enumerate() { if k > 0 { o.push(",".into()) } say!(singly(x)) }
                            i = j;
                            continue;
                        }
                    }
                    if matches!(c.s, "1800" | "1900") && (whole(i + 1, 6) || dash(i + 1) && glued(i + 1) && whole(i + 2, 6)) && at(i + 1 + dash(i + 1) as usize).s.len() >= 3 { let k = i + 1 + dash(i + 1) as usize; say!(singly(c.s)); say!(singly(at(k).s)); i = k + 1; continue }
                    // Ngày tháng.
                    let split: Vec<&str> = c.s.split('.').collect();
                    let two = |k: usize| glued(i + k) && glued(i + k + 1) && whole(i + k + 1, 4) && (sym(i + k, "/") || dash(i + k));
                    let mut full = None;
                    if split.len() == 3 && valid(split[0], split[1]) && split[2].len() == 4 { full = Some((split[0], split[1], split[2], 1)) }
                    if whole(i, 4) && two(1) && two(3) && at(i + 1).s == at(i + 3).s && !glued(i + 5) | (at(i + 5).k == K::Sym) | (low(i + 5) == "t") {
                        let (a, b, y) = (c.s, at(i + 2).s, at(i + 4).s);
                        if sym(i + 1, "/") && y.len() == 4 && a.len() < 3 && !valid(a, b) { say!(format!("{} trên {} trên {}", count(a), count(b), count(y))); i += 5; continue }
                        if valid(a, b) && y.len() == 4 { full = Some((a, b, y, 5)) } else if a.len() == 4 && valid(y, b) { full = Some((y, b, a, 5)) }
                    }
                    if let Some((d, m, y, n)) = full {
                        if !within(" ngày mùng mồng hôm ", &before) { o.push("ngày".into()) }
                        say!(format!("{} tháng {} năm {}", count(d.trim_start_matches('0')), month(m), count(y)));
                        i += n;
                        continue;
                    }
                    if whole(i, 2) && two(1) && at(i + 2).s.len() == 4 && sym(i + 1, "/") {
                        let (m, y) = (c.s, at(i + 2).s);
                        if before == "quý" || valid("1", m) && y <= "2500" {
                            if before != "quý" && before != "tháng" { o.push("tháng".into()) }
                            say!(format!("{} năm {}", if before == "quý" { count(m) } else { month(m) }, count(y)));
                            i += 3;
                            continue;
                        }
                    }
                    if whole(i, 2) && two(1) && whole(i + 2, 2) && sym(i + 1, "/") && !(sym(i + 3, "/") && glued(i + 3)) {
                        let (d, m) = (c.s, at(i + 2).s);
                        let near = |k: usize| low(k);
                        let around: Vec<String> = (i.saturating_sub(3)..i).chain(i + 3..(i + 6).min(t.len())).map(near).collect();
                        let maths = around.iter().any(|w| within(MATH, w)) || (i.saturating_sub(2)..i + 5).any(|k| k != i + 1 && at(k).k == K::Sym && "+*=<>≥≤≈±".contains(at(k).s) && !at(k).s.is_empty());
                        let zero = d.starts_with('0') || m.starts_with('0');
                        let to = within(" đến tới hết ", &before) && o.iter().any(|w| w == "tháng");
                        if valid(d, m) && (zero || to || self.lead.contains(&*before) || !maths && around.iter().any(|w| within(DAYS, w)) || within(" ngày mùng mồng lễ tết ", &before)) {
                            if !within(" ngày mùng mồng hôm ", &before) { o.push("ngày".into()) }
                            say!(format!("{} tháng {}", count(d.trim_start_matches('0')), month(m)));
                            i += 3;
                            continue;
                        }
                    }
                    // Giờ.
                    let hour = whole(i, 2) && glued(i + 1) && matches!(&*low(i + 1), "h" | "g");
                    let clock = sym(i + 1, ":") && glued(i + 1) && glued(i + 2) && whole(i + 2, 2) && at(i + 2).s.len() == 2 && whole(i, 2);
                    if (hour && glued(i + 2) && whole(i + 2, 2) && at(i + 2).s.len() == 2 || clock) && at(i + 2).s < "60" {
                        let small = |s: &str| count(s.strip_prefix('0').filter(|r| !r.is_empty()).unwrap_or(s));
                        let mut n = 3;
                        if clock && c.s >= "24" { say!(format!("{} phút {} giây", count(c.s), small(at(i + 2).s))) } else {
                            say!(format!("{} giờ {} phút", small(c.s), small(at(i + 2).s)));
                            let more = i + 3 + matches!(&*low(i + 3), "p" | "m") as usize;
                            if (sym(i + 3, ":") || more > i + 3) && whole(i + 4, 2) && glued(i + 4) { say!(format!("{} giây", small(at(i + 4).s))); n = 5 } else { n += (more > i + 3) as usize }
                        }
                        i += n;
                        if matches!(&*low(i), "phút" | "giây" | "s") && o.last() == Some(&low(i).replace("s", "giây")) { i += 1 }
                        continue;
                    }
                    if hour && low(i + 1) == "g" && (within(" sáng trưa chiều tối khuya ", &low(i + 2)) || before == "lúc") { say!(format!("{} giờ", count(c.s))); i += 2; continue }
                    // Tỉ lệ a:b.
                    if sym(i + 1, ":") && glued(i + 1) && glued(i + 2) && at(i + 2).k == K::Num { say!(number(c.s, false)); o.push(if c.s.len() > 3 || c.s.contains('.') || at(i + 2).s.contains('.') { "," } else { "trên" }.into()); i += 2; continue }
                    // Tiền nói tắt: 1tr5, 15tr.
                    if glued(i + 1) && at(i + 1).s == "tr" && whole(i, 4) {
                        say!(format!("{} triệu", count(c.s)));
                        i += 2;
                        if glued(i) && whole(i, 1) { say!(format!("{} trăm nghìn", count(at(i).s))); i += 1 }
                        continue;
                    }
                    // 1m75, 1kg2.
                    if whole(i, 2) && glued(i + 1) && glued(i + 2) && whole(i + 2, 2) && !glued(i + 3) | (at(i + 3).k == K::Sym) && (at(i + 1).s == "kg" || at(i + 1).s == "m" && !matches!(at(i + 2).s, "2" | "3")) { say!(format!("{} {} {}", count(c.s), self.unit[at(i + 1).s], count(at(i + 2).s))); i += 3; continue }
                    // Lũy thừa: 10^3, 1.5e-3.
                    let mag = within(" tỷ tỉ triệu nghìn ngàn ", &low(i + 1)) as usize;
                    let u = i + 1 + mag;
                    let coin = at(u).s.chars().next().and_then(|c| self.coin.get(&c));
                    let deg = sym(u, "°");
                    let unit = if at(u).k == K::Word { self.measure(&t, u, c.s, &before) } else { None };
                    // Mã số: đọc rời.
                    let code = within(" đài hotline ", &before) || whole(i, 20) && c.s.len() >= 3 && (within(BY_DIGIT, &before) && before != "số" && before != "mã" || prev.s == "#" || dash(i.wrapping_sub(1)) && glued(i) && i > 1 && caps(at(i - 2).s) && at(i - 2).k == K::Word);
                    if code { say!(singly(c.s)) } else if before == "thứ" || before == "hạng" { say!(match c.s { "1" => "nhất".into(), "4" => "tư".into(), s => count(s) }) }
                    else { say!(number(c.s, unit.is_some() || coin.is_some() || deg || sym(i + 1, "%") || mag > 0)) }
                    let (first, mut root) = (i, sums);
                    i += 1;
                    if mag > 0 && (unit.is_some() || coin.is_some()) { o.push(low(i)); i += 1 }
                    if let Some(v) = coin { say!(v); i += 1; continue }
                    if deg { o.push("độ".into()); i += 1; match &*low(i) { "c" => { o.push("xê".into()); i += 1 } "f" => { o.push("ép".into()); i += 1 } _ => {} } }
                    if let Some((v, n)) = unit {
                        say!(v);
                        i += n;
                        if sym(i, "/") && glued(i) && glued(i + 1) && at(i + 1).k == K::Word { o.push("trên".into()); i += 1; if let Some((v, n)) = self.measure(&t, i, "1.0", "") { say!(v); i += n } }
                    } else if glued(i) && at(i).k == K::Word && at(i).s.chars().count() == 1 && !(low(i) == "x" && at(i + 1).k == K::Num) { say!(self.spell(at(i).s)); i += 1; root = true }
                    // Khoảng, tỉ số, phép trừ.
                    if dash(i) && at(i + 1).k == K::Num && at(i).gap == at(i + 1).gap {
                        let (a, b) = (digits(c.s), digits(at(i + 1).s));
                        let name = |k: usize| at(k).k == K::Word && at(k).s.chars().next().is_some_and(char::is_uppercase) && at(k).s.chars().count() > 1;
                        let shown = (a.max(b) <= 2) && (within(SCORE, &before) || !before.is_empty() && name(i.wrapping_sub(2)) && name(i + 2) && !within(EXCLUDE, &before));
                        let minus = within(" bằng tính quả ", &before) || root && at(i).gap || first > 1 && sym(first - 1, "/") && sym(i + 2, "/") || sym(i + 2, "=") || within(" bằng tính ", &low(i + 2));
                        if minus { o.push("trừ".into()) } else if !shown && a.abs_diff(b) <= 1 { o.push("đến".into()) }
                        i += 1;
                    }
                }
                K::Word => {
                    // Chữ và số dính nhau.
                    // Phép nhân.
                    if matches!(c.s, "x" | "X") && at(i + 1).k == K::Num && i > 0 && (prev.k == K::Num || prev.k == K::Word && !prev.gap && i > 1 && at(i - 2).k == K::Num) { o.push("nhân".into()); i += 1; continue }
                    let mut j = i + 1;
                    while glued(j) && at(j).k != K::Sym && whole(j, 20) | (at(j).k == K::Word) { j += 1 }
                    let end = if j < t.len() { t[j - 1].at + t[j - 1].s.len() } else { t[j - 1].at + t[j - 1].s.len() };
                    let run = &text[c.at..end];
                    if j > i + 1 && !english {
                        let day = &run[1.min(run.len())..];
                        if c.s == "T" && matches!(day, "2" | "3" | "4" | "5" | "6" | "7") && (within(WEEK, &before) || o.len() > 2 && o[o.len() - 3] == "thứ" || within(" và ", &before) && o.iter().any(|w| w == "thứ")) { say!(format!("thứ {}", if day == "4" { "tư".into() } else { count(day) })); i = j; continue }
                        if c.s.chars().count() == 1 && c.s.is_ascii() && j == i + 2 {
                            if sym(j, ":") && glued(j) { say!(self.spell(c.s)); i += 1; continue }
                            if matches!(c.s, "Q" | "q") && at(i + 1).s.len() == 1 && sym(j, "/") && whole(j + 1, 4) { say!(format!("quý {} {}", count(at(i + 1).s), after(at(j + 1).s))); i = j + 2; continue }
                            say!(self.spell(c.s)); say!(count(at(i + 1).s)); i = j; continue
                        }
                        let units = run.chars().filter(|c| c.is_uppercase()).count();
                        if units >= 2 && (caps(run) || self.formula(run) || run.ends_with(char::is_lowercase) && caps(c.s) | self.formula(c.s) | (c.s == "HbA")) && at(i + 1).s.len() < 3 { say!(self.spell(run)); i = j; continue }
                    }
                    let one = c.s.chars().count() == 1;
                    // Q.1, P.5, Đ.3.
                    if one && sym(i + 1, ".") && at(i + 2).k == K::Num { if let Some(v) = match c.s { "Q" => Some("quận"), "P" => Some("phường"), "Đ" => Some("đường"), _ => None } { o.push(v.into()); i += 2; continue } }
                    if matches!(c.s, "P" | "Q") && sym(i + 1, ".") && glued(i + 2) && at(i + 2).s.chars().nth(1).is_some_and(char::is_lowercase) { o.push(if c.s == "P" { "phường" } else { "quận" }.into()); i += 2; continue }
                    if c.s == "CN" { say!(if within(WEEK, &before) || within(" và ", &before) && o.iter().any(|w| w == "thứ") { "chủ nhật".into() } else { self.spell("CN") }); i += 1; continue }
                    if self.kings.contains(&*before) && caps(c.s) && roman(c.s) > 0 && c.s.is_ascii() { say!(count(&roman(c.s).to_string())); i += 1; if before == "quý" && sym(i, "/") && whole(i + 1, 4) { say!(format!("năm {}", count(at(i + 1).s))); i += 2 } continue }
                    if one && !english && within(" size cỡ ", &before) { o.push(self.spell(c.s)); i += 1; continue }
                    if shout { o.push(low(i)); i += 1; continue }
                    if within(" km cm mm kg mg usd vnd ph mmhg ", &low(i)) { say!(self.unit[&*low(i)]); i += 1; continue }
                    // Hệ số trong công thức: 4ac, bx.
                    if sums && (2..=3).contains(&c.s.len()) && c.s.bytes().all(|b| b.is_ascii_lowercase()) && (prev.k == K::Num && !c.gap || matches!(at(i + 1).s, "²" | "³") || c.s.bytes().all(|b| !b"aeiouy".contains(&b))) && !within(" sin cos tan log lim ", c.s) { say!(self.spell(c.s)); i += 1; continue }
                    self.word(c.s, english, &mut o);
                    i += 1;
                    // Chữ cái viết tắt tên người: dấu chấm không hết câu.
                    if one && caps(c.s) && sym(i, ".") && glued(i) && i + 1 < t.len() { i += 1; continue }
                    // main.rs, node.js, galoa.vn.
                    if sym(i, ".") && glued(i) && glued(i + 1) && at(i + 1).k == K::Word { o.push(if english { "dot" } else { "chấm" }.into()); i += 1; if !english { if let Some(v) = suffix(&low(i)) { say!(v); i += 1 } } }
                }
                K::Sym => {
                    let s = c.s.chars().next().unwrap();
                    i += 1;
                    match s {
                        '!' if !sums && !sym(i, ")") => o.push("!".into()),
                        ',' | '.' | '?' => o.push(s.into()),
                        ':' | ';' | '(' | ')' | '[' | ']' | '{' | '}' => o.push(",".into()),
                        '-' | '–' | '—' => {
                            let alone = at(i).gap;
                            let term = |t: Tok| t.k == K::Num || t.k == K::Word && t.s.len() == 1 || matches!(t.s, "²" | "³" | "ⁿ");
                            if alone && c.gap && term(prev) && term(at(i)) && !(english && !sums) || sums && !alone && !c.gap && term(prev) && term(at(i)) { o.push("trừ".into()); continue }
                            if sums && !alone && c.gap && at(i).k == K::Word { o.push("âm".into()); continue }
                            let fresh = i < 2 || c.gap || prev.k == K::Sym && !")]".contains(prev.s);
                            if !alone && fresh && (at(i).k == K::Num || self.coin.contains_key(&at(i).s.chars().next().unwrap_or(' '))) { if o.last().is_none_or(|w| w != "âm") { o.push("âm".into()) } }
                            else if alone && c.gap && i < t.len() { o.push(if prev.k == K::Num && at(i).k == K::Num { "trừ" } else { "," }.into()) }
                        }
                        '/' if !english => {
                            let (a, b) = (before.clone(), low(i));
                            let mut k = i.saturating_sub(2);
                            while k > 1 && sym(k - 1, "/") { k -= 2 }
                            if k > 0 && within(" size cỡ ", &low(k - 1)) { continue }
                            if within(CHOICE, &a) && within(CHOICE, &b) || i < 2 { continue 'next }
                            o.push("trên".into());
                        }
                        '^' if at(i).k == K::Num || dash(i) => { o.push("mũ".into()); if dash(i) { o.push("trừ".into()); i += 1 } }
                        '⁰' | '¹' | '²' | '³' | '⁴'..='⁹' | '⁺' | '⁻' if at(i).k == K::Sym && glued(i) && self.sign.get(&at(i).s.chars().next().unwrap()).is_some_and(|v| v.starts_with("mũ") || v.ends_with("phương")) || s == '⁻' => {
                            let val = |s: &str| "⁰¹²³⁴⁵⁶⁷⁸⁹".chars().position(|c| s.starts_with(c));
                            let mut n = val(c.s).map_or(String::new(), |d| d.to_string());
                            while let Some(d) = val(at(i).s).filter(|_| glued(i)) { n += &d.to_string(); i += 1 }
                            say!(format!("mũ {}{}", if s == '⁻' { "trừ " } else { "" }, count(&n)));
                        }
                        '!' if !c.gap && (prev.k == K::Num || prev.k == K::Word && prev.s.len() == 1 || prev.s == ")") && (sums || sym(i, ")") && glued(i)) => say!("giai thừa"),
                        '\'' if !c.gap && prev.k == K::Num => o.push("phẩy".into()),
                        '+' | '=' | '&' | '/' | '%' if english => o.push(match s { '+' => "plus", '=' => "equals", '&' => "and", '%' => "percent", _ => "slash" }.into()),
                        '#' if at(i).k == K::Num && at(i).s.len() >= 3 => {}
                        '|' | '_' | '\\' | '\'' | '"' | '`' => {}
                        _ => if let (Some(v), K::Num) = (self.coin.get(&s), at(i).k) {
                            // Tiền viết trước số.
                            say!(number(at(i).s, true));
                            i += 1;
                            if within(" tỷ tỉ triệu nghìn ngàn ", &low(i)) { o.push(low(i)); i += 1 } else if glued(i) { if let Some(m) = match at(i).s { "M" => Some("triệu"), "B" => Some("tỷ"), "K" | "k" => Some("nghìn"), _ => None } { o.push(m.into()); i += 1 } }
                            say!(v);
                        } else if let Some(v) = self.sign.get(&s) { say!(v.split(' ').map(|w| w.chars().next().filter(|c| w.chars().count() == 1 && !english && c.is_ascii()).and_then(|c| self.letter.get(&c)).map_or(w, |v| v)).collect::<Vec<_>>().join(" ")) }
                    }
                }
            }
        }
        // Nhiều dấu câu liền nhau thì giữ dấu mạnh nhất; bỏ dấu ở đầu.
        let mut r: Vec<String> = vec![];
        for w in o {
            if is_mark(&w) {
                let Some(l) = r.last_mut() else { continue };
                let rank = |s: &str| match s { "?" | "!" => 2, "." => 1, _ => 0 };
                if is_mark(l) { if rank(&w) > rank(l) { *l = w } continue }
            }
            r.push(w);
        }
        if r.last().is_some_and(|w| w == ",") { r.pop(); }
        r
    }
    /// Đơn vị ở mẩu `i` sau số `n`: cách đọc và số mẩu đã dùng.
    fn measure(&self, t: &[Tok], i: usize, n: &str, lead: &str) -> Option<(&'static str, usize)> {
        let w = t.get(i).filter(|x| x.k == K::Word)?;
        let l = w.s.to_lowercase();
        let next = t.get(i + 1).filter(|x| !x.gap);
        // m2, km², m³.
        if let Some(p) = next.and_then(|x| match x.s { "2" | "²" => Some("2"), "3" | "³" => Some("3"), _ => None }) { if let Some(v) = self.unit.get(&*format!("{l}{p}")) { return Some((v, 2)) } }
        if next.is_some_and(|x| x.k != K::Sym) { return None }
        if w.s.len() == 1 && w.s.as_bytes()[0].is_ascii_uppercase() && w.s != "W" && (matches!(w.s, "G" | "M" | "B" | "K") || !(n.contains(['.', ',']) || w.s == "L" && within(VESSEL, lead))) { return None }
        if w.s.chars().count() == 1 && t.get(i + 1).is_some_and(|x| x.k == K::Word && x.s.len() == 1 && x.s != "x") { return None }
        self.unit.get(&*l).map(|v| (*v, 1))
    }
    fn address(&self, s: &str, o: &mut Vec<String>) {
        for (k, h) in s.split('@').enumerate() {
            if k > 0 { o.extend(["a", "còng"].map(String::from)) }
            for (j, p) in h.split('.').enumerate() {
                if j > 0 { o.push("chấm".into()); if let Some(v) = suffix(p) { o.extend(v.split(' ').map(String::from)); continue } }
                for t in self.cut(p) { match t.k { K::Num => o.extend(singly(t.s).split(' ').map(String::from)), K::Word => if let Some(b) = self.brand.iter().find(|b| b.0.eq_ignore_ascii_case(t.s)) { o.extend(b.1.split(' ').map(String::from)) } else { self.part(t.s, false, o) }, _ => {} } }
            }
        }
    }

    // ---- Lời ra phiên âm ----
    /// Phiên âm Việt và Anh của một từ viết thường.
    fn find(&self, w: &str) -> Option<(&str, &str)> { self.line(w).map(|(a, b)| (a, b.trim_end_matches('*'))) }
    fn line(&self, w: &str) -> Option<(&str, &str)> {
        let b = self.dict.as_bytes();
        let (mut lo, mut hi) = (0, b.len());
        while lo < hi {
            let mid = (lo + hi) / 2;
            let from = b[..mid].iter().rposition(|c| *c == b'\n').map_or(0, |p| p + 1);
            let end = from + b[from..].iter().position(|c| *c == b'\n')?;
            let l = &self.dict[from..end];
            let (k, v) = l.split_once('\t')?;
            match k.as_bytes().cmp(w.as_bytes()) { std::cmp::Ordering::Equal => return v.split_once('\t'), std::cmp::Ordering::Less => lo = end + 1, _ => hi = from }
        }
        None
    }
    fn common(&self, w: &str) -> bool { self.line(w).is_some_and(|x| x.1.ends_with('*')) }
    fn pick(&self, w: &str, english: bool) -> Option<String> {
        let (v, e) = self.find(w)?;
        Some(if english && !e.is_empty() || v.is_empty() { e } else { v }.into())
    }
    fn letters(&self, w: &str, english: bool) -> String { w.chars().map(|c| { let c = c.to_string(); self.pick(&c, english).unwrap_or(c) }).collect() }
    /// Từ lạ: chẻ thành ít mẩu có trong bảng nhất.
    fn split(&self, w: &str, english: bool) -> String {
        let c: Vec<char> = w.chars().collect();
        type Way = (u32, u32, Vec<usize>, Vec<String>);
        let mut best: Vec<Option<Way>> = vec![None; c.len() + 1];
        best[0] = Some((0, 0, vec![], vec![]));
        for i in 0..c.len() {
            let Some(from) = best[i].clone() else { continue };
            for j in i + 1..=c.len() {
                let s: String = c[i..j].iter().collect();
                let (n, vowel) = (j - i, |c: &char| "aeiouyàáâãèéêìíòóôõùúýăđĩũơưạảấầẩẫậắằẳẵặẹẻẽếềểễệỉịọỏốồổỗộớờởỡợụủứừửữựỳỵỷỹ".contains(*c));
                let (mut got, mut cost) = (None, 1);
                if c[i..j].iter().any(vowel) && !c[i..j].iter().all(vowel) {
                    got = self.pick(&s, english);
                    if let Some(p) = &got { let one = p.matches('ˈ').count(); if n <= 4 && one + p.matches('ˌ').count() >= 2 || one >= 2 { cost = 4 + n as u32 } }
                }
                if got.is_none() && n <= 3 { (got, cost) = (Some(self.letters(&s, english)), 4 + n as u32) }
                let Some(p) = got else { continue };
                let mut to = from.clone();
                to.0 += cost;
                to.1 += self.common(&s) as u32;
                to.2.push(n);
                to.3.push(p);
                let better = best[j].as_ref().is_none_or(|b| (to.0, b.1).cmp(&(b.0, to.1)).then_with(|| b.2.iter().rev().cmp(to.2.iter().rev())).is_lt());
                if better { best[j] = Some(to) }
            }
        }
        best[c.len()].take().map_or_else(|| self.letters(w, english), |b| b.3.join(" "))
    }
    /// Các từ đọc được thành chuỗi phiên âm. Từ vừa Việt vừa Anh thì theo từ gần nó nhất.
    pub fn phones(&self, words: &[String]) -> String {
        #[derive(Clone, Copy, PartialEq)] enum L { Vi, En, Both, Mark }
        let mut lang: Vec<L> = words.iter().map(|w| {
            if is_mark(w) { return L::Mark }
            if w.starts_with('^') { return L::En }
            match self.find(w) { Some((v, e)) if !v.is_empty() && !e.is_empty() => L::Both, Some((v, _)) => if v.is_empty() { L::En } else { L::Vi }, None => if w.is_ascii() { L::En } else { L::Vi } }
        }).collect();
        let base = if lang.contains(&L::Vi) { L::Vi } else { L::En };
        let mut i = 0;
        while i < words.len() {
            if lang[i] != L::Both { i += 1; continue }
            let from = i;
            while i < words.len() && lang[i] == L::Both { i += 1 }
            let scan = |k: &mut dyn Iterator<Item = usize>| { let mut d = 0; for k in k { if lang[k] == L::Mark { if words[k] != "," { return None } continue } d += 1; if lang[k] != L::Both { return Some((d, lang[k])) } } None };
            let (l, r) = (scan(&mut (0..from).rev()), scan(&mut (i..words.len())));
            let to = match (l, r) {
                (Some(l), Some(r)) if l.0 == r.0 => if (l.1 == L::En || r.1 == L::En) && !words[from..i].iter().all(|w| w.chars().count() == 1) { L::En } else { r.1 },
                (Some(l), Some(r)) => if r.0 < l.0 { r.1 } else { l.1 },
                (l, r) => l.or(r).map_or(base, |x| x.1),
            };
            lang[from..i].fill(to);
        }
        let mut o = String::new();
        for (w, l) in words.iter().zip(lang) {
            if l == L::Mark { o += w; continue }
            if !o.is_empty() { o.push(' ') }
            let (en, bare) = (l == L::En, w.trim_start_matches('^'));
            if en && w == "a" { o.push('ɐ'); continue }
            o += &self.pick(bare, en).unwrap_or_else(|| self.split(bare, en));
        }
        o
    }
    /// Phiên âm thành số cho mô hình: chẻ theo cụm rồi ghép cặp byte.
    pub fn encode(&self, s: &str) -> Vec<u16> {
        let c: Vec<char> = s.chars().collect();
        let (mut o, mut i) = (vec![], 0);
        while i < c.len() {
            let from = i;
            let odd = |c: char| !c.is_alphabetic() && !c.is_numeric() && !c.is_whitespace();
            if c[i].is_alphabetic() || !c[i].is_numeric() && c.get(i + 1).is_some_and(|x| x.is_alphabetic()) { i += 1; while i < c.len() && c[i].is_alphabetic() { i += 1 } }
            else if c[i].is_numeric() { i += 1 }
            else if odd(c[i]) || c[i] == ' ' && c.get(i + 1).is_some_and(|x| odd(*x)) { i += 1; while i < c.len() && odd(c[i]) { i += 1 } }
            else { while i < c.len() && c[i].is_whitespace() { i += 1 } if i < c.len() && i - from > 1 { i -= 1 } }
            let mut p: Vec<String> = c[from..i].iter().collect::<String>().bytes().map(|b| letter(b).to_string()).collect();
            while let Some((_, k)) = (0..p.len().saturating_sub(1)).filter_map(|k| self.merges.get(&(p[k].clone(), p[k + 1].clone())).map(|r| (*r, k))).min() { let b = p.remove(k + 1); p[k] += &b }
            o.extend(p.iter().map(|x| self.ids.get(x).copied().unwrap_or(43)));
        }
        o
    }
}
/// Byte viết thành chữ theo cách của bộ mã GPT-2.
fn letter(b: u8) -> char {
    if matches!(b, 33..=126 | 161..=172 | 174..) { return b as char }
    char::from_u32(256 + (0..b).filter(|b| !matches!(b, 33..=126 | 161..=172 | 174..)).count() as u32).unwrap()
}
/// Chữ có dấu của tiếng khác về chữ gần nhất.
fn fold(s: &str) -> String { s.chars().map(|c| match c { 'ä' | 'å' => 'a', 'ö' | 'ø' | 'ő' => 'o', 'ü' | 'ű' => 'u', 'ë' => 'e', 'ï' => 'i', 'ç' | 'č' => 'c', 'ñ' => 'n', 'š' => 's', 'ž' => 'z', 'Ä' | 'Å' => 'A', 'Ö' | 'Ø' => 'O', 'Ü' => 'U', 'Š' => 'S', 'Ž' => 'Z', c => c }).collect() }
/// Số nguyên tiếng Anh.
fn english_count(n: u64) -> String {
    const S: [&str; 20] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"];
    const T: [&str; 10] = ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
    let join = |a: String, b: u64| if b > 0 { format!("{a} {}", english_count(b)) } else { a };
    match n {
        0..=19 => S[n as usize].into(),
        20..=99 => join(T[n as usize / 10].into(), n % 10),
        100..=999 => join(format!("{} hundred", S[n as usize / 100]), n % 100),
        _ => { let (k, w) = if n < 1_000_000 { (1000, "thousand") } else if n < 1_000_000_000 { (1_000_000, "million") } else { (1_000_000_000, "billion") }; join(format!("{} {w}", english_count(n / k)), n % k) }
    }
}
fn english_number(s: &str) -> String {
    let s = s.replace(',', "");
    let (a, b) = s.split_once('.').unwrap_or((&s, ""));
    let a = a.parse().map_or_else(|_| a.bytes().map(|c| english_count((c - b'0') as u64)).collect::<Vec<_>>().join(" "), english_count);
    if b.is_empty() { a } else { format!("{a} point {}", b.split('.').map(|g| g.bytes().map(|c| english_count((c - b'0') as u64)).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join(" point ")) }
}
fn digits(s: &str) -> usize { s.bytes().filter(u8::is_ascii_digit).count() }
fn suffix(s: &str) -> Option<&'static str> { Some(match s { "com" => "com", "vn" => "vê nờ", "net" => "nét", "org" => "o rờ gờ", "edu" => "ê đu", "gov" => "gờ o vê", "io" => "i ô", _ => return None }) }
/// Có dạng một tiếng Việt không.
fn syllable(s: &str) -> bool {
    let vowel = |c: char| "aáàảãạăắằẳẵặâấầẩẫậeéèẻẽẹêếềểễệiíìỉĩịoóòỏõọôốồổỗộơớờởỡợuúùủũụưứừửữựyýỳỷỹỵ".contains(c);
    let on = ["ngh", "ng", "nh", "ch", "gh", "gi", "kh", "ph", "th", "tr", "qu", "b", "c", "d", "đ", "g", "h", "k", "l", "m", "n", "p", "q", "r", "s", "t", "v", "x"];
    let r = on.iter().find_map(|o| s.strip_prefix(o).filter(|r| r.starts_with(vowel))).unwrap_or(s);
    let coda = r.trim_start_matches(vowel);
    coda.len() < r.len() && matches!(coda, "" | "c" | "ch" | "m" | "n" | "ng" | "nh" | "p" | "t")
}
/// Bỏ dấu Markdown: tiêu đề, gạch đầu dòng, đậm nghiêng, mã, liên kết.
fn plain(t: &str) -> String {
    let l = t.trim_start();
    let l = Some(l.trim_start_matches(['#', '>'])).filter(|r| r.starts_with(' ')).map_or(l, str::trim_start);
    let l = ["- ", "* ", "+ "].iter().find_map(|b| l.strip_prefix(b)).unwrap_or(l);
    let mut s = l.replace("**", "").replace("__", "").replace("~~", "").replace('`', "");
    while let Some(m) = s.find("](") {
        let (Some(a), Some(b)) = (s[..m].rfind('['), s[m..].find(')')) else { break };
        s = format!("{}{}{}", &s[..a], &s[a + 1..m], &s[m + b + 1..]);
    }
    // *nghiêng*
    let mut o = String::new();
    let c: Vec<char> = s.chars().collect();
    for (i, x) in c.iter().enumerate() {
        let side = |k: Option<&char>| k.is_some_and(|c| !c.is_whitespace());
        if *x == '*' && side(c.get(i + 1)) != side(i.checked_sub(1).and_then(|k| c.get(k))) { continue }
        o.push(*x);
    }
    o
}
/// Chốt dấu cuối: câu ngắn luôn hết bằng dấu chấm, câu dài thì chỉ thêm khi thiếu.
pub fn finish(w: &mut Vec<String>) {
    // Mẩu một hai từ ở giữa ("3.") chỉ nghỉ nhẹ.
    let mut n = 0;
    for i in 0..w.len() { if w[i] == "." { if (1..=2).contains(&n) && i + 1 < w.len() { w[i] = ",".into() } n = 0 } else if !is_mark(&w[i]) { n += 1 } }
    if w.iter().filter(|x| !is_mark(x)).count() <= 4 { while w.last().is_some_and(|x| is_mark(x)) { w.pop(); } }
    if w.last().is_some_and(|x| !is_mark(x)) { w.push(".".into()) }
}
/// Số khung nhiều nhất hợp lý cho chuỗi phiên âm, để giọng không nói thêm.
pub fn longest(p: &str) -> usize {
    let n = p.chars().count();
    let cap = 24 + 2 * n;
    let mut syl = 0;
    for w in p.split_whitespace().filter(|w| w.chars().any(char::is_alphabetic)) {
        let (mut g, mut inside, mut cons) = (0, false, true);
        for c in w.chars() {
            if "aeiouyæɐɑɒɔəɘɛɜɤɯɵøœʉʊʌɪɨɚɝᵻᵿ".contains(c) { if !inside && cons { g += 1 } (inside, cons) = (true, false) }
            else if "ːˈˌ".contains(c) || c.is_ascii_digit() { if "ˈˌ".contains(c) && g > 0 { (inside, cons) = (false, true) } else { inside = false } }
            else { (inside, cons) = (false, true) }
        }
        syl += g.max(1);
    }
    let syl = syl.max(1);
    if syl <= 4 && n <= 24 * syl { cap.min(13 + 5 * (syl - 1)) } else { cap }.min(300)
}

#[cfg(test)]
mod tests { use super::*;
    /// Đọc từng dòng của `PHONE_IN`, ghi từ, phiên âm, mã và trần khung ra `PHONE_OUT` để so với bản gốc.
    #[test] #[ignore] fn dumps() {
        let p = Phones::load(&std::fs::read_to_string(std::env::var("PHONE_TOK").unwrap()).unwrap()).unwrap();
        let o: Vec<String> = std::fs::read_to_string(std::env::var("PHONE_IN").unwrap()).unwrap().lines().map(|l| {
            let mut w = p.words(l);
            let shown = w.join(" ");
            finish(&mut w);
            let s = p.phones(&w);
            format!("{shown}\t{s}\t{:?}\t{}", p.encode(&s), longest(&s))
        }).collect();
        std::fs::write(std::env::var("PHONE_OUT").unwrap(), o.join("\n")).unwrap();
    }
}
