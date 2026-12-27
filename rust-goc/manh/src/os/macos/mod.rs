//! Phần riêng của macOS.
mod objc;
mod window;
pub mod place;
pub use window::{host, run, system};
use super::unix::home;
use std::{ffi::c_void, path::PathBuf};

pub const PACK: &str = "-macos.zip";
pub fn data_dir() -> PathBuf { home().join("Library/Application Support").join(crate::ID) }
/// Phông thứ `i` (chữ chính, chữ Trung, ký hiệu, emoji), xếp theo thứ tự nên dùng. Bộ đọc phông chỉ đọc được đường viền TrueType nên không dùng PingFang.
pub fn font_files(bold: bool, i: usize) -> Vec<PathBuf> {
    const NAMES: [[&[&str]; 4]; 2] = [
        [&["Supplemental/Arial.ttf", "SFNS.ttf"], &["STHeiti Light.ttc", "Supplemental/Arial Unicode.ttf"], &["Apple Symbols.ttf", "Supplemental/Arial Unicode.ttf"], &["Supplemental/Arial Unicode.ttf"]],
        [&["Supplemental/Arial Bold.ttf", "SFNS.ttf"], &["STHeiti Medium.ttc", "Supplemental/Arial Unicode.ttf"], &["Apple Symbols.ttf", "Supplemental/Arial Unicode.ttf"], &["Supplemental/Arial Unicode.ttf"]],
    ];
    NAMES[bold as usize][i].iter().map(|n| PathBuf::from("/System/Library/Fonts").join(n)).collect()
}

type Ref = *mut c_void;
#[link(name = "Security", kind = "framework")] extern "C" {
    fn SecKeychainAddGenericPassword(k: Ref, sn: u32, s: *const u8, an: u32, a: *const u8, n: u32, p: *const u8, item: *mut Ref) -> i32;
    fn SecKeychainFindGenericPassword(k: Ref, sn: u32, s: *const u8, an: u32, a: *const u8, n: *mut u32, p: *mut Ref, item: *mut Ref) -> i32;
    fn SecKeychainItemFreeContent(l: Ref, p: Ref) -> i32;
    fn SecKeychainItemDelete(i: Ref) -> i32;
}
#[link(name = "CoreFoundation", kind = "framework")] extern "C" { fn CFRelease(p: Ref); }
/// Khoá nằm trong Keychain; trong tệp của app chỉ có tên ngẫu nhiên để tìm lại nó.
pub fn crypt(d: &mut [u8], open: bool) -> Option<Vec<u8>> { unsafe {
    let (s, z) = (crate::ID.as_bytes(), std::ptr::null_mut());
    if !open {
        let mut name = [0u8; 16];
        std::io::Read::read_exact(&mut std::fs::File::open("/dev/urandom").ok()?, &mut name).ok()?;
        let a: String = name.iter().map(|b| format!("{b:02x}")).collect();
        return (SecKeychainAddGenericPassword(z, s.len() as u32, s.as_ptr(), 32, a.as_ptr(), d.len() as u32, d.as_ptr(), std::ptr::null_mut()) == 0).then(|| name.to_vec());
    }
    if d.len() != 16 { return None }
    let a: String = d.iter().map(|b| format!("{b:02x}")).collect();
    let (mut n, mut p) = (0, z);
    if SecKeychainFindGenericPassword(z, s.len() as u32, s.as_ptr(), 32, a.as_ptr(), &mut n, &mut p, std::ptr::null_mut()) != 0 { return None }
    let b = std::slice::from_raw_parts_mut(p as *mut u8, n as usize);
    let r = b.to_vec();
    for x in b { std::ptr::write_volatile(x, 0) }
    SecKeychainItemFreeContent(z, p);
    Some(r)
} }
/// Bỏ mọi khoá của app khi gỡ.
fn forget() { unsafe { for _ in 0..1000 { let (s, mut i) = (crate::ID.as_bytes(), std::ptr::null_mut()); if SecKeychainFindGenericPassword(std::ptr::null_mut(), s.len() as u32, s.as_ptr(), 0, std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut(), &mut i) != 0 { break } let bad = SecKeychainItemDelete(i) != 0; CFRelease(i); if bad { break } } } }
