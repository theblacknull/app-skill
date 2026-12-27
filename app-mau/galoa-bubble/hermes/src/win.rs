//! Khai báo tay các hàm Windows dùng tới, để không cần crate nào.
#![allow(clippy::upper_case_acronyms)]
use std::ffi::c_void;
pub type H = *mut c_void;
pub type P = *const u16;
#[repr(C)] pub struct BLOB { pub len: u32, pub p: *mut u8 }
#[repr(C)] #[derive(Clone, Copy, Default)] pub struct SYSTEMTIME { pub y: u16, pub mo: u16, pub dow: u16, pub d: u16, pub h: u16, pub mi: u16, pub s: u16, pub ms: u16 }
#[repr(C)] #[derive(Default)] pub struct JOBLIMIT { pub t1: i64, pub t2: i64, pub flags: u32, pub mn: usize, pub mx: usize, pub ap: u32, pub af: usize, pub pc: u32, pub sc: u32, pub io: [u64; 6], pub m: [usize; 4] }
/// Một sự kiện phím của cửa sổ lệnh (INPUT_RECORD, chỉ dùng phần phím).
#[repr(C)] #[derive(Clone, Copy, Default)] pub struct KEYREC { pub kind: u16, pub _p: u16, pub down: i32, pub repeat: u16, pub vk: u16, pub scan: u16, pub ch: u16, pub ctrl: u32 }
#[repr(C)] #[derive(Default)] pub struct SCREEN { pub size: [i16; 2], pub cur: [i16; 2], pub attr: u16, pub win: [i16; 4], pub max: [i16; 2] }
#[link(name = "kernel32")] extern "system" {
    pub fn LocalFree(p: H) -> H;
    pub fn GetLastError() -> u32;
    pub fn CreateJobObjectW(s: H, n: P) -> H;
    pub fn AssignProcessToJobObject(j: H, p: H) -> i32;
    pub fn SetInformationJobObject(j: H, c: i32, p: *const c_void, n: u32) -> i32;
    pub fn TerminateJobObject(j: H, c: u32) -> i32;
    pub fn CloseHandle(h: H) -> i32;
    pub fn SystemTimeToFileTime(s: *const SYSTEMTIME, f: *mut u64) -> i32;
    pub fn FileTimeToSystemTime(f: *const u64, s: *mut SYSTEMTIME) -> i32;
    pub fn SystemTimeToTzSpecificLocalTime(tz: H, u: *const SYSTEMTIME, l: *mut SYSTEMTIME) -> i32;
    pub fn TzSpecificLocalTimeToSystemTime(tz: H, l: *const SYSTEMTIME, u: *mut SYSTEMTIME) -> i32;
    pub fn GetOEMCP() -> u32;
    pub fn MultiByteToWideChar(cp: u32, f: u32, s: *const u8, n: i32, o: *mut u16, on: i32) -> i32;
    pub fn GetStdHandle(n: u32) -> H;
    pub fn GetConsoleMode(h: H, m: *mut u32) -> i32; pub fn SetConsoleMode(h: H, m: u32) -> i32;
    pub fn SetConsoleOutputCP(c: u32) -> i32; pub fn SetConsoleCP(c: u32) -> i32;
    pub fn ReadConsoleInputW(h: H, r: *mut KEYREC, n: u32, got: *mut u32) -> i32;
    pub fn GetNumberOfConsoleInputEvents(h: H, n: *mut u32) -> i32;
    pub fn GetConsoleScreenBufferInfo(h: H, i: *mut SCREEN) -> i32;
    pub fn CreateNamedPipeW(n: *const u16, open: u32, mode: u32, max: u32, out: u32, inp: u32, ms: u32, sa: H) -> H;
    pub fn ConnectNamedPipe(h: H, o: H) -> i32;
    pub fn SetConsoleCtrlHandler(f: Option<unsafe extern "system" fn(u32) -> i32>, add: i32) -> i32;
}
#[link(name = "crypt32")] extern "system" {
    pub fn CryptProtectData(i: *const BLOB, d: P, e: H, r: H, p: H, f: u32, o: *mut BLOB) -> i32;
    pub fn CryptUnprotectData(i: *const BLOB, d: H, e: H, r: H, p: H, f: u32, o: *mut BLOB) -> i32;
}
#[link(name = "bcrypt")] extern "system" { pub fn BCryptGenRandom(a: H, p: *mut u8, n: u32, f: u32) -> i32; }
#[link(name = "winhttp")] extern "system" {
    pub fn WinHttpOpen(a: P, t: u32, p: P, b: P, f: u32) -> H;
    pub fn WinHttpConnect(s: H, h: P, port: u16, r: u32) -> H;
    pub fn WinHttpOpenRequest(c: H, v: P, p: P, ver: P, r: P, a: H, f: u32) -> H;
    pub fn WinHttpSetTimeouts(h: H, a: i32, b: i32, c: i32, d: i32) -> i32;
    pub fn WinHttpSetOption(h: H, o: u32, p: *const c_void, n: u32) -> i32;
    pub fn WinHttpSendRequest(r: H, h: P, hn: u32, b: *const c_void, n: u32, t: u32, c: usize) -> i32;
    pub fn WinHttpReceiveResponse(r: H, x: H) -> i32;
    pub fn WinHttpQueryHeaders(r: H, l: u32, n: P, b: *mut c_void, bn: *mut u32, i: *mut u32) -> i32;
    pub fn WinHttpReadData(r: H, b: *mut u8, n: u32, got: *mut u32) -> i32;
    pub fn WinHttpCloseHandle(h: H) -> i32;
}
pub fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> { use std::os::windows::ffi::OsStrExt; s.as_ref().encode_wide().chain([0]).collect() }
