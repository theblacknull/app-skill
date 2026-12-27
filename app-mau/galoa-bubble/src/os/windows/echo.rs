//! Micro đã khử tiếng loa, dùng bộ lọc có sẵn của Windows (Voice Capture DSP): nghe được người nói cả khi Galoa đang đọc.
use super::{api::*, paint::{f as vt, free}};
use std::{ptr::null_mut, sync::mpsc::{channel, Receiver}, thread, time::Duration};

#[repr(C)] struct Media { major: GUID, sub: GUID, fixed: i32, temporal: i32, size: u32, format: GUID, unk: H, n: u32, p: *const WAVEFORMAT }
#[repr(C)] struct Out { buf: *mut Buf, status: u32, at: i64, len: i64 }
#[repr(C)] struct Key { set: GUID, id: u32 }
/// Vùng nhớ nhận tiếng, đóng vai IMediaBuffer. Chỉ sống trong `Echo` nên không cần đếm tham chiếu.
#[repr(C)] struct Buf { vt: *const [usize; 6], data: [i16; 8000], len: u32 }
unsafe extern "system" fn query(b: *mut Buf, _: *const GUID, o: *mut *mut Buf) -> i32 { *o = b; 0 }
unsafe extern "system" fn count(_: *mut Buf) -> u32 { 1 }
unsafe extern "system" fn set_len(b: *mut Buf, n: u32) -> i32 { (*b).len = n; 0 }
unsafe extern "system" fn max_len(_: *mut Buf, n: *mut u32) -> i32 { *n = 16000; 0 }
unsafe extern "system" fn get(b: *mut Buf, p: *mut *mut i16, n: *mut u32) -> i32 { if !p.is_null() { *p = (*b).data.as_mut_ptr() } if !n.is_null() { *n = (*b).len } 0 }

const AEC: GUID = GUID(0x745057c7, 0xf353, 0x4f2d, [0xa7, 0xee, 0x58, 0x43, 0x44, 0x77, 0x73, 0x0e]);
const OBJECT: GUID = GUID(0xd8ad0f58, 0x5494, 0x4102, [0x97, 0xc5, 0xec, 0x79, 0x8e, 0x59, 0xbc, 0xf4]);
const STORE: GUID = GUID(0x886d8eeb, 0x8cf2, 0x4446, [0x8d, 0x02, 0xcd, 0xba, 0x1d, 0xbd, 0xcf, 0x99]);
const SET: GUID = GUID(0x6f52c567, 0x0360, 0x4bd2, [0x96, 0x17, 0xcc, 0xbf, 0x14, 0x21, 0xc9, 0x39]);
const AUDIO: GUID = GUID(0x73647561, 0, 0x10, [0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71]);
const PCM: GUID = GUID(1, 0, 0x10, [0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71]);
const WAVE: GUID = GUID(0x05589f81, 0xc356, 0x11ce, [0xbf, 0x01, 0, 0xaa, 0, 0x55, 0x59, 0x5a]);

pub struct Echo { o: H, buf: Box<Buf>, _vt: Box<[usize; 6]> }
impl Echo {
    /// Thu trên luồng riêng vì bộ lọc chỉ giữ được chừng nửa giây; bỏ đầu nhận thì tắt micro.
    pub fn start() -> Option<Receiver<Vec<f32>>> {
        let ((ok, up), (tx, rx)) = (channel(), channel());
        thread::spawn(move || {
            let e = Echo::open();
            let _ = ok.send(e.is_some());
            let Some(mut e) = e else { return };
            while let Some(x) = e.read() { if tx.send(x).is_err() { return } thread::sleep(Duration::from_millis(20)) }
        });
        up.recv().ok()?.then_some(rx)
    }
    fn open() -> Option<Echo> {
        unsafe {
            CoInitializeEx(null_mut(), 0);
            let mut o = null_mut();
            if CoCreateInstance(&AEC, null_mut(), 1, &OBJECT, &mut o) != 0 { return None }
            let vtable = Box::new([query as *const () as usize, count as *const () as usize, count as *const () as usize, set_len as *const () as usize, max_len as *const () as usize, get as *const () as usize]);
            let e = Echo { o, buf: Box::new(Buf { vt: &*vtable, data: [0; 8000], len: 0 }), _vt: vtable };
            let mut s = null_mut();
            if vt::<unsafe extern "system" fn(H, *const GUID, *mut H) -> i32>(o, 0)(o, &STORE, &mut s) != 0 { return None }
            let set = |id, kind: u64, v: u64| vt::<unsafe extern "system" fn(H, *const Key, *const [u64; 3]) -> i32>(s, 6)(s, &Key { set: SET, id }, &[kind, v, 0]);
            // Một micro, khử tiếng loa; bộ lọc tự mở micro và loa mặc định. Tự chỉnh độ to cho người nói nhỏ.
            let r = set(2, 3, 0);
            set(5, 11, 0xffff);
            set(9, 11, 0xffff);
            free(s);
            let f = WAVEFORMAT { tag: 1, ch: 1, rate: 16000, bytes: 32000, align: 2, bits: 16, more: 0 };
            let m = Media { major: AUDIO, sub: PCM, fixed: 1, temporal: 0, size: 2, format: WAVE, unk: null_mut(), n: 18, p: &f };
            if r != 0 || vt::<unsafe extern "system" fn(H, u32, *const Media, u32) -> i32>(o, 9)(o, 0, &m, 0) != 0 { return None }
            (vt::<unsafe extern "system" fn(H) -> i32>(o, 18)(o) == 0).then_some(e)
        }
    }
    /// Những gì đã thu từ lần đọc trước; None khi micro hỏng.
    fn read(&mut self) -> Option<Vec<f32>> {
        let mut x = vec![];
        loop {
            self.buf.len = 0;
            let (mut d, mut s) = (Out { buf: &mut *self.buf, status: 0, at: 0, len: 0 }, 0u32);
            let r = unsafe { vt::<unsafe extern "system" fn(H, u32, u32, *mut Out, *mut u32) -> i32>(self.o, 22)(self.o, 0, 1, &mut d, &mut s) };
            if r < 0 { return None }
            x.extend(self.buf.data[..self.buf.len as usize / 2].iter().map(|v| *v as f32 / 32768.0));
            // Còn nữa thì lấy tiếp.
            if d.status & 0x0100_0000 == 0 { return Some(x) }
        }
    }
}
impl Drop for Echo { fn drop(&mut self) { unsafe { vt::<unsafe extern "system" fn(H) -> i32>(self.o, 19)(self.o); free(self.o); } } }

#[cfg(test)]
mod tests { use super::*;
    /// Mở micro thường và micro khử tiếng loa cùng lúc, in độ to mỗi 0,5 giây của cả hai; đọc ngắt quãng 0,6 giây xem có mất tiếng không.
    #[test] #[ignore] fn cleans() {
        let (e, mut m) = (Echo::start().expect("không mở được"), super::super::Mic::open().unwrap());
        let (t, mut x, mut y) = (std::time::Instant::now(), vec![], vec![]);
        while t.elapsed().as_secs_f32() < 12.0 { x.extend(e.try_iter().flatten()); y.extend(m.read(false)); std::thread::sleep(std::time::Duration::from_millis(if t.elapsed().as_secs() > 9 { 600 } else { 30 })) }
        let db = |x: &[f32]| x.chunks(8000).map(|c| format!("{:.4} ", crate::engine::ear::loud(c))).collect::<String>();
        println!("khử {} mẫu: {}\nthường {} mẫu: {}", x.len(), db(&x), y.len(), db(&y));
    }
}
