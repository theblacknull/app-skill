//! Nhận giọng tiếng Việt ngay trên máy, tự viết, không thư viện: đọc tệp mô hình, tính phổ âm thanh, chạy mạng, ra chữ.
//! Mạng gồm lớp tích chập đầu vào, 4 chồng lớp chú ý chạy ở 50, 25, 12,5 và 25 khung mỗi giây, rồi bộ sinh chữ từng mảnh.
use std::{cell::{Cell, RefCell}, collections::HashMap, fs::File, io::{BufReader, Read}, path::Path, sync::{atomic::{AtomicUsize, Ordering::*}, Arc, Condvar, Mutex, OnceLock}};

pub const RATE: usize = 16000;
/// Đoạn dài nhất nhận trong một lần, theo khung 20 ms.
const MAX_T: usize = 1100;
/// Số cột trong một dải trọng số.
const NR: usize = 16;

// ---- Chia việc cho nhiều nhân ----
struct Job { f: *const (dyn Fn(usize) + Sync), n: usize, next: AtomicUsize, left: AtomicUsize }
unsafe impl Send for Job {}
unsafe impl Sync for Job {}
impl Job {
    fn run(&self) {
        struct Tick<'a>(&'a AtomicUsize);
        impl Drop for Tick<'_> { fn drop(&mut self) { self.0.fetch_sub(1, Release); } }
        // Còn việc thì người gọi còn đợi, nên `f` vẫn sống.
        loop { let i = self.next.fetch_add(1, Relaxed); if i >= self.n { return } let _t = Tick(&self.left); unsafe { (*self.f)(i) } }
    }
}
#[derive(Default)] struct Pool { job: Mutex<Option<Arc<Job>>>, bell: Condvar, turn: AtomicUsize }
thread_local! { static BUSY: Cell<bool> = const { Cell::new(false) }; static PANEL: RefCell<Vec<f32>> = const { RefCell::new(vec![]) }; }
fn pool() -> &'static Pool {
    static P: OnceLock<&'static Pool> = OnceLock::new();
    P.get_or_init(|| {
        let p: &'static Pool = Box::leak(Box::default());
        for _ in 1..std::thread::available_parallelism().map_or(1, |n| n.get() / 2).clamp(1, 4) {
            std::thread::spawn(move || {
                BUSY.set(true);
                let mut seen = 0;
                loop {
                    // Việc tới dồn dập nên ngóng một chút rồi mới ngủ.
                    for _ in 0..3000 { if p.turn.load(Acquire) != seen { break } std::hint::spin_loop() }
                    let mut g = p.job.lock().unwrap();
                    while p.turn.load(Acquire) == seen { g = p.bell.wait(g).unwrap() }
                    seen = p.turn.load(Acquire);
                    let j = g.clone();
                    drop(g);
                    if let Some(j) = j { j.run() }
                }
            });
        }
        p
    })
}
/// Gọi `f(0..n)`, nhiều nhân cùng làm nếu `big`.
pub fn par(n: usize, big: bool, f: &(dyn Fn(usize) + Sync)) {
    if n < 2 || !big || BUSY.get() { (0..n).for_each(f); return }
    let p = pool();
    let f: *const (dyn Fn(usize) + Sync) = unsafe { std::mem::transmute(f) };
    let j = Arc::new(Job { f, n, next: AtomicUsize::new(0), left: AtomicUsize::new(n) });
    { let mut g = p.job.lock().unwrap(); *g = Some(j.clone()); p.turn.fetch_add(1, Release); }
    p.bell.notify_all();
    BUSY.set(true);
    j.run();
    BUSY.set(false);
    let mut k = 0u32;
    while j.left.load(Acquire) > 0 { k += 1; if k % 256 == 0 { std::thread::yield_now() } else { std::hint::spin_loop() } }
}
/// Con trỏ ghi chung; mỗi việc chỉ ghi phần riêng của nó.
#[derive(Clone, Copy)] pub struct Out(pub *mut f32);
unsafe impl Send for Out {}
unsafe impl Sync for Out {}
impl Out { pub fn ptr(&self) -> *mut f32 { self.0 } #[allow(clippy::mut_from_ref)] pub unsafe fn at(&self, i: usize, n: usize) -> &mut [f32] { std::slice::from_raw_parts_mut(self.0.add(i), n) } }

// ---- Phép tính nhanh ----
pub fn avx() -> bool { static A: OnceLock<bool> = OnceLock::new(); *A.get_or_init(|| is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") && is_x86_feature_detected!("f16c")) }
/// Biên dịch `f` cho AVX2 khi máy có.
#[inline(always)] pub fn fast<R>(f: impl FnOnce() -> R) -> R {
    #[target_feature(enable = "avx2,fma")] unsafe fn go<R>(f: impl FnOnce() -> R) -> R { f() }
    if avx() { unsafe { go(f) } } else { f() }
}
#[inline(always)] pub fn exp(x: f32) -> f32 {
    let t = (x * std::f32::consts::LOG2_E).clamp(-126.0, 126.0);
    // Làm tròn bằng cách cộng rồi trừ 1,5 x 2^23; số nguyên nằm sẵn trong các bit thấp.
    let r = t + 12582912.0;
    let f = t - (r - 12582912.0);
    let p = 1.0 + f * (std::f32::consts::LN_2 + f * (0.2402265 + f * (0.0555041 + f * (0.0096181 + f * 0.0013334))));
    p * f32::from_bits((r.to_bits() << 23).wrapping_add(0x3f800000))
}
/// ln(1 + u) với u trong 0..=1.
#[inline(always)] fn ln1(u: f32) -> f32 { let s = u / (2.0 + u); let z = s * s; 2.0 * s * (1.0 + z * (1.0 / 3.0 + z * (0.2 + z * (1.0 / 7.0 + z * (1.0 / 9.0 + z / 11.0))))) }
#[inline(always)] fn sigmoid(x: f32) -> f32 { 1.0 / (1.0 + exp(-x)) }
#[inline(always)] fn tanh(x: f32) -> f32 { 1.0 - 2.0 / (exp(2.0 * x) + 1.0) }
pub fn silu(x: &mut [f32]) { fast(|| for v in x { *v *= sigmoid(*v) }) }
fn swash(x: &mut [f32]) { fast(|| for v in x { let y = 4.0 * *v - 1.0; *v = 0.25 * (y.max(0.0) + ln1(exp(-y.abs()))) - 0.08 * *v - 0.07831542 }) }
fn add(x: &mut [f32], y: &[f32]) { for (a, b) in x.iter_mut().zip(y) { *a += b } }
fn scale(x: &mut [f32], s: f32) { for v in x { *v *= s } }
fn square(x: &[f32]) -> f32 { fast(|| { let mut a = [0f32; 8]; for c in x.chunks_exact(8) { for i in 0..8 { a[i] += c[i] * c[i] } } a.iter().sum() }) }
pub fn softmax(x: &mut [f32]) { fast(|| { let m = x.iter().fold(f32::MIN, |a, b| if *b > a { *b } else { a }); let mut a = [0f32; 8]; for c in x.chunks_mut(8) { for (v, s) in c.iter_mut().zip(&mut a) { *v = exp(*v - m); *s += *v } } let s = 1.0 / a.iter().sum::<f32>(); for v in x.iter_mut() { *v *= s } }) }

// ---- Ma trận ----
/// Trọng số xếp theo dải 16 đầu ra: số thực, số thực 16 bit, hoặc 4 bit kèm thang cho mỗi nhóm.
enum W { Real(Vec<f32>), Half(Vec<u16>), Four { code: Vec<u8>, scale: Vec<f32>, group: usize } }
pub struct Mat { pub n: usize, k: usize, w: W, pub b: Vec<f32> }
impl Mat {
    /// `f(đầu ra, đầu vào)` là trọng số.
    pub fn new(n: usize, k: usize, b: Vec<f32>, f: impl Fn(usize, usize) -> f32) -> Mat {
        let mut w = vec![0.0; n.div_ceil(NR) * NR * k];
        for (j, p) in w.chunks_exact_mut(NR * k).enumerate() { for q in 0..k { for o in 0..NR.min(n - j * NR) { p[q * NR + o] = f(j * NR + o, q) } } }
        Mat { n, k, w: W::Real(w), b }
    }
    /// Như `new` nhưng giữ 16 bit cho nhẹ RAM; máy không đổi nhanh được thì để nguyên.
    pub fn small(n: usize, k: usize, b: Vec<f32>, f: impl Fn(usize, usize) -> f32) -> Mat {
        #[target_feature(enable = "avx2,f16c")] unsafe fn go(w: &[f32]) -> Vec<u16> { use std::arch::x86_64::*; let mut o = vec![0u16; w.len()]; for (o, w) in o.chunks_exact_mut(8).zip(w.chunks_exact(8)) { _mm_storeu_si128(o.as_mut_ptr().cast(), _mm256_cvtps_ph(_mm256_loadu_ps(w.as_ptr()), 0)) } o }
        let mut m = Mat::new(n, k, b, f);
        if let (W::Real(w), true) = (&m.w, avx()) { m.w = W::Half(unsafe { go(w) }) }
        m
    }
    /// y = x W + b cho `m` hàng của x.
    pub fn mul(&self, x: &[f32], m: usize) -> Vec<f32> {
        let (n, k) = (self.n, self.k);
        debug_assert_eq!(x.len(), m * k);
        let mut y = vec![0.0; m * n];
        let out = Out(y.as_mut_ptr());
        par(n.div_ceil(NR), m * n * k > 60_000, &|j| PANEL.with_borrow_mut(|tmp| {
            let w = match &self.w {
                W::Real(w) => &w[j * NR * k..(j + 1) * NR * k],
                W::Half(w) => { tmp.resize(NR * k, 0.0); unhalf(&w[j * NR * k..(j + 1) * NR * k], tmp); &tmp[..] }
                W::Four { code, scale, group } => { tmp.resize(NR * k, 0.0); let g = k / group; widen(&code[j * k * 8..(j + 1) * k * 8], &scale[j * g * NR..(j + 1) * g * NR], *group, tmp); &tmp[..] }
            };
            let mut b = [0f32; NR];
            let c = NR.min(n - j * NR);
            if !self.b.is_empty() { b[..c].copy_from_slice(&self.b[j * NR..j * NR + c]) }
            unsafe { panel(x, m, k, w, &b, out.ptr().add(j * NR), n, c) }
        }));
        y
    }
}
/// Đổi số 16 bit ra số thực; chỉ gọi khi máy có AVX2, độ dài chia hết cho 8.
pub fn unhalf(w: &[u16], o: &mut [f32]) {
    #[target_feature(enable = "avx2,f16c")] unsafe fn go(w: &[u16], o: &mut [f32]) { use std::arch::x86_64::*; for (o, w) in o.chunks_exact_mut(8).zip(w.chunks_exact(8)) { _mm256_storeu_ps(o.as_mut_ptr(), _mm256_cvtph_ps(_mm_loadu_si128(w.as_ptr().cast()))) } }
    unsafe { go(w, o) }
}
/// Trải một dải 4 bit thành số thực.
fn widen(code: &[u8], scale: &[f32], group: usize, out: &mut [f32]) {
    fast(|| for ((c, o), s) in code.chunks_exact(8 * group).zip(out.chunks_exact_mut(NR * group)).zip(scale.chunks_exact(NR)) {
        let s: &[f32; NR] = s.try_into().unwrap();
        for (c, o) in c.chunks_exact(8).zip(o.chunks_exact_mut(NR)) {
            for i in 0..8 { o[i] = ((c[i] & 15) as i32 - 8) as f32 * s[i] }
            for i in 0..8 { o[i + 8] = ((c[i] >> 4) as i32 - 8) as f32 * s[i + 8] }
        }
    })
}
/// `m` hàng nhân một dải; ghi `c` cột ra `y`, các hàng cách nhau `n`.
unsafe fn panel(x: &[f32], m: usize, k: usize, w: &[f32], b: &[f32; NR], y: *mut f32, n: usize, c: usize) {
    let mut i = 0;
    while i < m {
        let r = (m - i).min(6);
        let mut t = [[0f32; NR]; 6];
        let a = x.as_ptr().add(i * k);
        if avx() { match r { 6 => tile::<6>(a, k, w, b, &mut t), 5 => tile::<5>(a, k, w, b, &mut t), 4 => tile::<4>(a, k, w, b, &mut t), 3 => tile::<3>(a, k, w, b, &mut t), 2 => tile::<2>(a, k, w, b, &mut t), _ => tile::<1>(a, k, w, b, &mut t) } }
        else { for (h, t) in t[..r].iter_mut().enumerate() { *t = *b; for (q, w) in w.chunks_exact(NR).enumerate() { let v = *a.add(h * k + q); for o in 0..NR { t[o] += v * w[o] } } } }
        for (h, t) in t[..r].iter().enumerate() { std::ptr::copy_nonoverlapping(t.as_ptr(), y.add((i + h) * n), c) }
        i += r;
    }
}
#[target_feature(enable = "avx2,fma")]
unsafe fn tile<const R: usize>(a: *const f32, k: usize, w: &[f32], b: &[f32; NR], t: &mut [[f32; NR]; 6]) {
    use std::arch::x86_64::*;
    let (b0, b1) = (_mm256_loadu_ps(b.as_ptr()), _mm256_loadu_ps(b.as_ptr().add(8)));
    let mut s = [[b0, b1]; R];
    let w = w.as_ptr();
    for q in 0..k {
        let (w0, w1) = (_mm256_loadu_ps(w.add(q * NR)), _mm256_loadu_ps(w.add(q * NR + 8)));
        for (h, s) in s.iter_mut().enumerate() { let v = _mm256_broadcast_ss(&*a.add(h * k + q)); s[0] = _mm256_fmadd_ps(v, w0, s[0]); s[1] = _mm256_fmadd_ps(v, w1, s[1]) }
    }
    for (s, t) in s.iter().zip(t) { _mm256_storeu_ps(t.as_mut_ptr(), s[0]); _mm256_storeu_ps(t.as_mut_ptr().add(8), s[1]) }
}

// ---- Tệp mô hình ----
/// Một khối số: số thực, hoặc mã nguyên 4 hay 8 bit kèm thang.
struct Raw { dims: Vec<usize>, bits: u8, group: usize, data: Vec<u8>, scale: Vec<f32> }
impl Raw {
    fn at(&self, r: usize, c: usize) -> f32 {
        let i = r * (self.len() / self.dims[0]) + c;
        let q = match self.bits { 0 => return f32::from_le_bytes(self.data[i * 4..i * 4 + 4].try_into().unwrap()), 8 => self.data[i] as i8 as i32, _ => (self.data[i / 2] >> (i % 2 * 4) & 15) as i32 - 8 };
        q as f32 * self.scale[i / self.group]
    }
    fn len(&self) -> usize { self.dims.iter().product() }
}
struct Bin(HashMap<String, Raw>);
type Res<T> = Result<T, String>;
impl Bin {
    fn raw(&mut self, k: &str, n: usize) -> Res<Raw> { self.0.remove(k).filter(|r| r.len() == n).ok_or_else(|| format!("mô hình thiếu {k}")) }
    fn vec(&mut self, k: &str, n: usize) -> Res<Vec<f32>> { let r = self.raw(k, n)?; Ok((0..n).map(|i| r.at(i / (n / r.dims[0]), i % (n / r.dims[0]))).collect()) }
    fn one(&mut self, k: &str) -> Res<f32> { Ok(self.vec(k, 1)?[0]) }
    /// Lớp tuyến tính `k`; `perm` đổi thứ tự đầu vào.
    fn mat_by(&mut self, k: &str, n: usize, w: usize, bias: bool, perm: impl Fn(usize) -> usize) -> Res<Mat> {
        let r = self.raw(&format!("{k}.weight"), n * w)?;
        let b = if bias { self.vec(&format!("{k}.bias"), n)? } else { vec![] };
        Ok(Mat::small(n, w, b, |o, i| r.at(o, perm(i))))
    }
    fn mat(&mut self, k: &str, n: usize, w: usize) -> Res<Mat> {
        if self.0.get(&format!("{k}.weight")).is_none_or(|r| r.bits != 4 || w % r.group != 0 || n % NR != 0) { return self.mat_by(k, n, w, true, |i| i) }
        let (r, b) = (self.raw(&format!("{k}.weight"), n * w)?, self.vec(&format!("{k}.bias"), n)?);
        // Giữ nguyên 4 bit cho nhẹ RAM, chỉ xếp lại theo dải.
        let mut code = vec![0u8; n * w / 2];
        let out = Out(code.as_mut_ptr().cast());
        par(n / NR, true, &|j| {
            let c = unsafe { std::slice::from_raw_parts_mut(out.ptr().cast::<u8>().add(j * w * 8), w * 8) };
            for o in 0..NR { let row = &r.data[(j * NR + o) * w / 2..(j * NR + o + 1) * w / 2]; for (q, v) in row.iter().enumerate() { let s = o / 8 * 4; c[q * 16 + o % 8] |= (v & 15) << s; c[q * 16 + 8 + o % 8] |= (v >> 4) << s } }
        });
        let g = w / r.group;
        let mut scale = vec![0.0; n * g];
        for (i, s) in r.scale.iter().enumerate() { let (o, q) = (i / g, i % g); scale[(o / NR * g + q) * NR + o % NR] = *s }
        Ok(Mat { n, k: w, w: W::Four { code, scale, group: r.group }, b })
    }
}
struct Src(BufReader<File>, usize, usize);
impl Src {
    fn take(&mut self, n: usize) -> Res<Vec<u8>> {
        if n > self.2 - self.1 { return Err("mô hình bị cụt".into()) }
        let mut b = vec![0; n];
        self.0.read_exact(&mut b).map_err(|e| e.to_string())?;
        self.1 += n;
        Ok(b)
    }
    fn u8(&mut self) -> Res<u8> { Ok(self.take(1)?[0]) }
    fn u32(&mut self) -> Res<usize> { Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()) as usize) }
    fn text(&mut self) -> Res<String> { let n = self.take(2)?; let b = self.take(n[0] as usize | (n[1] as usize) << 8)?; String::from_utf8(b).map_err(|e| e.to_string()) }
    fn align(&mut self) -> Res<()> { self.take(self.1.wrapping_neg() % 4).map(|_| ()) }
}
pub fn half(h: u16) -> f32 {
    let (e, m) = ((h >> 10 & 31) as i32, (h & 1023) as f32);
    let v = if e == 0 { m * 2f32.powi(-24) } else { (1.0 + m / 1024.0) * 2f32.powi(e - 15) };
    if h >> 15 == 1 { -v } else { v }
}
fn open(path: &Path) -> Res<(Bin, Vec<String>)> {
    let f = File::open(path).map_err(|e| e.to_string())?;
    let n = f.metadata().map_err(|e| e.to_string())?.len() as usize;
    let mut s = Src(BufReader::with_capacity(1 << 18, f), 0, n);
    if s.take(4)? != b"TZF7" { return Err("không phải mô hình tiếng Việt đã biết".into()) }
    for _ in 0..s.u32()? { s.text()?; s.u32()?; }
    for _ in 0..s.u32()? { s.text()?; s.text()?; }
    let mut t = HashMap::new();
    for _ in 0..s.u32()? {
        let (name, int, nd) = (s.text()?, s.u8()? == 1, s.u8()?);
        let dims = (0..nd).map(|_| s.u32()).collect::<Res<Vec<_>>>()?;
        let len: usize = dims.iter().try_fold(1usize, |a, d| a.checked_mul(*d)).filter(|l| *l > 0 && *l < 1 << 28).ok_or("mô hình hỏng")?;
        let mut r = Raw { dims, bits: 0, group: 1, data: vec![], scale: vec![] };
        if int {
            (r.bits, r.group) = (s.u8()?, s.u32()?);
            let short = s.u8()? == 1;
            if !matches!(r.bits, 4 | 8) || r.group == 0 || (len / r.dims[0]) % r.group != 0 { return Err("mô hình hỏng".into()) }
            s.align()?;
            r.data = s.take(len * r.bits as usize / 8)?;
            s.align()?;
            let b = s.take(len / r.group * if short { 2 } else { 4 })?;
            r.scale = if short { b.chunks_exact(2).map(|c| half(u16::from_le_bytes([c[0], c[1]]))).collect() } else { b.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect() };
        } else { s.align()?; r.data = s.take(len * 4)?; }
        t.insert(name, r);
    }
    let pieces = (0..s.u32()?).map(|_| s.text()).collect::<Res<Vec<_>>>()?;
    Ok((Bin(t), pieces))
}

// ---- Phổ âm thanh: 80 dải mel, mỗi 10 ms một khung ----
const MEL: usize = 80;
struct Ears { win: Vec<f32>, mel: Vec<(usize, Vec<f32>)>, turn: Vec<(f32, f32)> }
impl Ears {
    fn new() -> Ears {
        use std::f64::consts::PI;
        let m = |f: f64| 1127.0 * (1.0 + f / 700.0).ln();
        let (lo, step) = (m(20.0), (m(7600.0) - m(20.0)) / 81.0);
        let mel = (0..MEL).map(|b| {
            let w: Vec<(usize, f32)> = (0..256).filter_map(|i| { let v = (m(i as f64 * 31.25) - lo) / step - b as f64; (v > 0.0 && v < 2.0).then_some((i, v.min(2.0 - v) as f32)) }).collect();
            (w.first().map_or(0, |x| x.0), w.iter().map(|x| x.1).collect())
        }).collect();
        Ears { win: (0..400).map(|i| (0.5 - 0.5 * (2.0 * PI * i as f64 / 399.0).cos()).powf(0.85) as f32).collect(), mel, turn: (0..256).map(|k| { let a = -2.0 * PI * k as f64 / 512.0; (a.cos() as f32, a.sin() as f32) }).collect() }
    }
    fn frame(&self, x: &[f32], i: usize, out: &mut [f32]) {
        let (n, from) = (x.len() as isize, i as isize * 160 - 120);
        // Ngoài hai đầu thì soi gương.
        let mut w = [0f32; 400];
        for (j, v) in w.iter_mut().enumerate() { let mut s = from + j as isize; while s < 0 || s >= n { s = if s < 0 { -s - 1 } else { 2 * n - 1 - s } } *v = x[s as usize] }
        let mean = w.iter().sum::<f32>() / 400.0;
        let mut z = [(0f32, 0f32); 512];
        for j in 0..400 { z[(j as u32).reverse_bits() as usize >> 23].0 = (w[j] - mean - 0.97 * (w[j.max(1) - 1] - mean)) * self.win[j] }
        let mut len = 1;
        while len < 512 {
            for s in (0..512).step_by(len * 2) { for k in 0..len {
                let ((c, d), (a, b)) = (self.turn[k * (256 / len)], (z[s + k], z[s + k + len]));
                let t = (b.0 * c - b.1 * d, b.0 * d + b.1 * c);
                (z[s + k], z[s + k + len]) = ((a.0 + t.0, a.1 + t.1), (a.0 - t.0, a.1 - t.1));
            } }
            len *= 2;
        }
        for (o, (f, w)) in out.iter_mut().zip(&self.mel) { *o = w.iter().zip(&z[*f..]).map(|(w, z)| w * (z.0 * z.0 + z.1 * z.1)).sum::<f32>().max(f32::EPSILON).ln() }
    }
}

// ---- Mạng ----
const HEADS: usize = 4;
const Q: usize = 48;
const V: usize = 64;
const POS: usize = 4;
const VD: usize = HEADS * V;
const LAGS: usize = 2 * MAX_T - 1;
struct Conv { inp: Mat, taps: Vec<f32>, mean: Vec<f32>, out: Mat }
struct Layer { ff1: [Mat; 2], norm_in: (f32, f32), qkp: Mat, rel: Vec<f32>, vg: Mat, mean: Vec<f32>, out: Mat, conv: Option<(Conv, [Mat; 2])>, norm: [f32; 4] }
struct Stack { every: usize, dim: usize, down: Mat, up: Mat, gain: f32, keep: Vec<f32>, layers: Vec<Layer> }
struct Front { c: [Mat; 3], dw: Vec<f32>, dwb: Vec<f32>, pw1: Mat, pw2: Mat, out: Mat }
struct Writer { emb: Vec<f32>, c1: Vec<f32>, c2: Vec<f32>, c2b: Vec<f32>, inp: Mat, out: Mat, gate: f32, lang: Vec<f32>, proj: Mat }
pub struct Model { ears: Ears, front: Front, lang: Vec<f32>, stacks: Vec<Stack>, last: (f32, f32), enc: Mat, writer: Writer, pick: Mat, jump: Mat, pieces: Vec<String> }

const D0: usize = 256;
const FW: usize = 19;
const C3: usize = 128;
const DD: usize = 512;
const KERNEL: usize = 31;

fn rms(x: &mut [f32], d: usize, (s, eps): (f32, f32)) { for r in x.chunks_exact_mut(d) { let m = s / (square(r) / d as f32 + (eps * eps).max(1e-12)).sqrt(); scale(r, m) } }
/// Vị trí tương đối giữa hai khung, 64 tần số, phần cos rồi phần sin; hàng `MAX_T - 1` là khoảng cách 0.
fn places() -> Vec<f32> {
    use std::f64::consts::{E, PI};
    let (lo, hi) = (0.001f64.ln(), 1.001f64.ln());
    let f: Vec<f64> = (0..64).map(|k| if k == 0 { 0.0 } else { PI * (E.powf(lo + (hi - lo) * k as f64 / 63.0) - 0.001) }).collect();
    let mut o = vec![0f32; LAGS * 128];
    let rows = Out(o.as_mut_ptr());
    par(MAX_T, true, &|d| {
        let (p, n) = unsafe { (rows.at((MAX_T - 1 + d) * 128, 128), rows.ptr().add((MAX_T - 1 - d) * 128)) };
        for k in 0..64 {
            let l = if k == 0 { f[1] } else { f[k] - f[k - 1] };
            let r = if k == 63 { f[63] - f[62] } else { f[k + 1] - f[k] };
            let (re, im) = if d == 0 { (1.0, 0.0) } else {
                let t = d as f64;
                let (a, b, c) = ((f[k] * t).sin_cos(), ((f[k] - r) * t).sin_cos(), ((f[k] + l) * t).sin_cos());
                let g = |a: f64, b: f64, c: f64| (((a - b) / r + (a - c) / l) / (t * t * 0.5 * (l + r))) as f32;
                (g(a.1, b.1, c.1), g(a.0, b.0, c.0))
            };
            (p[k], p[64 + k]) = (re, im);
            if d > 0 { unsafe { *n.add(k) = re; *n.add(64 + k) = -im } }
        }
    });
    o
}
impl Model {
    pub fn load(path: &Path) -> Res<Model> {
        let (mut b, pieces) = open(path)?;
        let basis = places();
        let basis = Mat::new(LAGS, 128, vec![], |o, i| basis[o * 128 + i]);
        let mut stacks = vec![];
        for (s, every, dim, n, conv) in [(0, 1, 256, 3, true), (1, 2, 384, 4, true), (2, 4, 512, 12, false), (3, 2, 384, 4, true)] {
            let (k, full) = (format!("encoder.encoders.{s}"), D0 * every);
            let w = b.vec(&format!("{k}.proj.weight"), dim * full)?;
            let mut layers = vec![];
            for l in 0..n {
                let p = format!("{k}.layers.{l}");
                let ff = |b: &mut Bin, n: &str| -> Res<[Mat; 2]> { let h = b.0.get(&format!("{p}.{n}.in_proj.weight")).map_or(0, |r| r.dims[0]); Ok([b.mat(&format!("{p}.{n}.in_proj"), h, dim)?, b.mat(&format!("{p}.{n}.out_proj"), dim, h)?]) };
                let a = format!("{p}.self_attn");
                let rel = b.vec(&format!("{a}.rel_pos.weight"), HEADS * POS * 128)?;
                layers.push(Layer {
                    ff1: ff(&mut b, "feed_forward1")?, norm_in: (b.one(&format!("{a}.in_norm.scale"))?, b.one(&format!("{a}.in_norm.eps"))?),
                    qkp: b.mat(&format!("{a}.qkp_in_proj"), HEADS * (2 * Q + POS), dim)?, rel: basis.mul(&rel, HEADS * POS),
                    vg: b.mat(&format!("{a}.vg_in_proj"), 3 * VD, dim)?, mean: b.vec(&format!("{a}.weighted_mean.weights"), VD)?, out: b.mat(&format!("{a}.out_proj"), dim, VD)?,
                    conv: if conv {
                        let c = format!("{p}.conv_module");
                        let t = b.vec(&format!("{c}.depthwise_conv.weight"), dim * KERNEL)?;
                        Some((Conv { inp: b.mat(&format!("{c}.in_proj"), 2 * dim, dim)?, taps: (0..dim * KERNEL).map(|i| t[i % dim * KERNEL + i / dim]).collect(), mean: b.vec(&format!("{c}.weighted_mean.weights"), dim)?, out: b.mat(&format!("{c}.out_proj"), dim, dim)? }, ff(&mut b, "feed_forward2")?))
                    } else { None },
                    norm: { let mut g = |x: &str| b.one(&format!("{p}.norm.{x}")); let (s, o, r, f) = (g("scale")?, g("offset")?, g("ballast_rms")?, 100.0 * g("ballast_frames")?.abs()); [s, o, f, f * r * r] },
                });
            }
            stacks.push(Stack { every, dim, down: Mat::new(dim, full, vec![], |o, i| w[o * full + i]), up: Mat::new(full, dim, vec![], |o, i| w[i * full + o]), gain: b.one(&format!("{k}.input_scale"))?, keep: b.vec(&format!("{k}.residual_scales"), n + 1)?, layers });
        }
        // Tích chập 3x3: đầu vào xếp theo điểm rồi tới kênh.
        let conv = |b: &mut Bin, k: &str, o: usize, i: usize| b.mat_by(&format!("encoder_embed.{k}"), o, 9 * i, true, move |p| p % i * 9 + p / i);
        let e = "encoder_embed.convnext";
        let dw = b.vec(&format!("{e}.depthwise_conv.weight"), C3 * 49)?;
        let front = Front {
            c: [conv(&mut b, "conv.0", 16, 1)?, conv(&mut b, "conv.3", 64, 16)?, conv(&mut b, "conv.5", C3, 64)?],
            dw: (0..C3 * 49).map(|i| dw[i % C3 * 49 + i / C3]).collect(), dwb: b.vec(&format!("{e}.depthwise_conv.bias"), C3)?,
            pw1: b.mat(&format!("{e}.pointwise_conv1"), 384, C3)?, pw2: b.mat(&format!("{e}.pointwise_conv2"), C3, 384)?,
            out: b.mat_by("encoder_embed.out", D0, FW * C3, true, |p| p % C3 * FW + p / C3)?,
        };
        let c1 = b.vec("decoder.conv.weight", DD * 12)?;
        let words = pieces.len();
        let (mut lang, mut lang2) = (b.vec("lang_embed.weight", 16 * D0)?, b.vec("lang_dec.weight", 16 * DD)?);
        lang.truncate(D0);
        lang2.truncate(DD);
        Ok(Model {
            ears: Ears::new(), front, lang, stacks, last: (b.one("encoder.out_norm.scale")?, b.one("encoder.out_norm.eps")?), enc: b.mat("joiner.encoder_proj", DD, DD)?,
            writer: Writer { emb: b.vec("decoder.embedding.weight", words * DD)?, c1, c2: b.vec("decoder.conv2_dw.weight", DD * 4)?, c2b: b.vec("decoder.conv2_dw.bias", DD)?, inp: b.mat("decoder.conv2_in", DD, DD)?, out: b.mat_by("decoder.conv2_out", DD, DD / 2, false, |i| i)?, gate: b.one("decoder.conv2_gate.g")?, lang: lang2, proj: b.mat("joiner.decoder_proj", DD, DD)? },
            pick: b.mat("joiner.output_linear", words, DD)?, jump: b.mat("joiner.duration_linear", 5, DD)?, pieces,
        })
    }
    /// Nghe cả đoạn; trả về các từ kèm giây bắt đầu và kết thúc.
    pub fn hear(&self, x: &[f32]) -> Vec<Word> {
        let x = &x[..x.len().min((MAX_T - 8) * 320)];
        let t = (x.len() + 80) / 160;
        if t < 16 { return vec![] }
        let mut f = vec![0f32; t * MEL];
        let o = Out(f.as_mut_ptr());
        par(t.div_ceil(32), true, &|j| for i in j * 32..t.min(j * 32 + 32) { self.ears.frame(x, i, unsafe { o.at(i * MEL, MEL) }) });
        let (e, n) = self.encode(&f, t);
        self.write(&e, n)
    }
    fn encode(&self, f: &[f32], t: usize) -> (Vec<f32>, usize) {
        let (mut e, tc) = self.front.run(f, t);
        for r in e.chunks_exact_mut(D0) { add(r, &self.lang) }
        // Đủ bội của 4 khung: lặp lại khung cuối.
        while e.len() / D0 % 4 != 0 { e.extend_from_within(e.len() - D0..) }
        for s in &self.stacks { s.run(&mut e) }
        let n = tc.div_ceil(2);
        e.truncate(n * DD);
        rms(&mut e, DD, self.last);
        (e, n)
    }
    /// Sinh chữ: mỗi bước chọn một mảnh chữ (0 là không có gì) và số khung nhảy tới.
    fn write(&self, e: &[f32], n: usize) -> Vec<Word> {
        let e = self.enc.mul(e, n);
        let best = |v: &[f32], from: usize| (from..v.len()).fold(from, |a, j| if v[j] > v[a] { j } else { a });
        let mut past = vec![0usize; 6];
        let mut w = self.writer.run(&past);
        let (mut i, mut stuck, mut out) = (0, 0, Vec::<Word>::new());
        while i < n {
            let mut h = w.clone();
            fast(|| for (h, e) in h.iter_mut().zip(&e[i * DD..(i + 1) * DD]) { *h = tanh(*h + e) });
            let (id, d) = (best(&self.pick.mul(&h, 1), 0), self.jump.mul(&h, 1));
            if id == 0 { i += best(&d, 1); stuck = 0; continue }
            past.push(id);
            w = self.writer.run(&past[past.len() - 6..]);
            // 1, 2 và 12 không phải chữ.
            if !matches!(id, 1 | 2 | 12) {
                let (p, at) = (&self.pieces[id], i as f32 * 0.04);
                match (p.strip_prefix('▁'), out.last_mut()) { (None, Some(o)) => { o.text += p; o.end = at } (s, _) => out.push(Word { text: s.unwrap_or(p).into(), start: at, end: at }) }
            }
            let j = best(&d, 0);
            stuck = if j == 0 { stuck + 1 } else { 0 };
            if stuck >= 5 { stuck = 0; i += 1 }
            i += j;
        }
        out.retain(|w| !w.text.is_empty());
        out
    }
}
#[derive(Clone, PartialEq, Debug)] pub struct Word { pub text: String, pub start: f32, pub end: f32 }

/// Tích chập 3x3 trên lưới khung x tần số x kênh.
fn conv(x: &[f32], t: usize, f: usize, m: &Mat, st: usize, sf: usize, pad: usize) -> (Vec<f32>, usize, usize) {
    let c = m.k / 9;
    let (to, fo) = ((t - 3) / st + 1, (f + 2 * pad - 3) / sf + 1);
    let mut y = vec![0f32; to * fo * m.n];
    let o = Out(y.as_mut_ptr());
    par(to.div_ceil(8), true, &|b| {
        let (i0, nb) = (b * 8, 8.min(to - b * 8));
        let mut z = vec![0f32; nb * fo * 9 * c];
        for (r, z) in z.chunks_exact_mut(9 * c).enumerate() {
            let (i, j) = (i0 + r / fo, r % fo);
            for (p, z) in z.chunks_exact_mut(c).enumerate() { let g = j * sf + p % 3; if g >= pad && g - pad < f { let s = ((i * st + p / 3) * f + g - pad) * c; z.copy_from_slice(&x[s..s + c]) } }
        }
        let mut r = m.mul(&z, nb * fo);
        swash(&mut r);
        unsafe { o.at(i0 * fo * m.n, r.len()) }.copy_from_slice(&r);
    });
    (y, to, fo)
}
impl Front {
    fn run(&self, x: &[f32], t: usize) -> (Vec<f32>, usize) {
        let (a, t, f) = conv(x, t, MEL, &self.c[0], 1, 1, 1);
        let (a, t, f) = conv(&a, t, f, &self.c[1], 2, 2, 0);
        let (a, t, _) = conv(&a, t, f, &self.c[2], 1, 2, 0);
        let row = FW * C3;
        let mut z = vec![0f32; t * row];
        let o = Out(z.as_mut_ptr());
        par(t.div_ceil(8), true, &|b| {
            let (i0, nb) = (b * 8, 8.min(t - b * 8));
            let mut y = vec![0f32; nb * row];
            fast(|| for (r, y) in y.chunks_exact_mut(C3).enumerate() {
                let (i, f) = (i0 + r / FW, r % FW);
                y.copy_from_slice(&self.dwb);
                for p in 0..49 { let (ti, fi) = (i + p / 7, f + p % 7); if ti >= 3 && ti < t + 3 && fi >= 3 && fi < FW + 3 { let s = (ti - 3) * row + (fi - 3) * C3; for ((y, w), a) in y.iter_mut().zip(&self.dw[p * C3..(p + 1) * C3]).zip(&a[s..s + C3]) { *y += w * a } } }
            });
            let mut h = self.pw1.mul(&y, nb * FW);
            swash(&mut h);
            let mut r = self.pw2.mul(&h, nb * FW);
            add(&mut r, &a[i0 * row..(i0 + nb) * row]);
            unsafe { o.at(i0 * row, nb * row) }.copy_from_slice(&r);
        });
        let mut y = self.out.mul(&z, t);
        scale(&mut y, 0.15);
        (y, t)
    }
}
fn ff([a, b]: &[Mat; 2], x: &[f32], t: usize) -> Vec<f32> { let mut h = a.mul(x, t); silu(&mut h); b.mul(&h, t) }
impl Conv {
    fn run(&self, x: &[f32], t: usize) -> Vec<f32> {
        let d = self.mean.len();
        let z = self.inp.mul(&x.iter().map(|v| v * 3.0).collect::<Vec<_>>(), t);
        let mut h = vec![0f32; t * d];
        let mut sum = vec![0f32; d];
        // Mỗi khung chỉ nhìn 31 khung vừa qua và trung bình từ đầu tới giờ.
        fast(|| for (i, h) in h.chunks_exact_mut(d).enumerate() {
            let at = |i: usize| &z[i * 2 * d..(i * 2 + 1) * d];
            for j in 0..KERNEL.min(i + 1) { for ((h, w), x) in h.iter_mut().zip(&self.taps[(KERNEL - 1 - j) * d..(KERNEL - j) * d]).zip(at(i - j)) { *h += w * x } }
            for (s, x) in sum.iter_mut().zip(at(i)) { *s += x }
            let (n, g) = (1.0 / (i + 1) as f32, &z[(i * 2 + 1) * d..(i * 2 + 2) * d]);
            for c in 0..d { h[c] = (h[c] + sum[c] * n * self.mean[c]) * sigmoid(g[c]) }
        });
        silu(&mut h);
        self.out.mul(&h, t)
    }
}
impl Layer {
    fn attend(&self, old: &[f32], x: &[f32], t: usize) -> Vec<f32> {
        let mut a = old.to_vec();
        rms(&mut a, x.len() / t, self.norm_in);
        let (qkp, w) = (self.qkp.mul(&a, t), self.qkp.n);
        let vg = self.vg.mul(x, t);
        let mut v = vec![0f32; t * VD];
        fast(|| for (v, g) in v.chunks_exact_mut(VD).zip(vg.chunks_exact(3 * VD)) { for c in 0..VD { v[c] = g[c] * sigmoid(g[VD + c]) } });
        let mut y = vec![0f32; t * VD];
        let o = Out(y.as_mut_ptr());
        par(HEADS, true, &|h| {
            let mut q = vec![0f32; t * Q];
            for (q, r) in q.chunks_exact_mut(Q).zip(qkp.chunks_exact(w)) { for c in 0..Q { q[c] = r[h * Q + c] / (Q as f32).sqrt() } }
            let mut s = Mat::new(t, Q, vec![], |o, i| qkp[o * w + (HEADS + h) * Q + i]).mul(&q, t);
            for (i, s) in s.chunks_exact_mut(t).enumerate() {
                fast(|| for p in 0..POS { let (g, l) = (qkp[i * w + 2 * HEADS * Q + h * POS + p], (h * POS + p) * LAGS + MAX_T - 1 - i); for (s, r) in s.iter_mut().zip(&self.rel[l..l + t]) { *s += g * r } });
                softmax(s);
            }
            let r = Mat::new(V, t, vec![], |o, i| v[i * VD + h * V + o]).mul(&s, t);
            for (i, r) in r.chunks_exact(V).enumerate() { unsafe { o.at(i * VD + h * V, V) }.copy_from_slice(r) }
        });
        let mut sum = vec![0f32; VD];
        fast(|| for (i, y) in y.chunks_exact_mut(VD).enumerate() {
            let (n, v, g) = (1.0 / (i + 1) as f32, &v[i * VD..(i + 1) * VD], &vg[(i * 3 + 2) * VD..(i * 3 + 3) * VD]);
            for c in 0..VD { sum[c] += v[c]; y[c] = (y[c] + sum[c] * n * self.mean[c]) * sigmoid(g[c]) }
        });
        self.out.mul(&y, t)
    }
    fn run(&self, x: &mut [f32], t: usize) {
        let (old, d) = (x.to_vec(), x.len() / t);
        add(x, &ff(&self.ff1, x, t));
        add(x, &self.attend(&old, x, t));
        if let Some((c, f)) = &self.conv { add(x, &c.run(x, t)); add(x, &ff(f, x, t)) }
        let [s, off, n, mut sum] = self.norm;
        for (i, (x, o)) in x.chunks_exact_mut(d).zip(old.chunks_exact(d)).enumerate() {
            for (x, o) in x.iter_mut().zip(o) { *x = o + 0.25 * (*x - o) }
            sum += square(x) / d as f32;
            let m = s * ((n + (i + 1) as f32) / sum.max(1e-12)).sqrt() + off;
            for v in x { *v = (*v * m).clamp(-5.0, 5.0) }
        }
    }
}
impl Stack {
    fn run(&self, x: &mut [f32]) {
        let t = x.len() / (D0 * self.every);
        let mut a = self.down.mul(x, t);
        debug_assert_eq!(a.len(), t * self.dim);
        let mut sum: Vec<f32> = a.iter().map(|v| v * self.keep[0]).collect();
        scale(&mut a, self.gain);
        for (l, k) in self.layers.iter().zip(&self.keep[1..]) { l.run(&mut a, t); for (s, a) in sum.iter_mut().zip(&a) { *s += k * a } }
        add(x, &self.up.mul(&sum, t));
    }
}
impl Writer {
    /// Trạng thái sau 6 mảnh chữ gần nhất.
    fn run(&self, past: &[usize]) -> Vec<f32> {
        let mut h = vec![0f32; 4 * DD];
        for (t, h) in h.chunks_exact_mut(DD).enumerate() {
            for k in 0..3 { let e = &self.emb[past[t + k] * DD..][..DD]; for o in 0..DD { for i in 0..4 { h[o] += self.c1[(o * 4 + i) * 3 + k] * e[o / 4 * 4 + i] } } }
            for v in h { *v = v.max(0.0) }
        }
        let a: Vec<f32> = (0..DD).map(|o| self.c2b[o] + (0..4).map(|t| self.c2[o * 4 + t] * h[t * DD + o]).sum::<f32>()).collect();
        let g = self.inp.mul(&a, 1);
        let g: Vec<f32> = (0..DD / 2).map(|j| { let s = g[DD / 2 + j]; g[j] * s * sigmoid(s) }).collect();
        let r = self.out.mul(&g, 1);
        let y: Vec<f32> = (0..DD).map(|o| h[3 * DD + o] + self.gate * r[o] + self.lang[o]).collect();
        self.proj.mul(&y, 1)
    }
}
