//! Đọc thành tiếng ngay trên máy, tự viết, không thư viện: mở tệp GGUF, chạy mạng 8 bit, dựng âm 48 kHz.
//! Mỗi khung 80 ms gồm 16 mã: thân mạng 12 lớp nghĩ ra khung kế tiếp, một lớp nhỏ đọc lần lượt 16 mã, rồi bộ dựng âm đổi mã thành sóng.
use crate::{voice::{fast, half, par, softmax, unhalf, Mat, Out}, win::{CloseHandle, CreateFileMappingW, MapViewOfFile, UnmapViewOfFile, H as Handle}};
use std::{collections::{HashMap, VecDeque}, f32::consts::PI, fs::File, os::windows::io::AsRawHandle, path::Path, ptr::{null, null_mut}, sync::Arc};

pub const RATE: usize = 48000;
const H: usize = 768;
const Q: usize = 16;
const CODES: usize = 1024;
/// Mã chữ: bắt đầu nói, hết lời, chỗ của khung mẫu.
const TALK: usize = 5;
const STOP: usize = 6;
const REF: usize = 7;
type Res<T> = Result<T, String>;

// ---- Tệp GGUF ----
struct Tensor { dims: Vec<usize>, kind: u32, at: usize }
/// Tệp mô hình ánh xạ vào bộ nhớ: Windows nạp phần đang dùng và tự bỏ khi thiếu RAM.
struct Map { p: *const u8, n: usize }
unsafe impl Send for Map {}
unsafe impl Sync for Map {}
impl Map {
    fn open(p: &Path) -> Res<Arc<Map>> {
        let f = File::open(p).map_err(|e| e.to_string())?;
        let n = f.metadata().map_err(|e| e.to_string())?.len() as usize;
        unsafe {
            let m = CreateFileMappingW(f.as_raw_handle().cast(), null_mut(), 2, 0, 0, null());
            let v = if m.is_null() { m } else { MapViewOfFile(m, 4, 0, 0, 0) };
            if !m.is_null() { CloseHandle(m); }
            if v.is_null() { Err("không đọc được tệp giọng đọc".into()) } else { Ok(Arc::new(Map { p: v.cast(), n })) }
        }
    }
    fn all(&self) -> &[u8] { unsafe { std::slice::from_raw_parts(self.p, self.n) } }
}
impl Drop for Map { fn drop(&mut self) { unsafe { UnmapViewOfFile(self.p as Handle); } } }
struct Gguf { map: Arc<Map>, t: HashMap<String, Tensor>, base: usize, files: Vec<Vec<u8>> }
/// Đọc phần đầu tệp từ bộ nhớ.
struct Cur<'a>(&'a [u8], usize);
impl Cur<'_> {
    fn take(&mut self, n: usize) -> Res<&[u8]> { let b = self.1.checked_add(n).and_then(|e| self.0.get(self.1..e)).ok_or("tệp giọng đọc bị hỏng")?; self.1 += n; Ok(b) }
    fn u32(&mut self) -> Res<u32> { Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap())) }
    fn u64(&mut self) -> Res<usize> { Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()) as usize) }
    fn text(&mut self) -> Res<String> { let n = self.u64()?; Ok(String::from_utf8_lossy(self.take(n)?).into_owned()) }
    fn skip(&mut self, kind: u32) -> Res<()> { match kind { 0 | 1 | 7 => self.take(1).map(|_| ()), 2 | 3 => self.take(2).map(|_| ()), 4..=6 => self.take(4).map(|_| ()), 8 => self.text().map(|_| ()), 10..=12 => self.take(8).map(|_| ()), _ => Err("tệp giọng đọc lạ".into()) } }
}
impl Gguf {
    fn open(p: &Path) -> Res<Gguf> {
        let map = Map::open(p)?;
        let mut c = Cur(map.all(), 0);
        if c.take(4)? != b"GGUF" { return Err("tệp giọng đọc bị hỏng".into()) }
        c.u32()?;
        let (tensors, keys) = (c.u64()?, c.u64()?);
        // Tên dài nằm riêng trong một danh sách, vì GGUF chỉ cho tên ngắn.
        let (mut names, mut files, mut ends) = (vec![], vec![], vec![]);
        for _ in 0..keys {
            let (k, kind) = (c.text()?, c.u32()?);
            if kind != 9 { c.skip(kind)?; continue }
            let (kind, n) = (c.u32()?, c.u64()?);
            if k == "audiocpp.tensor_names" && kind == 8 { for _ in 0..n { names.push(c.text()?) } } else if k == "audiocpp.embedded_files.data" && kind == 0 { files = c.take(n)?.to_vec() } else if k == "audiocpp.embedded_files.offsets" && kind == 10 { for _ in 0..n { ends.push(c.u64()?) } } else { for _ in 0..n { c.skip(kind)? } }
        }
        let mut t = HashMap::new();
        for i in 0..tensors {
            let short = c.text()?;
            let n = c.u32()?;
            let mut dims = vec![];
            for _ in 0..n { dims.push(c.u64()?) }
            let (kind, at) = (c.u32()?, c.u64()?);
            t.insert(names.get(i).cloned().unwrap_or(short), Tensor { dims, kind, at });
        }
        let base = c.1.next_multiple_of(32);
        let files = ends.windows(2).filter_map(|w| files.get(w[0]..w[1]).map(<[u8]>::to_vec)).collect();
        Ok(Gguf { map, t, base, files })
    }
    /// Chỗ nằm của một khối trong tệp và kiểu số, sau khi so đúng số phần tử.
    fn raw(&self, k: &str, n: usize) -> Res<(usize, usize, u32)> {
        let t = self.t.get(k).filter(|t| t.dims.iter().product::<usize>() == n).ok_or_else(|| format!("giọng đọc thiếu {k}"))?;
        let size = match t.kind { 0 => n * 4, 1 | 30 => n * 2, 8 => n / 32 * 34, _ => return Err(format!("giọng đọc: kiểu số lạ ở {k}")) };
        let at = self.base + t.at;
        if at + size > self.map.n { return Err("tệp giọng đọc bị hỏng".into()) }
        Ok((at, at + size, t.kind))
    }
    fn vec(&self, k: &str, n: usize) -> Res<Vec<f32>> {
        let (from, to, kind) = self.raw(k, n)?;
        let b = &self.map.all()[from..to];
        let two = |c: &[u8]| u16::from_le_bytes([c[0], c[1]]);
        Ok(match kind {
            0 => b.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect(),
            1 => b.chunks_exact(2).map(|c| half(two(c))).collect(),
            30 => b.chunks_exact(2).map(|c| f32::from_bits((two(c) as u32) << 16)).collect(),
            _ => b.chunks_exact(34).flat_map(|c| { let s = half(two(c)); c[2..].iter().map(move |v| *v as i8 as f32 * s) }).collect(),
        })
    }
    fn mat(&self, k: &str, n: usize, w: usize) -> Res<Mat> { let v = self.vec(k, n * w)?; Ok(Mat::small(n, w, vec![], |o, i| v[o * w + i])) }
    fn q8(&self, k: &str, n: usize, w: usize) -> Res<Q8> {
        let (at, _, kind) = self.raw(k, n * w)?;
        if kind != 8 || w % 32 != 0 { return Err(format!("giọng đọc: {k} không phải 8 bit")) }
        Ok(Q8 { n, w, at, map: self.map.clone() })
    }
}

// ---- Phép tính ----
/// Ma trận 8 bit nằm trong tệp: mỗi 32 số là một thang 16 bit rồi tới các số.
struct Q8 { n: usize, w: usize, at: usize, map: Arc<Map> }
/// Một nhóm hàng đầu ra mỗi việc, vừa bộ nhớ đệm.
const ROWS: usize = 32;
impl Q8 {
    fn row(&self, i: usize) -> &[u8] { let g = self.w / 32 * 34; &self.map.all()[self.at + i * g..self.at + (i + 1) * g] }
    /// y = x Wᵀ cho mỗi hàng của x; x được làm tròn về 16 bit theo từng 32 số, gần như không mất gì.
    fn mul(&self, x: &[f32]) -> Vec<f32> {
        let (n, w, g) = (self.n, self.w, self.w / 32);
        let m = x.len() / w;
        let (mut qx, mut sx) = (vec![0i16; m * w], vec![0f32; m * g]);
        fast(|| for ((c, q), s) in x.chunks_exact(32).zip(qx.chunks_exact_mut(32)).zip(&mut sx) {
            let top = c.iter().fold(0f32, |a, v| if v.abs() > a { v.abs() } else { a });
            if top == 0.0 { continue }
            *s = top / 32767.0;
            let k = 32767.0 / top;
            for (q, v) in q.iter_mut().zip(c) { let r = v * k; *q = (r + if r < 0.0 { -0.5 } else { 0.5 }) as i32 as i16 }
        });
        let mut y = vec![0.0; m * n];
        let out = Out(y.as_mut_ptr());
        par(n.div_ceil(ROWS), m * n * w > 60_000, &|j| {
            for i in 0..m { for o in j * ROWS..((j + 1) * ROWS).min(n) {
                let v = dot8(&qx[i * w..(i + 1) * w], &sx[i * g..(i + 1) * g], self.row(o));
                unsafe { *out.ptr().add(i * n + o) = v }
            } }
        });
        y
    }
}
fn dot8(x: &[i16], sx: &[f32], w: &[u8]) -> f32 {
    #[target_feature(enable = "avx2,fma,f16c")]
    unsafe fn go(x: &[i16], sx: &[f32], w: &[u8]) -> f32 {
        use std::arch::x86_64::*;
        let mut a = _mm256_setzero_ps();
        for b in 0..sx.len().min(x.len() / 32).min(w.len() / 34) {
            let (x, w) = (x.as_ptr().add(b * 32), w.as_ptr().add(b * 34));
            let s = _mm_cvtss_f32(_mm_cvtph_ps(_mm_cvtsi32_si128(w.cast::<u16>().read_unaligned() as i32)));
            let w = w.add(2);
            let p = _mm256_madd_epi16(_mm256_loadu_si256(x.cast()), _mm256_cvtepi8_epi16(_mm_loadu_si128(w.cast())));
            let q = _mm256_madd_epi16(_mm256_loadu_si256(x.add(16).cast()), _mm256_cvtepi8_epi16(_mm_loadu_si128(w.add(16).cast())));
            a = _mm256_fmadd_ps(_mm256_set1_ps(sx[b] * s), _mm256_cvtepi32_ps(_mm256_add_epi32(p, q)), a);
        }
        let h = _mm_add_ps(_mm256_castps256_ps128(a), _mm256_extractf128_ps(a, 1));
        let h = _mm_add_ps(h, _mm_movehl_ps(h, h));
        _mm_cvtss_f32(_mm_add_ss(h, _mm_shuffle_ps(h, h, 1)))
    }
    if crate::voice::avx() { return unsafe { go(x, sx, w) } }
    x.chunks_exact(32).zip(w.chunks_exact(34)).zip(sx).map(|((x, w), a)| x.iter().zip(&w[2..]).map(|(x, w)| *x as i32 * *w as i8 as i32).sum::<i32>() as f32 * a * half(u16::from_le_bytes([w[0], w[1]]))).sum()
}
/// Bảng số 16 bit nằm trong tệp, đọc tới hàng nào đổi hàng đó.
struct Half { at: usize, map: Arc<Map> }
impl Half {
    fn row(&self, i: usize, o: &mut [f32; H]) {
        let b = &self.map.all()[self.at + i * H * 2..self.at + (i + 1) * H * 2];
        if crate::voice::avx() { unhalf(unsafe { std::slice::from_raw_parts(b.as_ptr().cast(), H) }, o) } else { for (o, b) in o.iter_mut().zip(b.chunks_exact(2)) { *o = half(u16::from_le_bytes([b[0], b[1]])) } }
    }
    fn heads(&self, v: &[f32]) -> Vec<f32> { let mut o = [0.0; H]; (0..CODES).map(|i| { self.row(i, &mut o); fast(|| dot(&o, v)) }).collect() }
}
#[inline(always)] fn dot(x: &[f32], y: &[f32]) -> f32 {
    let mut a = [0f32; 16];
    let (p, q) = (x.chunks_exact(16), y.chunks_exact(16));
    let rest: f32 = p.remainder().iter().zip(q.remainder()).map(|(x, y)| x * y).sum();
    for (x, y) in p.zip(q) { for i in 0..16 { a[i] += x[i] * y[i] } }
    a.iter().sum::<f32>() + rest
}
/// Chia từng hàng cho căn trung bình bình phương rồi nhân thang.
fn rms(x: &mut [f32], g: &[f32]) { fast(|| for r in x.chunks_exact_mut(g.len()) { let k = 1.0 / (dot(r, r) / r.len() as f32 + 1e-6).sqrt(); for (v, g) in r.iter_mut().zip(g) { *v *= k * g } }) }
/// Trừ trung bình, chia độ lệch, rồi nhân thang và cộng độ dời.
fn level(x: &mut [f32], g: &[f32], b: &[f32]) {
    for r in x.chunks_exact_mut(g.len()) {
        let n = r.len() as f32;
        let mid = r.iter().sum::<f32>() / n;
        let k = 1.0 / (r.iter().map(|v| (v - mid) * (v - mid)).sum::<f32>() / n + 1e-5).sqrt();
        for ((v, g), b) in r.iter_mut().zip(g).zip(b) { *v = (*v - mid) * k * g + b }
    }
}
fn gelu(x: &mut [f32]) {
    fast(|| for v in x {
        let z = v.abs() * std::f32::consts::FRAC_1_SQRT_2;
        let t = 1.0 / (1.0 + 0.3275911 * z);
        let e = 1.0 - t * (0.2548296 + t * (-0.28449672 + t * (1.4214138 + t * (-1.4531521 + t * 1.0614054)))) * crate::voice::exp(-z * z);
        *v = 0.5 * (*v + v.abs() * e);
    })
}
fn add(x: &mut [f32], y: &[f32]) { for (a, b) in x.iter_mut().zip(y) { *a += b } }

/// Khoá và giá trị đã tính của các bước trước; mỗi đầu một dải liền, chỉ giữ `keep` bước cuối.
#[derive(Default)] struct Past { k: Vec<Vec<f32>>, v: Vec<Vec<f32>> }
impl Past {
    fn push(&mut self, head: usize, k: &[f32], v: &[f32]) {
        if self.k.len() <= head { self.k.resize(head + 1, vec![]); self.v.resize(head + 1, vec![]) }
        // Lớn thêm từng phần tư, không gấp đôi, cho đỡ tốn RAM.
        for (o, x) in [(&mut self.k[head], k), (&mut self.v[head], v)] { if o.capacity() - o.len() < x.len() { o.reserve_exact(x.len().max(o.len() / 4)) } o.extend_from_slice(x) }
    }
    /// Bỏ bớt bước cũ; dồn một lần nhiều cho đỡ chép.
    fn trim(&mut self, d: usize, keep: usize) { for x in self.k.iter_mut().chain(&mut self.v) { let n = x.len() / d; if n > keep * 5 / 4 { x.drain(..(n - keep) * d); } } }
}
/// Chú ý nhân quả. `q` là T hàng, mỗi hàng `heads` đầu rộng `d`; khoá mới đã nằm trong `past`. Mỗi bước chỉ nhìn `window` bước gần nhất.
fn attend(q: &[f32], heads: usize, d: usize, past: &Past, window: usize) -> Vec<f32> {
    let (w, share) = (heads * d, heads / past.k.len());
    let t = q.len() / w;
    let mut y = vec![0.0; q.len()];
    let out = Out(y.as_mut_ptr());
    let all = past.k[0].len() / d;
    par(heads, t * all * w > 60_000, &|h| fast(|| {
        let (k, v) = (&past.k[h / share], &past.v[h / share]);
        let mut a = vec![0.0; all];
        for i in 0..t {
            let end = all - t + i + 1;
            let from = end.saturating_sub(window);
            let (q, a) = (&q[i * w + h * d..i * w + (h + 1) * d], &mut a[from..end]);
            let s = 1.0 / (d as f32).sqrt();
            for (a, k) in a.iter_mut().zip(k[from * d..end * d].chunks_exact(d)) { *a = dot(q, k) * s }
            softmax(a);
            let y = unsafe { out.at(i * w + h * d, d) };
            for (a, v) in a.iter().zip(v[from * d..end * d].chunks_exact(d)) { for (y, v) in y.iter_mut().zip(v) { *y += a * v } }
        }
    }));
    y
}
/// Xoay vị trí. `pairs`: cặp số nằm liền nhau, nếu không thì nửa đầu đi với nửa sau.
fn turn(x: &mut [f32], d: usize, heads: usize, at: usize, pairs: bool) {
    let f: Vec<f32> = (0..d / 2).map(|i| 10000f32.powf(-2.0 * i as f32 / d as f32)).collect();
    for (t, row) in x.chunks_exact_mut(d * heads).enumerate() {
        let r: Vec<(f32, f32)> = f.iter().map(|f| ((at + t) as f32 * f).sin_cos()).collect();
        for h in row.chunks_exact_mut(d) { for (i, (s, c)) in r.iter().enumerate() {
            let (a, b) = if pairs { (2 * i, 2 * i + 1) } else { (i, i + d / 2) };
            (h[a], h[b]) = (h[a] * c - h[b] * s, h[a] * s + h[b] * c);
        } }
    }
}

// ---- Thân mạng ----
struct Gate { gate: Q8, up: Q8, down: Q8 }
impl Gate { fn run(&self, x: &[f32]) -> Vec<f32> { let (mut a, b) = (self.gate.mul(x), self.up.mul(x)); crate::voice::silu(&mut a); for (a, b) in a.iter_mut().zip(b) { *a *= b } self.down.mul(&a) } }
struct Layer { n1: Vec<f32>, n2: Vec<f32>, q: Q8, k: Q8, v: Q8, o: Q8, qn: Vec<f32>, kn: Vec<f32>, ff: Gate }
struct Small { n1: Vec<f32>, n2: Vec<f32>, qkv: Q8, o: Q8, qn: Vec<f32>, kn: Vec<f32>, ff: Gate }
pub struct Voice { anchor: Vec<f32>, codes: Vec<u16> }
pub struct Tts { layers: Vec<Layer>, norm: Vec<f32>, small: Small, slot: Vec<f32>, small_norm: Vec<f32>, text: Vec<f32>, audio: Vec<Half>, xw: Vec<f32>, xb: Vec<f32>, xg: Vec<f32>, xo: Vec<f32>, codec: Codec }
/// Cách chọn mã; `heat` bằng 0 thì luôn lấy mã chắc nhất.
#[derive(Clone, Copy)] pub struct Pick { pub heat: f32, pub seed: u64 }
impl Default for Pick { fn default() -> Pick { Pick { heat: 0.8, seed: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) } } }

/// Tệp tokenizer.json nằm trong mô hình.
pub fn tokenizer(p: &Path) -> Res<String> { Gguf::open(p)?.files.into_iter().filter_map(|f| String::from_utf8(f).ok()).find(|f| f.contains("\"merges\"")).ok_or("tệp giọng đọc bị hỏng".into()) }

impl Tts {
    pub fn load(p: &Path) -> Res<Tts> {
        let g = Gguf::open(p)?;
        let m = "model_weights/";
        let mut layers = vec![];
        for i in 0..12 {
            let k = format!("{m}semantic_backbone.layers.{i}.");
            layers.push(Layer {
                n1: g.vec(&format!("{k}input_layernorm.weight"), H)?, n2: g.vec(&format!("{k}post_attention_layernorm.weight"), H)?,
                q: g.q8(&format!("{k}self_attn.q_proj.weight"), H, H)?, k: g.q8(&format!("{k}self_attn.k_proj.weight"), 256, H)?, v: g.q8(&format!("{k}self_attn.v_proj.weight"), 256, H)?, o: g.q8(&format!("{k}self_attn.o_proj.weight"), H, H)?,
                qn: g.vec(&format!("{k}self_attn.q_norm.weight"), 64)?, kn: g.vec(&format!("{k}self_attn.k_norm.weight"), 64)?,
                ff: Gate { gate: g.q8(&format!("{k}mlp.gate_proj.weight"), 3072, H)?, up: g.q8(&format!("{k}mlp.up_proj.weight"), 3072, H)?, down: g.q8(&format!("{k}mlp.down_proj.weight"), H, 3072)? },
            });
        }
        let k = format!("{m}acoustic_decoder.layers.0.");
        let small = Small {
            n1: g.vec(&format!("{k}norm1.weight"), H)?, n2: g.vec(&format!("{k}norm2.weight"), H)?, qkv: g.q8(&format!("{k}attn.qkv.weight"), 3 * H, H)?, o: g.q8(&format!("{k}attn.o_proj.weight"), H, H)?,
            qn: g.vec(&format!("{k}attn.q_norm.weight"), 96)?, kn: g.vec(&format!("{k}attn.k_norm.weight"), 96)?,
            ff: Gate { gate: g.q8(&format!("{k}ff_gate.weight"), 2048, H)?, up: g.q8(&format!("{k}ff_up.weight"), 2048, H)?, down: g.q8(&format!("{k}ff_down.weight"), H, 2048)? },
        };
        let mut audio = vec![];
        for i in 0..Q { let k = format!("{m}audio_embeddings.{i}.weight");
            let (at, _, kind) = g.raw(&k, CODES * H)?;
            if kind != 1 { return Err(format!("giọng đọc: {k} không phải 16 bit")) }
            audio.push(Half { at, map: g.map.clone() }) }
        Ok(Tts {
            layers, small, audio, norm: g.vec(&format!("{m}semantic_backbone.norm.weight"), H)?, slot: g.vec(&format!("{m}acoustic_decoder.slot_pos_emb.weight"), 17 * H)?, small_norm: g.vec(&format!("{m}acoustic_decoder.norm.weight"), H)?,
            text: g.vec(&format!("{m}text_embeddings.weight"), 419 * H)?, xw: g.vec(&format!("{m}xvec_proj.0.weight"), H * 192)?, xb: g.vec(&format!("{m}xvec_proj.0.bias"), H)?, xg: g.vec(&format!("{m}xvec_proj.1.weight"), H)?, xo: g.vec(&format!("{m}xvec_proj.1.bias"), H)?,
            codec: Codec::load(&g)?,
        })
    }
    /// Giọng mẫu: 192 số tả chất giọng và các khung mã của một câu mẫu.
    pub fn voice(&self, who: &[f32], codes: &[u16]) -> Voice {
        let mut a: Vec<f32> = self.xw.chunks_exact(192).zip(&self.xb).map(|(w, b)| dot(w, who) + b).collect();
        level(&mut a, &self.xg, &self.xo);
        Voice { anchor: a, codes: codes.to_vec() }
    }
    fn row(&self, text: usize, codes: &[u16], anchor: &[f32]) -> Vec<f32> {
        let mut x = self.text[text * H..(text + 1) * H].to_vec();
        for (e, c) in self.audio.iter().zip(codes) { let mut r = [0.0; H]; e.row(*c as usize, &mut r); add(&mut x, &r) }
        add(&mut x, anchor);
        x
    }
    /// Chạy thân mạng cho các hàng mới, trả về hàng cuối.
    fn step(&self, mut x: Vec<f32>, past: &mut [Past], at: usize) -> Vec<f32> {
        for (l, p) in self.layers.iter().zip(past) {
            let mut a = x.clone();
            rms(&mut a, &l.n1);
            let (mut q, mut k, v) = (l.q.mul(&a), l.k.mul(&a), l.v.mul(&a));
            rms(&mut q, &l.qn);
            rms(&mut k, &l.kn);
            turn(&mut q, 64, 12, at, false);
            turn(&mut k, 64, 4, at, false);
            for (k, v) in k.chunks_exact(256).zip(v.chunks_exact(256)) { for h in 0..4 { p.push(h, &k[h * 64..(h + 1) * 64], &v[h * 64..(h + 1) * 64]) } }
            add(&mut x, &l.o.mul(&attend(&q, 12, 64, p, usize::MAX)));
            let mut a = x.clone();
            rms(&mut a, &l.n2);
            add(&mut x, &l.ff.run(&a));
        }
        let mut h = x.split_off(x.len() - H);
        rms(&mut h, &self.norm);
        h
    }
    /// Lớp nhỏ: thêm các hàng ở vị trí `at` của khung.
    fn inner(&self, mut x: Vec<f32>, p: &mut Past, at: usize) -> Vec<f32> {
        let l = &self.small;
        add(&mut x, &self.slot[at * H..]);
        let mut a = x.clone();
        rms(&mut a, &l.n1);
        let y = l.qkv.mul(&a);
        let mut q = vec![];
        for r in y.chunks_exact(3 * H) {
            q.extend_from_slice(&r[..H]);
            let mut k = r[H..2 * H].to_vec();
            rms(&mut k, &l.kn);
            for h in 0..8 { p.push(h, &k[h * 96..(h + 1) * 96], &r[2 * H + h * 96..2 * H + (h + 1) * 96]) }
        }
        rms(&mut q, &l.qn);
        add(&mut x, &l.o.mul(&attend(&q, 8, 96, p, usize::MAX)));
        let mut a = x.clone();
        rms(&mut a, &l.n2);
        add(&mut x, &l.ff.run(&a));
        rms(&mut x, &self.small_norm);
        x
    }
    /// Đọc một câu. `ids` là phiên âm đã đổi ra số; `cap` là số khung nhiều nhất; `play` nhận từng đoạn sóng và trả về false để dừng.
    pub fn speak(&self, ids: &[u16], voice: &Voice, cap: usize, pick: Pick, mut play: impl FnMut(&[f32]) -> bool) -> Vec<[u16; Q]> {
        let mut x = vec![];
        for id in [16, 3].iter().chain(ids).chain(&[4]) { x.extend(self.row(*id as usize, &[], &voice.anchor)) }
        for c in voice.codes.chunks_exact(Q) { x.extend(self.row(REF, c, &voice.anchor)) }
        let (mut past, mut at): (Vec<Past>, _) = ((0..12).map(|_| Past::default()).collect(), x.len() / H);
        let mut h = self.step(x, &mut past, 0);
        let (mut old, mut dice, mut wave, mut out, mut sent): (Vec<VecDeque<u16>>, _, _, Vec<[u16; Q]>, _) = (vec![VecDeque::new(); Q], pick.seed | 1, self.codec.start(), vec![], 0);
        loop {
            let mut p = Past::default();
            let mut two = h;
            two.extend_from_slice(&self.text[TALK * H..(TALK + 1) * H]);
            let two = self.inner(two, &mut p, 0);
            let end = { let y = heads(&self.text, &two[..H]); (0..y.len()).max_by(|a, b| y[*a].total_cmp(&y[*b])) == Some(STOP) };
            let mut v = two[H..].to_vec();
            let mut f = [0u16; Q];
            for i in 0..Q {
                let c = choose(self.audio[i].heads(&v), &old[i], pick.heat, &mut dice);
                f[i] = c;
                old[i].push_back(c);
                if old[i].len() > 64 { old[i].pop_front(); }
                if i + 1 < Q { let mut r = [0.0; H]; self.audio[i].row(c as usize, &mut r); v = self.inner(r.to_vec(), &mut p, i + 2) }
            }
            out.push(f);
            let end = end || out.len() >= cap;
            // Đoạn đầu ngắn để có tiếng sớm, sau đó dài hơn cho nhẹ máy.
            if end || out.len() - sent >= if sent < 12 { 4 } else { 8 } {
                if !play(&self.codec.wave(&out[sent..], &mut wave)) || end { return out }
                sent = out.len();
            }
            h = self.step(self.row(TALK, &f, &voice.anchor), &mut past, at);
            at += 1;
        }
    }
}
/// Điểm của từng mã: tích của `v` với từng hàng.
fn heads(w: &[f32], v: &[f32]) -> Vec<f32> { fast(|| w.chunks_exact(H).map(|r| dot(r, v)).collect()) }
/// Chọn một mã: phạt mã vừa dùng, giữ 25 mã cao nhất và 95% xác suất, rồi rút thăm.
fn choose(mut y: Vec<f32>, old: &VecDeque<u16>, heat: f32, dice: &mut u64) -> u16 {
    let mut seen: Vec<u16> = old.iter().copied().collect();
    seen.sort_unstable();
    seen.dedup();
    for c in seen { let v = &mut y[c as usize]; *v = if *v < 0.0 { *v * 1.2 } else { *v / 1.2 } }
    let mut i: Vec<u16> = (0..y.len() as u16).collect();
    let by = |a: &u16, b: &u16| y[*b as usize].total_cmp(&y[*a as usize]);
    i.select_nth_unstable_by(24, by);
    i.truncate(25);
    i.sort_by(by);
    if heat <= 0.0 { return i[0] }
    let mut p: Vec<f32> = i.iter().map(|c| y[*c as usize] / heat).collect();
    softmax(&mut p);
    let mut sum = 0.0;
    let n = p.iter().position(|v| { sum += v; sum >= 0.95 }).map_or(p.len(), |n| n + 1);
    *dice ^= *dice << 13; *dice ^= *dice >> 7; *dice ^= *dice << 17;
    let mut r = (*dice >> 40) as f32 / (1u64 << 24) as f32 * p[..n].iter().sum::<f32>();
    for (c, v) in i[..n].iter().zip(&p) { r -= v; if r < 0.0 { return *c } }
    i[0]
}

// ---- Dựng âm ----
const D: usize = 256;
struct Block { g1: Vec<f32>, b1: Vec<f32>, g2: Vec<f32>, b2: Vec<f32>, s1: Vec<f32>, s2: Vec<f32>, qkv: Mat, o: Mat, up: Mat, down: Mat }
/// Một chặng: chẻ mỗi bước thành `patch` bước ngắn hơn rồi qua vài lớp chú ý nhìn lại `window` bước.
struct Stage { patch: usize, window: usize, input: Mat, output: Mat, blocks: Vec<Block> }
struct Codec { books: Vec<(Vec<f32>, Mat)>, bias: Vec<f32>, out: Mat, stages: Vec<Stage> }
struct Wave { past: Vec<Vec<Past>>, at: usize }
/// Trọng số dạng hướng nhân độ dài: mỗi hàng đầu ra có một độ dài riêng.
fn aimed(g: &Gguf, k: &str, n: usize, w: usize) -> Res<Mat> {
    let (len, v, b) = (g.vec(&format!("{k}.parametrizations.weight.original0"), n)?, g.vec(&format!("{k}.parametrizations.weight.original1"), n * w)?, g.vec(&format!("{k}.bias"), n)?);
    let s: Vec<f32> = v.chunks_exact(w).zip(len).map(|(r, l)| l / dot(r, r).sqrt()).collect();
    Ok(Mat::new(n, w, b, |o, i| v[o * w + i] * s[o]))
}
impl Codec {
    fn load(g: &Gguf) -> Res<Codec> {
        let m = "speech_tokenizer_weights/";
        let mut books = vec![];
        let mut bias = vec![0.0; 512];
        for i in 0..Q {
            let k = format!("{m}quantizer.quantizers.{i}.");
            let mut o = aimed(g, &format!("{k}out_proj"), 512, 8)?;
            add(&mut bias, &o.b);
            o.b.clear();
            books.push((g.vec(&format!("{k}codebook.weight"), CODES * 8)?, o));
        }
        let mut stages = vec![];
        for (i, patch, from, to, n, window) in [(1, 4, 192, 768, 4, 500), (3, 2, 384, 768, 2, 800), (5, 2, 384, 768, 2, 1200), (7, 2, 384, 240, 4, 1600)] {
            let k = format!("{m}decoder.{i}.");
            let mut blocks = vec![];
            for j in 0..n {
                let k = format!("{k}transformer.layers.{j}.");
                blocks.push(Block {
                    g1: g.vec(&format!("{k}norm1.weight"), D)?, b1: g.vec(&format!("{k}norm1.bias"), D)?, g2: g.vec(&format!("{k}norm2.weight"), D)?, b2: g.vec(&format!("{k}norm2.bias"), D)?,
                    s1: g.vec(&format!("{k}layer_scale_1.scale"), D)?, s2: g.vec(&format!("{k}layer_scale_2.scale"), D)?,
                    qkv: g.mat(&format!("{k}self_attn.in_proj.weight"), 3 * D, D)?, o: g.mat(&format!("{k}self_attn.out_proj.weight"), D, D)?, up: g.mat(&format!("{k}ffn.0.weight"), 4 * D, D)?, down: g.mat(&format!("{k}ffn.2.weight"), D, 4 * D)?,
                });
            }
            stages.push(Stage { patch, window, input: g.mat(&format!("{k}input_proj.weight"), D, from)?, output: g.mat(&format!("{k}output_proj.weight"), to, D)?, blocks });
        }
        Ok(Codec { books, bias, out: aimed(g, &format!("{m}quantizer.output_proj"), H, 512)?, stages })
    }
    fn start(&self) -> Wave { Wave { past: self.stages.iter().map(|s| s.blocks.iter().map(|_| Past::default()).collect()).collect(), at: 0 } }
    /// Đổi vài khung mã thành sóng một kênh, nối liền với phần đã dựng.
    fn wave(&self, codes: &[[u16; Q]], s: &mut Wave) -> Vec<f32> {
        let mut z = self.bias.repeat(codes.len());
        for (i, (book, up)) in self.books.iter().enumerate() {
            let x: Vec<f32> = codes.iter().flat_map(|c| book[c[i] as usize * 8..(c[i] as usize + 1) * 8].iter().copied()).collect();
            add(&mut z, &up.mul(&x, codes.len()));
        }
        let mut x = self.out.mul(&z, codes.len());
        let (mut wide, mut at) = (H, s.at);
        s.at += codes.len();
        for (st, past) in self.stages.iter().zip(&mut s.past) {
            // Kênh thứ d*patch + h của một bước thành kênh d của bước ngắn thứ h.
            let d = wide / st.patch;
            let y: Vec<f32> = x.chunks_exact(wide).flat_map(|r| (0..st.patch).flat_map(move |h| (0..d).map(move |c| r[c * st.patch + h]))).collect();
            let t = y.len() / d;
            at *= st.patch;
            let mut y = st.input.mul(&y, t);
            for (b, p) in st.blocks.iter().zip(past) {
                let mut a = y.clone();
                level(&mut a, &b.g1, &b.b1);
                let a = b.qkv.mul(&a, t);
                let (mut q, mut k) = (Vec::with_capacity(t * D), Vec::with_capacity(t * D));
                for r in a.chunks_exact(3 * D) { q.extend_from_slice(&r[..D]); k.extend_from_slice(&r[D..2 * D]) }
                turn(&mut q, 64, 4, at, true);
                turn(&mut k, 64, 4, at, true);
                for (k, r) in k.chunks_exact(D).zip(a.chunks_exact(3 * D)) { for h in 0..4 { p.push(h, &k[h * 64..(h + 1) * 64], &r[2 * D + h * 64..2 * D + (h + 1) * 64]) } }
                let a = b.o.mul(&attend(&q, 4, 64, p, st.window), t);
                p.trim(64, st.window);
                for (y, a) in y.chunks_exact_mut(D).zip(a.chunks_exact(D)) { for i in 0..D { y[i] += a[i] * b.s1[i] } }
                let mut a = y.clone();
                level(&mut a, &b.g2, &b.b2);
                let mut a = b.up.mul(&a, t);
                gelu(&mut a);
                let a = b.down.mul(&a, t);
                for (y, a) in y.chunks_exact_mut(D).zip(a.chunks_exact(D)) { for i in 0..D { y[i] += a[i] * b.s2[i] } }
            }
            x = st.output.mul(&y, t);
            wide = st.output.n;
        }
        // Hai kênh nằm xen kẽ; loa chỉ cần một.
        x.chunks_exact(2).map(|c| (c[0] + c[1]) / 2.0).collect()
    }
}
/// Làm êm đoạn cuối để không có tiếng "bụp".
pub fn fade(x: &mut [f32]) { let n = x.len().min(RATE / 100); let from = x.len() - n; for (i, v) in x[from..].iter_mut().enumerate() { *v *= 0.5 + 0.5 * (PI * i as f32 / n as f32).cos() } }

#[cfg(test)]
mod tests { use super::*;
    /// So với bản Python gốc: `TTS_GGUF` là mô hình, `TTS_REF` là thư mục kết quả của bản gốc.
    #[test] #[ignore] fn same_as_python() {
        let dir = std::path::PathBuf::from(std::env::var("TTS_REF").unwrap());
        let t = std::time::Instant::now();
        let m = Tts::load(Path::new(&std::env::var("TTS_GGUF").unwrap())).unwrap();
        println!("nạp {:?}", t.elapsed());
        let r = std::fs::read_to_string(dir.join("ref.txt")).unwrap();
        let l: Vec<&str> = r.lines().collect();
        for (i, c) in l.chunks_exact(3).enumerate() {
            let n: Vec<u16> = c[0].split(' ').map(|x| x.parse().unwrap()).collect();
            let want: Vec<u16> = c[1].split(' ').map(|x| x.parse().unwrap()).collect();
            let vs = crate::say::voices();
            let v = &vs[n[0] as usize];
            let v = m.voice(&v.who, &v.codes);
            let mut x = vec![];
            for id in [16u16, 3].iter().chain(&n[1..]).chain(&[4]) { x.extend(m.row(*id as usize, &[], &v.anchor)) }
            for c in v.codes.chunks_exact(Q) { x.extend(m.row(REF, c, &v.anchor)) }
            let h = m.step(x, &mut (0..12).map(|_| Past::default()).collect::<Vec<_>>(), 0);
            let w: Vec<f32> = c[2].split(' ').map(|x| x.parse().unwrap()).collect();
            println!("câu {i}: khung đầu giống {:.9}", dot(&h, &w) / (dot(&h, &h) * dot(&w, &w)).sqrt());
            let (t, mut first, mut y) = (std::time::Instant::now(), None, vec![]);
            let got: Vec<u16> = m.speak(&n[1..], &v, 300, Pick { heat: 0.0, seed: 1 }, |a| { first.get_or_insert(t.elapsed()); y.extend_from_slice(a); true }).concat();
            let took = t.elapsed();
            let same = got.iter().zip(&want).take_while(|(a, b)| a == b).count();
            println!("  khung {} / {}; mã giống liền từ đầu {same} / {}; giống {}", got.len() / Q, want.len() / Q, want.len(), got.iter().zip(&want).filter(|(a, b)| a == b).count());
            println!("  tiếng đầu {first:?}; {took:?} cho {:.2} giây", y.len() as f32 / RATE as f32);
            // Bộ dựng âm: cùng mã thì phải ra cùng sóng, dù chia đoạn khác nhau.
            let f: Vec<[u16; Q]> = want.chunks_exact(Q).map(|c| c.try_into().unwrap()).collect();
            let mut s = m.codec.start();
            let a: Vec<f32> = f.chunks(5).flat_map(|c| m.codec.wave(c, &mut s)).collect();
            let b: Vec<f32> = std::fs::read(dir.join(format!("ref{i}.f32"))).unwrap().chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
            assert_eq!(a.len(), b.len());
            println!("  sóng lệch nhiều nhất {:.6}, to nhất {:.3}", a.iter().zip(&b).fold(0f32, |m, (a, b)| m.max((a - b).abs())), b.iter().fold(0f32, |m, v| m.max(v.abs())));
        }
    }
}
