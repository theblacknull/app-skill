//! HTTP(S) đi ra bằng WinHTTP: TLS, chứng chỉ và proxy của chính Windows.
use super::api::*;
use crate::engine::net::{loopback, Url};
use std::{ptr::{null, null_mut}, sync::{atomic::{AtomicBool, AtomicPtr, Ordering::SeqCst}, Arc, OnceLock}};

struct Session(H);
unsafe impl Send for Session {}
unsafe impl Sync for Session {}
fn session() -> H {
    static S: OnceLock<Session> = OnceLock::new();
    S.get_or_init(|| unsafe {
        let h = WinHttpOpen(wide(crate::ID).as_ptr(), 4, null(), null(), 0);
        // TLS 1.2 trở lên, tự giải nén gzip/deflate, HTTP/2.
        for (o, v) in [(84u32, 0x800u32 | 0x2000), (118, 3), (133, 1)] { WinHttpSetOption(h, o, &v as *const _ as _, 4); }
        Session(h)
    }).0
}
/// Đóng từ luồng khác để ngắt một lượt đang chờ mạng.
#[derive(Clone, Default)]
pub struct Abort(Arc<(AtomicPtr<std::ffi::c_void>, AtomicBool)>);
impl Abort {
    pub fn cancel(&self) { self.0.1.store(true, SeqCst); self.fire() }
    fn fire(&self) { let h = self.0.0.swap(null_mut(), SeqCst); if !h.is_null() { unsafe { WinHttpCloseHandle(h) }; } }
}
/// Một lượt hỏi đáp đang mở.
pub struct Http { pub status: u32, req: H, conn: H, abort: Abort }
impl Drop for Http { fn drop(&mut self) { self.abort.fire(); unsafe { WinHttpCloseHandle(self.conn) }; } }
impl Http {
    /// Gửi và chờ phần đầu của câu trả lời. Không tự chuyển hướng: khoá không được theo sang máy chủ khác.
    pub fn open(method: &str, p: &Url, headers: &[(&str, String)], body: &[u8], timeout_ms: i32, abort: &Abort) -> Result<Http, String> { unsafe {
        let conn = WinHttpConnect(session(), wide(&p.host).as_ptr(), p.port, 0);
        if conn.is_null() { return Err(format!("Không nối được {}", p.host)) }
        let req = WinHttpOpenRequest(conn, wide(method).as_ptr(), wide(&p.path).as_ptr(), null(), null(), null_mut(), if p.https { 0x800000 } else { 0 });
        if req.is_null() { WinHttpCloseHandle(conn); return Err("Không tạo được yêu cầu".into()) }
        abort.fire();
        abort.0.0.store(req, SeqCst);
        let mut r = Http { status: 0, req, conn, abort: abort.clone() };
        if abort.0.1.load(SeqCst) { return Err("Đã dừng".into()) }
        WinHttpSetTimeouts(req, 10_000, if loopback(&p.host) { 2000 } else { 15_000 }, 60_000, timeout_ms);
        WinHttpSetOption(req, 88, &0u32 as *const _ as _, 4);
        let h: String = headers.iter().map(|(k, v)| format!("{k}: {}\r\n", v.replace(['\r', '\n'], ""))).collect();
        let hw = wide(&h);
        let fail = |r: Http| { let e = GetLastError(); drop(r); Err(match e { 12002 => "Máy chủ không trả lời kịp".into(), 12007 => format!("Không tìm thấy máy chủ {}", p.host), 12029 | 12030 => format!("Không kết nối được tới {}", p.host), 12175 => "Chứng chỉ TLS không hợp lệ".into(), e => format!("Lỗi mạng {e}") }) };
        if WinHttpSendRequest(req, if h.is_empty() { null() } else { hw.as_ptr() }, if h.is_empty() { 0 } else { u32::MAX }, body.as_ptr() as _, body.len() as u32, body.len() as u32, 0) == 0 { return fail(r) }
        if WinHttpReceiveResponse(req, null_mut()) == 0 { return fail(r) }
        let mut n = 4u32;
        WinHttpQueryHeaders(req, 19 | 0x20000000, null(), &mut r.status as *mut _ as _, &mut n, null_mut());
        Ok(r)
    } }
    pub fn header(&self, k: &str) -> String { unsafe {
        let (mut b, mut n) = (vec![0u16; 1024], 2048u32);
        if WinHttpQueryHeaders(self.req, 65535, wide(k).as_ptr(), b.as_mut_ptr() as _, &mut n, null_mut()) == 0 { return String::new() }
        b.truncate(n as usize / 2);
        String::from_utf16_lossy(&b)
    } }
    /// Đọc tiếp phần thân; 0 là hết.
    pub fn read(&mut self, b: &mut [u8]) -> Result<usize, String> { let mut got = 0u32; if unsafe { WinHttpReadData(self.req, b.as_mut_ptr(), b.len() as u32, &mut got) } == 0 { Err("Kết nối bị ngắt giữa chừng".into()) } else { Ok(got as usize) } }
}
