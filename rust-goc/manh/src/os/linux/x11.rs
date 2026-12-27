//! Khai báo tay các hàm X11 dùng tới. Nạp lúc chạy nên build không cần gói phát triển nào. Máy dùng Wayland chạy qua XWayland có sẵn.
#![allow(non_snake_case, clippy::type_complexity)]
use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void, CString};
pub type P = *mut c_void;
pub type Id = c_ulong;
extern "C" { fn dlopen(n: *const c_char, f: c_int) -> P; fn dlsym(h: P, n: *const c_char) -> P; }
macro_rules! x11 { ($($n:ident($($t:ty),* $(,)?) $(-> $r:ty)?;)*) => {
    pub struct X { $(pub $n: unsafe extern "C" fn($($t),*) $(-> $r)?,)* pub XCreateIC: unsafe extern "C" fn(P, ...) -> P }
    impl X { pub fn load() -> Option<X> { unsafe {
        let h = dlopen(c"libX11.so.6".as_ptr(), 2);
        if h.is_null() { return None }
        let f = |n: &str| { let p = dlsym(h, CString::new(n).unwrap().as_ptr()); (!p.is_null()).then_some(p) };
        Some(X { $($n: std::mem::transmute::<P, unsafe extern "C" fn($($t),*) $(-> $r)?>(f(stringify!($n))?),)* XCreateIC: std::mem::transmute::<P, unsafe extern "C" fn(P, ...) -> P>(f("XCreateIC")?) })
    } } }
} }
x11! {
    XOpenDisplay(*const c_char) -> P;
    XCloseDisplay(P) -> c_int;
    XDefaultScreen(P) -> c_int;
    XDefaultRootWindow(P) -> Id;
    XDefaultVisual(P, c_int) -> P;
    XDefaultDepth(P, c_int) -> c_int;
    XDisplayWidth(P, c_int) -> c_int;
    XDisplayHeight(P, c_int) -> c_int;
    XConnectionNumber(P) -> c_int;
    XMatchVisualInfo(P, c_int, c_int, c_int, *mut Visual) -> c_int;
    XCreateColormap(P, Id, P, c_int) -> Id;
    XCreateWindow(P, Id, c_int, c_int, c_uint, c_uint, c_uint, c_int, c_uint, P, c_ulong, *const Attrs) -> Id;
    XDestroyWindow(P, Id) -> c_int;
    XMapRaised(P, Id) -> c_int;
    XMoveWindow(P, Id, c_int, c_int) -> c_int;
    XResizeWindow(P, Id, c_uint, c_uint) -> c_int;
    XIconifyWindow(P, Id, c_int) -> c_int;
    XTranslateCoordinates(P, Id, Id, c_int, c_int, *mut c_int, *mut c_int, *mut Id) -> c_int;
    XCreateGC(P, Id, c_ulong, P) -> P;
    XCreateImage(P, P, c_uint, c_int, c_int, *const u32, c_uint, c_uint, c_int, c_int) -> P;
    XPutImage(P, Id, P, P, c_int, c_int, c_int, c_int, c_uint, c_uint) -> c_int;
    XFree(P) -> c_int;
    XFlush(P) -> c_int;
    XPending(P) -> c_int;
    XNextEvent(P, *mut Event) -> c_int;
    XFilterEvent(*mut Event, Id) -> c_int;
    XSendEvent(P, Id, c_int, c_long, *mut Event) -> c_int;
    XInternAtom(P, *const c_char, c_int) -> Id;
    XChangeProperty(P, Id, Id, Id, c_int, c_int, *const u8, c_int) -> c_int;
    XGetWindowProperty(P, Id, Id, c_long, c_long, c_int, Id, *mut Id, *mut c_int, *mut c_ulong, *mut c_ulong, *mut *mut u8) -> c_int;
    XDeleteProperty(P, Id, Id) -> c_int;
    XSetWMProtocols(P, Id, *mut Id, c_int) -> c_int;
    XSetWMNormalHints(P, Id, *const c_long);
    XSetClassHint(P, Id, *const [*const c_char; 2]) -> c_int;
    XStoreName(P, Id, *const c_char) -> c_int;
    XCreateFontCursor(P, c_uint) -> Id;
    XDefineCursor(P, Id, Id) -> c_int;
    XUngrabPointer(P, c_ulong) -> c_int;
    XResourceManagerString(P) -> *const c_char;
    XSetSelectionOwner(P, Id, Id, c_ulong) -> c_int;
    XGetSelectionOwner(P, Id) -> Id;
    XConvertSelection(P, Id, Id, Id, Id, c_ulong) -> c_int;
    XSetLocaleModifiers(*const c_char) -> *const c_char;
    XOpenIM(P, P, P, P) -> P;
    XSetICFocus(P);
    XUnsetICFocus(P);
    Xutf8LookupString(P, *mut Event, *mut u8, c_int, *mut c_ulong, *mut c_int) -> c_int;
    XLookupString(*mut Event, *mut u8, c_int, *mut c_ulong, P) -> c_int;
    XSetErrorHandler(extern "C" fn(P, P) -> c_int) -> P;
}
#[repr(C)] pub struct Visual { pub visual: P, pub id: c_ulong, pub screen: c_int, pub depth: c_int, pub class: c_int, pub masks: [c_ulong; 3], pub size: c_int, pub bits: c_int }
#[repr(C)] #[derive(Default)] pub struct Attrs { pub back_pix: Id, pub back: c_ulong, pub edge_pix: Id, pub edge: c_ulong, pub bit: c_int, pub win: c_int, pub store: c_int, pub planes: c_ulong, pub pixel: c_ulong, pub under: c_int, pub events: c_long, pub not: c_long, pub free: c_int, pub map: Id, pub cursor: Id }
/// Mọi loại sự kiện chung một vùng nhớ; đọc trường theo vị trí byte trong Xlib.h (máy 64 bit).
#[repr(C)] #[derive(Clone, Copy)] pub struct Event(pub [c_long; 24]);
impl Event {
    pub fn new(kind: i32) -> Event { let mut e = Event([0; 24]); e.put(0, kind); e }
    pub fn get<T: Copy>(&self, at: usize) -> T { assert!(at + size_of::<T>() <= 192); unsafe { ((self.0.as_ptr() as *const u8).add(at) as *const T).read_unaligned() } }
    pub fn put<T: Copy>(&mut self, at: usize, v: T) { assert!(at + size_of::<T>() <= 192); unsafe { ((self.0.as_mut_ptr() as *mut u8).add(at) as *mut T).write_unaligned(v) } }
}
