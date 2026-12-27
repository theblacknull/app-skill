//! Khai báo tay các hàm Windows dùng tới, để không cần crate nào.
#![allow(non_snake_case, clippy::upper_case_acronyms)]
use std::ffi::c_void;
pub type H = *mut c_void;
pub type P = *const u16;
pub type WndProc = unsafe extern "system" fn(H, u32, usize, isize) -> isize;
#[repr(C)] #[derive(Clone, Copy, Default)] pub struct GUID(pub u32, pub u16, pub u16, pub [u8; 8]);
#[repr(C)] #[derive(Clone, Copy, Default, Debug, PartialEq)] pub struct RECT { pub l: i32, pub t: i32, pub r: i32, pub b: i32 }
#[repr(C)] #[derive(Clone, Copy, Default)] pub struct POINT { pub x: i32, pub y: i32 }
#[repr(C)] pub struct MSG { pub h: H, pub m: u32, pub w: usize, pub l: isize, pub t: u32, pub p: POINT, pub x: u32 }
#[repr(C)] pub struct WNDCLASS { pub style: u32, pub proc: WndProc, pub ce: i32, pub we: i32, pub inst: H, pub icon: H, pub cursor: H, pub bg: H, pub menu: P, pub name: P }
#[repr(C)] pub struct TRACK { pub cb: u32, pub flags: u32, pub h: H, pub t: u32 }
#[repr(C)] pub struct MONITOR { pub cb: u32, pub all: RECT, pub work: RECT, pub flags: u32 }
#[repr(C)] pub struct BITMAPINFO { pub cb: u32, pub w: i32, pub h: i32, pub planes: u16, pub bits: u16, pub comp: u32, pub size: u32, pub x: i32, pub y: i32, pub used: u32, pub imp: u32, pub c: [u32; 1] }
#[repr(C)] pub struct OPENFILE { pub cb: u32, pub owner: H, pub inst: H, pub filter: P, pub cf: *mut u16, pub ncf: u32, pub fi: u32, pub file: *mut u16, pub nfile: u32, pub title: *mut u16, pub nt: u32, pub dir: P, pub cap: P, pub flags: u32, pub fo: u16, pub fe: u16, pub ext: P, pub data: isize, pub hook: H, pub tpl: P, pub pv: H, pub res: u32, pub fx: u32 }

#[repr(C)] pub struct WAVEFORMAT { pub tag: u16, pub ch: u16, pub rate: u32, pub bytes: u32, pub align: u16, pub bits: u16, pub more: u16 }
#[repr(C)] pub struct WAVEHDR { pub data: *mut i16, pub len: u32, pub got: u32, pub user: usize, pub flags: u32, pub loops: u32, pub next: H, pub res: usize }

#[link(name = "winmm")] extern "system" {
    pub fn waveInOpen(h: *mut H, id: u32, f: *const WAVEFORMAT, cb: usize, i: usize, fl: u32) -> u32; pub fn waveInClose(h: H) -> u32; pub fn waveInStart(h: H) -> u32; pub fn waveInReset(h: H) -> u32;
    pub fn waveInPrepareHeader(h: H, w: *mut WAVEHDR, n: u32) -> u32; pub fn waveInUnprepareHeader(h: H, w: *mut WAVEHDR, n: u32) -> u32; pub fn waveInAddBuffer(h: H, w: *mut WAVEHDR, n: u32) -> u32;
    pub fn waveOutOpen(h: *mut H, id: u32, f: *const WAVEFORMAT, cb: usize, i: usize, fl: u32) -> u32; pub fn waveOutClose(h: H) -> u32; pub fn waveOutReset(h: H) -> u32; pub fn waveOutPause(h: H) -> u32; pub fn waveOutRestart(h: H) -> u32;
    pub fn waveOutPrepareHeader(h: H, w: *mut WAVEHDR, n: u32) -> u32; pub fn waveOutUnprepareHeader(h: H, w: *mut WAVEHDR, n: u32) -> u32; pub fn waveOutWrite(h: H, w: *mut WAVEHDR, n: u32) -> u32;
}
#[link(name = "bcrypt")] extern "system" { pub fn BCryptHash(alg: usize, key: *const u8, nk: u32, p: *const u8, n: u32, out: *mut u8, no: u32) -> i32; }
#[link(name = "kernel32")] extern "system" { pub fn GlobalAlloc(f: u32, n: usize) -> H; pub fn GlobalLock(h: H) -> H; pub fn GlobalUnlock(h: H) -> i32; pub fn GetModuleHandleW(n: P) -> H; pub fn CreateFileMappingW(f: H, s: H, prot: u32, hi: u32, lo: u32, n: P) -> H; pub fn MapViewOfFile(m: H, access: u32, hi: u32, lo: u32, n: usize) -> H; pub fn UnmapViewOfFile(p: H) -> i32; pub fn CloseHandle(h: H) -> i32; }
#[link(name = "gdiplus")] extern "system" {
    pub fn GdiplusStartup(t: *mut usize, i: *const [usize; 3], o: H) -> i32; pub fn GdipLoadImageFromFile(f: P, i: *mut H) -> i32; pub fn GdipDisposeImage(i: H) -> i32;
    pub fn GdipGetImageWidth(i: H, w: *mut u32) -> i32; pub fn GdipGetImageHeight(i: H, h: *mut u32) -> i32; pub fn GdipImageRotateFlip(i: H, k: i32) -> i32;
    pub fn GdipGetPropertyItemSize(i: H, id: u32, n: *mut u32) -> i32; pub fn GdipGetPropertyItem(i: H, id: u32, n: u32, o: H) -> i32;
    pub fn GdipCreateBitmapFromScan0(w: i32, h: i32, row: i32, fmt: i32, p: H, o: *mut H) -> i32; pub fn GdipGetImageGraphicsContext(i: H, g: *mut H) -> i32; pub fn GdipDeleteGraphics(g: H) -> i32;
    pub fn GdipSetInterpolationMode(g: H, m: i32) -> i32; pub fn GdipSetPixelOffsetMode(g: H, m: i32) -> i32; pub fn GdipDrawImageRectI(g: H, i: H, x: i32, y: i32, w: i32, h: i32) -> i32;
    pub fn GdipCreateBitmapFromHBITMAP(b: H, p: H, o: *mut H) -> i32; pub fn GdipSaveImageToFile(i: H, f: P, k: *const GUID, e: H) -> i32;
}
#[link(name = "comdlg32")] extern "system" { pub fn GetOpenFileNameW(o: *mut OPENFILE) -> i32; pub fn GetSaveFileNameW(o: *mut OPENFILE) -> i32; }
#[link(name = "gdi32")] extern "system" {
    pub fn CreateFontW(h: i32, w: i32, e: i32, o: i32, wt: i32, i: u32, u: u32, s: u32, c: u32, op: u32, cp: u32, q: u32, pf: u32, n: P) -> H;
    pub fn AddFontMemResourceEx(p: *const u8, n: u32, z: H, got: *mut u32) -> H;
    pub fn GetTextMetricsW(d: H, m: *mut [i32; 16]) -> i32;
    pub fn CreateSolidBrush(c: u32) -> H; pub fn DeleteObject(o: H) -> i32; pub fn SelectObject(d: H, o: H) -> H;
    pub fn SetTextColor(d: H, c: u32) -> u32; pub fn SetBkColor(d: H, c: u32) -> u32; pub fn SetBkMode(d: H, m: i32) -> i32;
    pub fn CreateCompatibleDC(d: H) -> H;
    pub fn CreateDIBSection(d: H, i: *const BITMAPINFO, u: u32, bits: *mut *mut u32, s: H, o: u32) -> H;
    pub fn CreateRectRgn(l: i32, t: i32, r: i32, b: i32) -> H; pub fn CombineRgn(d: H, a: H, b: H, m: i32) -> i32;
}
#[link(name = "user32")] extern "system" {
    pub fn OpenClipboard(h: H) -> i32; pub fn CloseClipboard() -> i32; pub fn GetClipboardData(f: u32) -> H; pub fn EmptyClipboard() -> i32; pub fn SetClipboardData(f: u32, m: H) -> H; pub fn IsClipboardFormatAvailable(f: u32) -> i32;
   
    pub fn GetDC(h: H) -> H; pub fn ReleaseDC(h: H, d: H) -> i32; pub fn DrawTextW(d: H, s: P, n: i32, r: *mut RECT, f: u32) -> i32;
    pub fn SendMessageW(h: H, m: u32, w: usize, l: isize) -> isize; pub fn PostMessageW(h: H, m: u32, w: usize, l: isize) -> i32;
    pub fn CallWindowProcW(p: isize, h: H, m: u32, w: usize, l: isize) -> isize; pub fn SetWindowLongPtrW(h: H, i: i32, v: isize) -> isize; pub fn GetWindowLongPtrW(h: H, i: i32) -> isize;
    pub fn SetWindowTextW(h: H, t: P) -> i32; pub fn GetWindowTextW(h: H, b: *mut u16, n: i32) -> i32; pub fn GetWindowTextLengthW(h: H) -> i32;
    pub fn SetFocus(h: H) -> H; pub fn SetForegroundWindow(h: H) -> i32; pub fn GetKeyState(k: i32) -> i16; pub fn SetCapture(h: H) -> H; pub fn ReleaseCapture() -> i32;
    pub fn InvalidateRect(h: H, r: *const RECT, e: i32) -> i32; pub fn SetTimer(h: H, id: usize, ms: u32, p: H) -> usize; pub fn SetCursor(c: H) -> H; pub fn LoadCursorW(i: H, n: P) -> H; pub fn TrackMouseEvent(t: *mut TRACK) -> i32;
    pub fn SetProcessDpiAwarenessContext(v: isize) -> i32; pub fn GetDpiForWindow(h: H) -> u32;
    pub fn ClientToScreen(h: H, p: *mut POINT) -> i32; pub fn GetClientRect(h: H, r: *mut RECT) -> i32;
    pub fn MonitorFromPoint(p: POINT, f: u32) -> H; pub fn GetMonitorInfoW(m: H, i: *mut MONITOR) -> i32;
    pub fn UpdateLayeredWindow(h: H, d: H, at: *const POINT, size: *const POINT, src: H, from: *const POINT, key: u32, blend: *const [u8; 4], f: u32) -> i32;
    pub fn SetWindowRgn(h: H, r: H, redraw: i32) -> i32; pub fn SetWindowPos(h: H, a: H, x: i32, y: i32, w: i32, hh: i32, f: u32) -> i32;
    pub fn RegisterClassW(c: *const WNDCLASS) -> u16; pub fn CreateWindowExW(ex: u32, c: P, n: P, st: u32, x: i32, y: i32, w: i32, h: i32, p: H, m: H, i: H, l: H) -> H;
    pub fn DefWindowProcW(h: H, m: u32, w: usize, l: isize) -> isize; pub fn GetMessageW(m: *mut MSG, h: H, a: u32, b: u32) -> i32;
    pub fn TranslateMessage(m: *const MSG) -> i32; pub fn DispatchMessageW(m: *const MSG) -> isize; pub fn FindWindowW(c: P, n: P) -> H; pub fn MessageBoxW(h: H, t: P, c: P, f: u32) -> i32; pub fn PostQuitMessage(c: i32);
    pub fn ShowWindow(h: H, c: i32) -> i32; pub fn DestroyWindow(h: H) -> i32;
}
#[link(name = "shell32")] extern "system" { pub fn DragAcceptFiles(h: H, on: i32); pub fn DragQueryFileW(d: H, i: u32, b: *mut u16, n: u32) -> u32; pub fn DragFinish(d: H); pub fn ShellExecuteW(w: H, op: P, f: P, a: P, d: P, show: i32) -> H; pub fn SHGetKnownFolderPath(id: *const GUID, f: u32, t: H, out: *mut *mut u16) -> i32; pub fn SHChangeNotify(e: i32, f: u32, a: *const c_void, b: *const c_void); pub fn IsUserAnAdmin() -> i32; }
#[link(name = "advapi32")] extern "system" { pub fn RegSetKeyValueW(k: isize, s: P, n: P, t: u32, d: *const c_void, l: u32) -> i32; pub fn RegDeleteTreeW(k: isize, s: P) -> i32; }
#[link(name = "ole32")] extern "system" { pub fn CoInitializeEx(r: H, f: u32) -> i32; pub fn CoCreateInstance(c: *const GUID, o: H, ctx: u32, i: *const GUID, out: *mut H) -> i32; pub fn CoTaskMemFree(p: H); }

pub fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> { use std::os::windows::ffi::OsStrExt; s.as_ref().encode_wide().chain([0]).collect() }
pub unsafe fn unwide(p: P) -> String { if p.is_null() { return String::new() } let mut n = 0; while *p.add(n) != 0 { n += 1 } String::from_utf16_lossy(std::slice::from_raw_parts(p, n)) }
