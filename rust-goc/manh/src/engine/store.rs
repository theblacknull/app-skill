//! Dữ liệu của app ở `%APPDATA%\<tên app>`. Ghi ra tệp tạm rồi đổi tên, nên mất điện giữa chừng cũng không hỏng tệp cũ.
use crate::{engine::json::{parse, V}, win::*};
use std::{fs, io, path::{Path, PathBuf}, ptr::{null, null_mut}};

pub fn dir() -> PathBuf { PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join(crate::ID) }
pub fn put(p: &Path, b: &[u8]) -> io::Result<()> { static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(()); let _one = ONE.lock(); if let Some(d) = p.parent() { fs::create_dir_all(d)? } let t = p.with_extension("tmp"); fs::write(&t, b)?; fs::rename(t, p) }
pub fn load(name: &str) -> V { fs::read_to_string(dir().join(name)).ok().and_then(|s| parse(&s)).unwrap_or_default() }
pub fn save(name: &str, v: &V) -> io::Result<()> { put(&dir().join(name), v.dump().as_bytes()) }

/// Mật khẩu, khoá API. Không in ra được (không có Debug, Display), không lưu thẳng ra JSON được, bỏ đi thì xoá khỏi bộ nhớ.
pub struct Secret(String);
impl Secret {
    pub fn new(s: String) -> Secret { Secret(s) }
    /// Chỉ gọi ngay chỗ gửi đi.
    pub fn open(&self) -> &str { &self.0 }
    /// Dạng cất được vào tệp: DPAPI, chỉ tài khoản Windows này mở được.
    pub fn lock(&self) -> Option<String> { crypt(self.0.as_bytes().to_vec(), false).map(|b| b.iter().map(|x| format!("{x:02x}")).collect()) }
    pub fn unlock(s: &str) -> Option<Secret> { let b: Option<Vec<u8>> = s.as_bytes().chunks(2).map(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok()).collect(); String::from_utf8(crypt(b?, true)?).ok().map(Secret) }
}
impl Drop for Secret { fn drop(&mut self) { wipe(unsafe { self.0.as_bytes_mut() }) } }
fn wipe(b: &mut [u8]) { for x in b { unsafe { std::ptr::write_volatile(x, 0) } } }
fn crypt(mut d: Vec<u8>, open: bool) -> Option<Vec<u8>> {
    unsafe {
        let (i, mut o, z) = (BLOB { len: d.len() as u32, p: d.as_mut_ptr() }, BLOB { len: 0, p: null_mut() }, null_mut());
        if if open { CryptUnprotectData(&i, z, z, z, z, 1, &mut o) } else { CryptProtectData(&i, null(), z, z, z, 1, &mut o) } == 0 { return None }
        let r = std::slice::from_raw_parts(o.p, o.len as usize).to_vec();
        wipe(std::slice::from_raw_parts_mut(o.p, o.len as usize));
        LocalFree(o.p as H);
        wipe(&mut d);
        Some(r)
    }
}
#[cfg(test)]
mod tests { use super::*;
    #[test] fn keeps_secrets() { let k = Secret::new("khoá 🔑".into()).lock().unwrap(); assert!(!k.contains("kho") && Secret::unlock(&k).unwrap().open() == "khoá 🔑" && Secret::unlock("zz").is_none() && Secret::unlock("00ff").is_none()) }
    #[test] fn replaces_whole_files() {
        let p = std::env::temp_dir().join(format!("{}-{}", crate::ID, std::process::id())).join("a.json");
        put(&p, b"1").unwrap(); put(&p, b"2").unwrap();
        assert_eq!((fs::read(&p).unwrap(), fs::read_dir(p.parent().unwrap()).unwrap().count()), (b"2".to_vec(), 1));
        fs::remove_dir_all(p.parent().unwrap()).unwrap();
    }
}
