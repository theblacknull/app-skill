//! Hai bộ màu. Mã vẽ chỉ dùng tên màu, không bao giờ ghi số màu.
use super::canvas::blend;
#[derive(Clone, Copy)]
pub struct Theme { /** Nền. */ pub bg: u32, /** Thẻ, ô nhập. */ pub card: u32, pub ink: u32, /** Chữ phụ. */ pub dim: u32, /** Vạch ngăn. */ pub line: u32, /** Rãnh công tắc tắt. */ pub off: u32, /** Danh sách nổi. */ pub pop: u32, /** Chuột ở trên. */ pub hover: u32, pub accent: u32, /** Công tắc bật. */ pub on: u32, pub red: u32, /** Chữ trên nền nhấn, nút tròn của công tắc. */ pub white: u32 }
pub const LIGHT: Theme = Theme { bg: 0xfff2f2f7, card: 0xffffffff, ink: 0xff000000, dim: 0xff8e8e93, line: 0xffe2e2e6, off: 0xffe9e9eb, pop: 0xffffffff, hover: 0x0f000000, accent: 0xff007aff, on: 0xff34c759, red: 0xffff3b30, white: 0xffffffff };
pub const DARK: Theme = Theme { bg: 0xff000000, card: 0xff1c1c1e, ink: 0xffffffff, dim: 0xff8e8e93, line: 0xff2f2f32, off: 0xff39393d, pop: 0xff2c2c2e, hover: 0x17ffffff, accent: 0xff0a84ff, on: 0xff30d158, red: 0xffff453a, white: 0xffffffff };
/// Bộ màu ở giữa lúc chuyển: 0 là sáng, 1 là tối.
pub fn at(t: f32) -> Theme {
    let (l, d, m) = (LIGHT, DARK, |a, b| blend(a, b, t));
    Theme { bg: m(l.bg, d.bg), card: m(l.card, d.card), ink: m(l.ink, d.ink), dim: m(l.dim, d.dim), line: m(l.line, d.line), off: m(l.off, d.off), pop: m(l.pop, d.pop), hover: m(l.hover, d.hover), accent: m(l.accent, d.accent), on: m(l.on, d.on), red: m(l.red, d.red), white: l.white }
}
