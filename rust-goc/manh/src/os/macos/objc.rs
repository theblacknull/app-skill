//! Gọi thẳng Objective-C và các khung có sẵn của macOS, không cần crate nào.
#![allow(non_upper_case_globals)]
use std::ffi::{c_char, c_void, CString};
pub type Id = *mut c_void;
pub type Sel = *const c_void;
#[repr(C)] #[derive(Clone, Copy, Default, Debug)] pub struct Pt { pub x: f64, pub y: f64 }
#[repr(C)] #[derive(Clone, Copy, Default, Debug)] pub struct Rect { pub x: f64, pub y: f64, pub w: f64, pub h: f64 }
#[repr(C)] #[derive(Clone, Copy, Debug)] pub struct Range { pub at: usize, pub n: usize }
pub const NONE: usize = isize::MAX as usize;

#[link(name = "objc")] extern "C" {
    fn objc_getClass(n: *const c_char) -> Id;
    fn sel_registerName(n: *const c_char) -> Sel;
    fn sel_getName(s: Sel) -> *const c_char;
    pub fn objc_msgSend();
    #[cfg(target_arch = "x86_64")] fn objc_msgSend_stret();
    fn objc_allocateClassPair(sup: Id, n: *const c_char, extra: usize) -> Id;
    fn objc_registerClassPair(c: Id);
    fn class_addMethod(c: Id, s: Sel, f: *const c_void, types: *const c_char) -> bool;
    fn class_addProtocol(c: Id, p: Id) -> bool;
    fn objc_getProtocol(n: *const c_char) -> Id;
    pub fn objc_autoreleasePoolPush() -> Id;
    pub fn objc_autoreleasePoolPop(p: Id);
}
#[link(name = "CoreFoundation", kind = "framework")] extern "C" {
    fn CFStringCreateWithBytes(a: *const c_void, b: *const u8, n: isize, enc: u32, ext: bool) -> Id;
    pub fn CFDataCreate(a: *const c_void, b: *const u8, n: isize) -> Id;
    pub fn CFRelease(p: Id);
    pub fn CFLocaleCopyPreferredLanguages() -> Id;
    pub fn CFUserNotificationDisplayAlert(t: f64, flags: usize, icon: *const c_void, sound: *const c_void, loc: *const c_void, head: Id, msg: Id, yes: Id, no: Id, other: *const c_void, r: *mut usize) -> i32;
}
#[link(name = "CoreGraphics", kind = "framework")] extern "C" {
    pub static kCGColorSpaceSRGB: Id;
    pub fn CGColorSpaceCreateWithName(n: Id) -> Id;
    pub fn CGDataProviderCreateWithCFData(d: Id) -> Id;
    pub fn CGImageCreate(w: usize, h: usize, bits: usize, px: usize, row: usize, space: Id, info: u32, p: Id, dec: *const f64, smooth: bool, intent: i32) -> Id;
}
#[link(name = "AppKit", kind = "framework")] extern "C" { pub static NSPasteboardTypeString: Id; pub static NSDefaultRunLoopMode: Id; }
#[link(name = "QuartzCore", kind = "framework")] extern "C" {}
#[link(name = "Foundation", kind = "framework")] extern "C" {}

pub fn class(n: &str) -> Id { unsafe { objc_getClass(CString::new(n).unwrap().as_ptr()) } }
pub fn sel(n: &str) -> Sel { unsafe { sel_registerName(CString::new(n).unwrap().as_ptr()) } }
pub fn sel_name(s: Sel) -> String { if s.is_null() { String::new() } else { unsafe { std::ffi::CStr::from_ptr(sel_getName(s)) }.to_string_lossy().into_owned() } }
/// Gửi một lời nhắn: `msg!(đối tượng, "tên:" => kiểu trả về; tham số: kiểu, ...)`. Kiểu phải đúng như tài liệu của Apple.
macro_rules! msg {
    ($o:expr, $n:literal => $r:ty $(; $($a:expr => $t:ty),*)?) => { std::mem::transmute::<unsafe extern "C" fn(), unsafe extern "C" fn(Id, Sel $($(, $t)*)?) -> $r>(objc_msgSend)($o, sel($n) $($(, $a)*)?) };
}
pub(super) use msg;
/// Lời nhắn trả về khung chữ nhật: máy Intel cần đường riêng cho kiểu lớn.
pub unsafe fn rect(o: Id, n: &str) -> Rect {
    #[cfg(target_arch = "x86_64")] { let mut r = Rect::default(); std::mem::transmute::<unsafe extern "C" fn(), unsafe extern "C" fn(*mut Rect, Id, Sel)>(objc_msgSend_stret)(&mut r, o, sel(n)); r }
    #[cfg(not(target_arch = "x86_64"))] { std::mem::transmute::<unsafe extern "C" fn(), unsafe extern "C" fn(Id, Sel) -> Rect>(objc_msgSend)(o, sel(n)) }
}
/// Chuỗi của macOS; tự trả lại bộ nhớ khi hết lượt.
pub fn cfstr(s: &str) -> Id { unsafe { let p = CFStringCreateWithBytes(std::ptr::null(), s.as_ptr(), s.len() as isize, 0x0800_0100, false); msg!(p, "autorelease" => Id) } }
/// Chữ trong NSString hoặc NSAttributedString.
pub unsafe fn string(o: Id) -> String {
    if o.is_null() { return String::new() }
    let o = if msg!(o, "isKindOfClass:" => bool; class("NSAttributedString") => Id) { msg!(o, "string" => Id) } else { o };
    let p = msg!(o, "UTF8String" => *const c_char);
    if p.is_null() { String::new() } else { std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned() }
}
/// Tạo lớp con với các hàm viết bằng Rust. Mỗi hàm: tên, con trỏ, mã kiểu của Objective-C.
pub unsafe fn subclass(name: &str, sup: &str, protocol: Option<&str>, f: &[(&str, *const c_void, &str)]) -> Id {
    let c = objc_allocateClassPair(class(sup), CString::new(name).unwrap().as_ptr(), 0);
    for (n, p, t) in f { class_addMethod(c, sel(n), *p, CString::new(*t).unwrap().as_ptr()); }
    if let Some(p) = protocol { class_addProtocol(c, objc_getProtocol(CString::new(p).unwrap().as_ptr())); }
    objc_registerClassPair(c);
    c
}
