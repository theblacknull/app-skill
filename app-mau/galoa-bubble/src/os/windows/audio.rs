//! Micro và loa mặc định qua waveIn, waveOut.
use super::api::*;
use std::ptr::null_mut;

const SIZE: u32 = std::mem::size_of::<WAVEHDR>() as u32;
const RATE: usize = 16000;
fn mono(rate: u32) -> WAVEFORMAT { WAVEFORMAT { tag: 1, ch: 1, rate, bytes: rate * 2, align: 2, bits: 16, more: 0 } }

const BUF: usize = RATE / 10;
/// Micro mặc định, 16 kHz một kênh, ghi vòng tròn 4 giây.
pub struct Mic { h: H, heads: Vec<WAVEHDR>, _data: Vec<Vec<i16>>, next: usize }
impl Mic {
    pub fn open() -> Option<Mic> {
        unsafe {
            let (f, mut h) = (mono(RATE as u32), null_mut());
            if waveInOpen(&mut h, u32::MAX, &f, 0, 0, 0) != 0 { return None }
            let mut data = vec![vec![0i16; BUF]; 40];
            let heads = data.iter_mut().map(|d| WAVEHDR { data: d.as_mut_ptr(), len: BUF as u32 * 2, got: 0, user: 0, flags: 0, loops: 0, next: null_mut(), res: 0 }).collect();
            let mut m = Mic { h, heads, _data: data, next: 0 };
            for w in &mut m.heads { waveInPrepareHeader(h, w, SIZE); waveInAddBuffer(h, w, SIZE); }
            (waveInStart(h) == 0).then_some(m)
        }
    }
    /// Những gì đã thu từ lần đọc trước.
    pub fn read(&mut self, last: bool) -> Vec<f32> {
        let mut o = vec![];
        unsafe {
            if last { waveInReset(self.h); }
            for _ in 0..self.heads.len() {
                let w: *mut WAVEHDR = &mut self.heads[self.next];
                if std::ptr::read_volatile(&(*w).flags) & 1 == 0 { break }
                o.extend(std::slice::from_raw_parts((*w).data, (*w).got as usize / 2).iter().map(|s| *s as f32 / 32768.0));
                self.next = (self.next + 1) % self.heads.len();
                if last { (*w).flags &= !1 } else { waveInAddBuffer(self.h, w, SIZE); }
            }
        }
        o
    }
}
impl Drop for Mic { fn drop(&mut self) { unsafe { waveInReset(self.h); for w in &mut self.heads { waveInUnprepareHeader(self.h, w, SIZE); } waveInClose(self.h); } } }

/// Loa mặc định, một kênh; các đoạn phát nối nhau.
pub struct Speaker { h: H, on: std::collections::VecDeque<(Box<WAVEHDR>, Vec<i16>)>, done: usize }
unsafe impl Send for Speaker {}
impl Speaker {
    pub fn open(rate: u32) -> Option<Speaker> { let mut h = null_mut(); (unsafe { waveOutOpen(&mut h, u32::MAX, &mono(rate), 0, 0, 0) } == 0).then_some(Speaker { h, on: Default::default(), done: 0 }) }
    pub fn play(&mut self, x: &[f32]) -> bool {
        self.busy();
        let mut d: Vec<i16> = x.iter().map(|v| (v.clamp(-1.0, 1.0) * 32767.0) as i16).collect();
        let mut w = Box::new(WAVEHDR { data: d.as_mut_ptr(), len: d.len() as u32 * 2, got: 0, user: 0, flags: 0, loops: 0, next: null_mut(), res: 0 });
        unsafe { waveOutPrepareHeader(self.h, &mut *w, SIZE); if waveOutWrite(self.h, &mut *w, SIZE) != 0 { waveOutUnprepareHeader(self.h, &mut *w, SIZE); return false } }
        self.on.push_back((w, d));
        true
    }
    /// Bỏ các đoạn đã phát; trả về còn đoạn nào không.
    pub fn busy(&mut self) -> bool {
        while let Some((w, _)) = self.on.front_mut() {
            unsafe { if std::ptr::read_volatile(&w.flags) & 1 == 0 { return true } waveOutUnprepareHeader(self.h, &mut **w, SIZE); }
            if let Some((_, d)) = self.on.pop_front() { self.done += d.len() }
        }
        false
    }
    /// Số mẫu đã phát xong từ lần `reset` trước.
    pub fn done(&mut self) -> usize { self.busy(); self.done }
    pub fn reset(&mut self) { self.done = 0 }
    /// Im ngay, bỏ mọi đoạn đang đợi.
    pub fn stop(&mut self) { unsafe { waveOutReset(self.h); waveOutRestart(self.h); } self.busy(); }
    pub fn pause(&self, on: bool) { unsafe { if on { waveOutPause(self.h) } else { waveOutRestart(self.h) }; } }
}
impl Drop for Speaker { fn drop(&mut self) { self.stop(); unsafe { waveOutClose(self.h); } } }
