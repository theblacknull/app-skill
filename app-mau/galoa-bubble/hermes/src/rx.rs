//! Biểu thức tìm kiếm nhỏ: . * + ? {} [] () | ^ $ \d \w \s \b và dạng lười. Luôn không phân biệt hoa thường.
enum N { Char(char), Any, Set(bool, Vec<(char, char)>), Start, End, Edge(bool), Group(Vec<Vec<N>>), Many(Box<N>, usize, usize, bool) }
pub struct Rx(Vec<Vec<N>>);
struct P<'a> { c: std::iter::Peekable<std::str::Chars<'a>>, depth: u8 }
fn low(c: char) -> char { c.to_lowercase().next().unwrap_or(c) }
fn class(c: char) -> Option<(bool, Vec<(char, char)>)> {
    Some(match c { 'd' | 'D' => (c == 'D', vec![('0', '9')]), 's' | 'S' => (c == 'S', vec![(' ', ' '), ('\t', '\r')]), 'w' | 'W' => (c == 'W', vec![('0', '9'), ('a', 'z'), ('_', '_'), ('\u{c0}', '\u{24f}'), ('\u{1ea0}', '\u{1ef9}')]), _ => return None })
}
impl P<'_> {
    fn alts(&mut self) -> Result<Vec<Vec<N>>, String> {
        self.depth += 1;
        if self.depth > 20 { return Err("too deep".into()) }
        let mut o = vec![vec![]];
        while let Some(&c) = self.c.peek() {
            if c == ')' { break }
            self.c.next();
            let n = match c {
                '|' => { o.push(vec![]); continue }
                '.' => N::Any, '^' => N::Start, '$' => N::End,
                '(' => { if self.c.peek() == Some(&'?') { self.c.next(); if self.c.next() != Some(':') { return Err("only (?:…) groups".into()) } } let g = self.alts()?; if self.c.next() != Some(')') { return Err("missing )".into()) } N::Group(g) }
                '[' => self.set()?,
                '\\' => match self.c.next().ok_or("trailing \\")? { 'b' => N::Edge(true), 'B' => N::Edge(false), 'n' => N::Char('\n'), 't' => N::Char('\t'), e => class(e).map_or(N::Char(low(e)), |(n, s)| N::Set(n, s)) },
                '*' | '+' | '?' => return Err(format!("nothing to repeat before {c}")),
                c => N::Char(low(c)),
            };
            let (a, b) = match self.c.peek() { Some('*') => (0, usize::MAX), Some('+') => (1, usize::MAX), Some('?') => (0, 1), Some('{') => {
                let s: String = self.c.clone().skip(1).take_while(|c| *c != '}').collect();
                let r = s.split_once(',').map_or_else(|| s.parse().ok().map(|n| (n, n)), |(a, b)| Some((a.parse().ok()?, if b.is_empty() { usize::MAX } else { b.parse().ok()? })));
                match r { Some(r) => { for _ in 0..=s.chars().count() { self.c.next(); } r } None => { o.last_mut().unwrap().push(n); continue } }
            } _ => { o.last_mut().unwrap().push(n); continue } };
            self.c.next();
            let lazy = self.c.next_if_eq(&'?').is_some();
            o.last_mut().unwrap().push(N::Many(Box::new(n), a, b, lazy));
        }
        self.depth -= 1;
        Ok(o)
    }
    fn set(&mut self) -> Result<N, String> {
        let not = self.c.next_if_eq(&'^').is_some();
        let (mut v, mut first) = (vec![], true);
        loop {
            let c = self.c.next().ok_or("missing ]")?;
            if c == ']' && !first { return Ok(N::Set(not, v)) }
            first = false;
            let a = if c == '\\' { let e = self.c.next().ok_or("missing ]")?; if let Some((false, s)) = class(e) { v.extend(s); continue } match e { 'n' => '\n', 't' => '\t', e => e } } else { c };
            let mut it = self.c.clone();
            if it.next() == Some('-') && it.peek().is_some_and(|c| *c != ']') { self.c.next(); let b = self.c.next().unwrap(); v.push((low(a), low(b))) } else { v.push((low(a), low(a))) }
        }
    }
}
struct M<'a> { t: &'a [char], left: usize }
impl M<'_> {
    fn one(&self, n: &N, i: usize) -> bool { let Some(&c) = self.t.get(i) else { return false }; match n { N::Char(x) => *x == c, N::Any => true, N::Set(not, v) => v.iter().any(|(a, b)| *a <= c && c <= *b) != *not, _ => false } }
    fn seq(&mut self, s: &[N], i: usize, k: &mut dyn FnMut(&mut Self, usize) -> bool) -> bool {
        // Giới hạn số bước để mẫu xấu không làm treo máy.
        if self.left == 0 { return false }
        self.left -= 1;
        let Some((n, rest)) = s.split_first() else { return k(self, i) };
        let word = |i: Option<&char>| i.is_some_and(|c| c.is_alphanumeric() || *c == '_');
        match n {
            N::Start => i == 0 && self.seq(rest, i, k),
            N::End => i == self.t.len() && self.seq(rest, i, k),
            N::Edge(y) => (word(i.checked_sub(1).and_then(|j| self.t.get(j))) != word(self.t.get(i))) == *y && self.seq(rest, i, k),
            N::Group(g) => g.iter().any(|a| self.seq(a, i, &mut |m, j| m.seq(rest, j, k))),
            N::Many(x, a, b, lazy) if matches!(**x, N::Char(_) | N::Any | N::Set(..)) => {
                let mut n = 0;
                if *lazy { loop { if n >= *a && self.seq(rest, i + n, k) { return true } if n >= *b || !self.one(x, i + n) { return false } n += 1 } }
                while n < *b && self.one(x, i + n) { n += 1 }
                loop { if n < *a { return false } if self.seq(rest, i + n, k) { return true } if n == 0 { return false } n -= 1 }
            }
            N::Many(x, a, b, _) => self.many(x, *a, *b, rest, i, k),
            x => self.one(x, i) && self.seq(rest, i + 1, k),
        }
    }
    fn many(&mut self, x: &N, a: usize, b: usize, rest: &[N], i: usize, k: &mut dyn FnMut(&mut Self, usize) -> bool) -> bool {
        if b > 0 && self.seq(std::slice::from_ref(x), i, &mut |m, j| j > i && m.many(x, a.saturating_sub(1), if b == usize::MAX { b } else { b - 1 }, rest, j, k)) { return true }
        a == 0 && self.seq(rest, i, k)
    }
}
impl Rx {
    pub fn new(s: &str) -> Result<Rx, String> { let mut p = P { c: s.chars().peekable(), depth: 0 }; let a = p.alts()?; if p.c.next().is_some() { return Err("unexpected )".into()) } Ok(Rx(a)) }
    pub fn find(&self, line: &str) -> bool {
        let t: Vec<char> = line.chars().take(5000).map(low).collect();
        let mut m = M { t: &t, left: 200_000 };
        (0..=t.len()).any(|i| self.0.iter().any(|a| m.seq(a, i, &mut |_, _| true)))
    }
}
/// Mẫu tên tệp: * ? và **.
pub fn glob(p: &str, name: &str) -> bool {
    let mut r = String::from("^");
    let p = p.replace('\\', "/").replace("**/", "\u{1}");
    for c in p.chars() { match c { '\u{1}' => r += "(?:.*/)?", '*' => r += "[^/]*", '?' => r += "[^/]", c if c.is_alphanumeric() || c == '/' || c == '\u{2}' => r.push(c), c => { r.push('\\'); r.push(c) } } }
    let name = name.replace('\\', "/");
    Rx::new(&(r + "$")).is_ok_and(|x| x.find(&name) || !p.contains(['/', '\u{1}']) && x.find(name.rsplit('/').next().unwrap_or("")))
}
#[cfg(test)]
mod tests { use super::*;
    #[test] fn matches() {
        for (r, s, y) in [("fn \\w+\\(", "pub fn main()", true), ("^a.*c$", "abbc", true), ("^a.*c$", "abbd", false), ("(ab|cd)+x", "zzabcdx", true), ("[^0-9]{3}", "12ab3", false), ("a{2,3}b", "caab", true), ("\\bvoi\\b", "con VOI to", true), ("\\bvoi\\b", "voice", false), ("a.*?b", "xxab", true), ("\\d+\\.\\d", "v1.2", true), ("x|", "", true), ("Đậm", "in đậm", true)] { assert_eq!(Rx::new(r).unwrap().find(s), y, "{r} {s}") }
        for r in ["(", ")", "*a", "[a", "\\"] { assert!(Rx::new(r).is_err(), "{r}") }
        let t = std::time::Instant::now(); Rx::new("(a+)+$").unwrap().find(&("a".repeat(40) + "b")); assert!(t.elapsed().as_secs() < 3);
        assert!(glob("*.rs", "src/a.rs") && glob("src/**/*.rs", "src/x/y/a.rs") && !glob("*.rs", "a.rsx") && glob("a?.txt", "ab.txt"));
    }
}
