//! Bàn phím và cỡ của cửa sổ lệnh.
use super::{super::K, api::*};
use std::sync::Mutex;

fn input() -> H { unsafe { GetStdHandle(-10i32 as u32) } }
pub struct Con { was_in: u32, was_out: u32 }
impl Con {
    /// None khi chữ đến từ ống chứ không phải bàn phím.
    pub fn new() -> Option<Con> { unsafe {
        let (i, o, mut a, mut b) = (input(), GetStdHandle(-11i32 as u32), 0, 0);
        SetConsoleOutputCP(65001); SetConsoleCP(65001);
        if GetConsoleMode(o, &mut b) != 0 { SetConsoleMode(o, b | 5); }
        if GetConsoleMode(i, &mut a) == 0 || b == 0 { return None }
        // Tắt xử lý Ctrl+C và chọn chữ nhanh; tự đọc từng phím.
        SetConsoleMode(i, 0x80);
        SetConsoleCtrlHandler(None, 1);
        Some(Con { was_in: a, was_out: b })
    } }
    pub fn loose(&self) { unsafe { SetConsoleMode(input(), self.was_in | 0x80); } }
    pub fn tight(&self) { unsafe { SetConsoleMode(input(), 0x80); } }
}
impl Drop for Con { fn drop(&mut self) { unsafe { SetConsoleMode(input(), self.was_in); SetConsoleMode(GetStdHandle(-11i32 as u32), self.was_out); } } }
/// Phím kế tiếp nếu có. Dán chữ thì các phím đến dồn, khi đó Enter là xuống dòng.
pub fn key() -> Option<K> { unsafe {
    static HIGH: Mutex<u16> = Mutex::new(0);
    loop {
        let mut n = 0;
        if GetNumberOfConsoleInputEvents(input(), &mut n) == 0 || n == 0 { return None }
        let mut r = KEYREC::default();
        if ReadConsoleInputW(input(), &mut r, 1, &mut n) == 0 { return None }
        // Alt+số gửi chữ khi nhả phím Alt.
        if r.kind != 1 || r.down == 0 && !(r.vk == 18 && r.ch != 0) { continue }
        let (ctrl, alt, shift) = (r.ctrl & 12 != 0, r.ctrl & 3 != 0, r.ctrl & 16 != 0);
        return Some(match r.vk {
            13 => { let mut m = 0; GetNumberOfConsoleInputEvents(input(), &mut m); if alt || shift || ctrl || m > 2 { K::Line } else { K::Enter } }
            8 if ctrl => K::KillWord, 8 => K::Back, 46 => K::Del, 37 => K::Left, 39 => K::Right, 38 => K::Up, 40 => K::Down, 36 => K::Home, 35 => K::End, 9 => K::Tab, 27 => K::Esc,
            _ => match r.ch {
                0 => continue, 1 => K::Home, 3 => K::Int, 4 => K::Eof, 5 => K::End, 8 => K::Back, 10 => K::Line, 13 => K::Enter, 21 => K::KillLine, 23 => K::KillWord, 27 => K::Esc, 9 => K::Tab,
                c if c < 32 => continue,
                c @ 0xD800..=0xDBFF => { *HIGH.lock().unwrap() = c; continue }
                c @ 0xDC00..=0xDFFF => { let h = std::mem::take(&mut *HIGH.lock().unwrap()); match char::decode_utf16([h, c]).next() { Some(Ok(c)) => K::Char(c), _ => continue } }
                c => K::Char(char::from_u32(c as u32).unwrap_or('?')),
            },
        });
    }
} }
pub fn cols() -> usize { let mut s = SCREEN::default(); if unsafe { GetConsoleScreenBufferInfo(GetStdHandle(-11i32 as u32), &mut s) } == 0 { return 80 } ((s.win[2] - s.win[0] + 1).max(20)) as usize }
/// Hiện hay giấu chữ đang gõ; false khi không có bàn phím thật.
pub fn echo(on: bool) -> bool { unsafe { let (h, mut m) = (input(), 0); GetConsoleMode(h, &mut m) != 0 && SetConsoleMode(h, if on { m | 4 } else { m & !4 }) != 0 } }
pub fn utf8() { unsafe { SetConsoleOutputCP(65001); } }
