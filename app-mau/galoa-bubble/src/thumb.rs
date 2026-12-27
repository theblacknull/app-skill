//! Ảnh thu nhỏ của tệp gửi kèm, và ảnh dán từ bộ nhớ tạm. Dùng GDI+ có sẵn trong Windows.
use crate::{os::wake, photo::Pic, win::*};
use std::{collections::HashMap, ptr::null_mut, sync::{mpsc::{channel, Receiver, Sender}, OnceLock}};

fn ready() { static ON: OnceLock<()> = OnceLock::new(); ON.get_or_init(|| unsafe { let mut t = 0; GdiplusStartup(&mut t, &[1, 0, 0], null_mut()); }); }
/// Cắt ảnh thành ô vuông `n` điểm ở giữa, bo góc `rad`.
fn make(f: &str, n: u32, rad: f32) -> Option<Pic> {
    ready();
    let mut px = vec![0u32; (n * n) as usize];
    unsafe {
        let (mut i, mut o, mut g) = (null_mut(), null_mut(), null_mut());
        if GdipLoadImageFromFile(wide(f).as_ptr(), &mut i) != 0 { return None }
        // Ảnh điện thoại ghi chiều xoay riêng.
        let mut b = [0u64; 8];
        let mut len = 0;
        if GdipGetPropertyItemSize(i, 0x112, &mut len) == 0 && len <= 64 && GdipGetPropertyItem(i, 0x112, len, b.as_mut_ptr().cast()) == 0 { let v = *(b[2] as *const u16); GdipImageRotateFlip(i, match v { 3 => 2, 6 => 1, 8 => 3, _ => 0 }); }
        let (mut w, mut h) = (0, 0);
        GdipGetImageWidth(i, &mut w);
        GdipGetImageHeight(i, &mut h);
        let ok = w > 0 && h > 0 && GdipCreateBitmapFromScan0(n as i32, n as i32, n as i32 * 4, 0xE200B, px.as_mut_ptr().cast(), &mut o) == 0 && GdipGetImageGraphicsContext(o, &mut g) == 0;
        if ok {
            let k = n as f32 / w.min(h) as f32;
            let (tw, th) = ((w as f32 * k).ceil() as i32, (h as f32 * k).ceil() as i32);
            GdipSetInterpolationMode(g, 7);
            GdipSetPixelOffsetMode(g, 2);
            GdipDrawImageRectI(g, i, (n as i32 - tw) / 2, (n as i32 - th) / 2, tw, th);
            GdipDeleteGraphics(g);
        }
        if !o.is_null() { GdipDisposeImage(o); }
        GdipDisposeImage(i);
        if !ok { return None }
    }
    let end = n as f32 / 2.0;
    for (at, p) in px.iter_mut().enumerate() {
        let far = |v: usize| ((v as f32 + 0.5 - end).abs() - (end - rad)).max(0.0);
        let a = (rad + 0.5 - far(at % n as usize).hypot(far(at / n as usize))).clamp(0.0, 1.0);
        if a < 1.0 { let v = *p; *p = [0, 8, 16, 24].iter().fold(0, |o, s| o | (((v >> s & 255) as f32 * a) as u32) << s) }
    }
    Some(Pic { px, w: n, h: n })
}
/// Ảnh đang có trong bộ nhớ tạm, lưu thành PNG ở `to`.
pub fn paste(owner: H, to: &std::path::Path) -> bool {
    ready();
    unsafe {
        if OpenClipboard(owner) == 0 { return false }
        let (b, mut i) = (GetClipboardData(2), null_mut());
        let ok = !b.is_null() && GdipCreateBitmapFromHBITMAP(b, null_mut(), &mut i) == 0;
        let ok = ok && GdipSaveImageToFile(i, wide(to).as_ptr(), &GUID(0x557cf406, 0x1a04, 0x11d3, [0x9a, 0x73, 0, 0, 0xf8, 0x1e, 0xf3, 0x2e]), null_mut()) == 0;
        if !i.is_null() { GdipDisposeImage(i); }
        CloseClipboard();
        ok
    }
}
type Key = (String, u32);
/// Các ảnh đã thu nhỏ; ảnh mới được đọc ở luồng riêng nên khung không khựng.
pub struct Thumbs { got: HashMap<Key, Option<Pic>>, tx: Sender<(Key, Option<Pic>)>, rx: Receiver<(Key, Option<Pic>)> }
impl Thumbs {
    pub fn new() -> Thumbs { let (tx, rx) = channel(); Thumbs { got: HashMap::new(), tx, rx } }
    pub fn clear(&mut self) { self.got.clear() }
    pub fn get(&mut self, f: &str, n: u32, rad: f32) -> Option<&Pic> {
        while let Ok((k, p)) = self.rx.try_recv() { self.got.insert(k, p); }
        let k = (f.to_string(), n);
        if !self.got.contains_key(&k) {
            self.got.insert(k.clone(), None);
            let (tx, k) = (self.tx.clone(), k.clone());
            std::thread::spawn(move || { let p = make(&k.0, k.1, rad); let _ = tx.send((k, p)); wake() });
        }
        self.got.get(&k)?.as_ref()
    }
}

#[cfg(test)]
mod tests { use super::*;
    #[test] fn crops_the_middle() {
        let f = std::env::temp_dir().join(format!("galoa-thumb-{}.bmp", std::process::id()));
        // 4x2: hai cột giữa đỏ, hai cột ngoài xanh.
        let mut b = b"BM".to_vec();
        for x in [78u32, 0, 54, 40, 4, 2, 24 << 16 | 1, 0, 24, 0, 0, 0, 0] { b.extend(x.to_le_bytes()) }
        for _ in 0..2 { b.extend([255, 0, 0, 0, 0, 255, 0, 0, 255, 255, 0, 0]) }
        std::fs::write(&f, b).unwrap();
        let p = make(f.to_str().unwrap(), 20, 6.0).unwrap();
        assert_eq!((p.px[0] >> 24, p.px[10 * 20 + 10], make("khong-co.png", 8, 1.0).is_none()), (0, 0xffff0000, true));
        std::fs::remove_file(f).unwrap();
    }
}
