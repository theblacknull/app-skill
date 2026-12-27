//! Phần riêng của Linux.
mod window;
mod x11;
pub mod place;
pub use window::{host, run, system};
use super::unix::home;
use std::path::PathBuf;

pub const PACK: &str = if cfg!(target_arch = "aarch64") { "-linux-arm64.tar.gz" } else { "-linux.tar.gz" };
pub fn under(var: &str, or: &str) -> PathBuf { std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home().join(or)) }
pub fn data_dir() -> PathBuf { under("XDG_CONFIG_HOME", ".config").join(crate::ID) }
/// Linux không có kho khoá nào máy nào cũng có: khoá nằm trong tệp chỉ chủ máy đọc được (0600).
pub fn crypt(d: &mut [u8], _: bool) -> Option<Vec<u8>> { Some(d.to_vec()) }
/// Phông thứ `i` (chữ chính, chữ Trung, ký hiệu, emoji), xếp theo thứ tự nên dùng.
/// Bộ đọc phông chỉ đọc được đường viền TrueType, nên chữ Trung cần WenQuanYi hoặc Droid Fallback; Noto CJK dùng kiểu khác.
pub fn font_files(bold: bool, i: usize) -> Vec<PathBuf> {
    const NAMES: [[&[&str]; 4]; 2] = [
        [&["NotoSans-Regular.ttf", "OpenSans-Regular.ttf", "DejaVuSans.ttf", "LiberationSans-Regular.ttf", "FreeSans.ttf"], &["wqy-microhei.ttc", "wqy-zenhei.ttc", "DroidSansFallbackFull.ttf", "DroidSansFallback.ttf"], &["NotoSansSymbols2-Regular.ttf", "Symbola.ttf", "DejaVuSans.ttf"], &["NotoEmoji-Regular.ttf", "FreeSans.ttf"]],
        [&["NotoSans-SemiBold.ttf", "OpenSans-SemiBold.ttf", "NotoSans-Bold.ttf", "DejaVuSans-Bold.ttf", "LiberationSans-Bold.ttf", "FreeSansBold.ttf"], &["wqy-microhei.ttc", "wqy-zenhei.ttc", "DroidSansFallbackFull.ttf", "DroidSansFallback.ttf"], &["NotoSansSymbols2-Regular.ttf", "Symbola.ttf", "DejaVuSans-Bold.ttf"], &["NotoEmoji-Bold.ttf", "FreeSansBold.ttf"]],
    ];
    static ALL: std::sync::OnceLock<Vec<PathBuf>> = std::sync::OnceLock::new();
    fn walk(d: PathBuf, depth: u32, o: &mut Vec<PathBuf>) { for e in std::fs::read_dir(d).into_iter().flatten().flatten() { let p = e.path(); if p.is_dir() { if depth < 6 { walk(p, depth + 1, o) } } else { o.push(p) } } }
    let all = ALL.get_or_init(|| { let mut o = vec![]; for d in [home().join(".local/share/fonts"), "/usr/local/share/fonts".into(), "/usr/share/fonts".into()] { walk(d, 0, &mut o) } o });
    NAMES[bold as usize][i].iter().filter_map(|n| all.iter().find(|p| p.file_name().is_some_and(|f| f == *n))).cloned().collect()
}
