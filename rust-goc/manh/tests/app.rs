//! Bài kiểm tra chung trên file exe thật: tốc độ mở, RAM, CPU, rò bộ nhớ, cấu hình hỏng, chạy một bản, tắt êm, cỡ file.
//! Chạy: `cargo test --release --test app -- --ignored --nocapture`. Mở cửa sổ khoảng 10 giây; dữ liệu nằm ở thư mục tạm, không đụng tới dữ liệu thật.
#![cfg(windows)]
use std::{ffi::c_void, fs, os::windows::io::AsRawHandle, path::PathBuf, process::{Child, Command}, ptr::null, thread::sleep, time::{Duration, Instant}};

// Mức tối đa. Chỉnh theo app: app có mô hình hay ảnh lớn thì nâng RAM, nhưng phải có lý do.
const OPEN_MS: u128 = 500;
const RAM_MB: f64 = 30.0;
const IDLE_CPU: f64 = 0.5; // % của một nhân
const LEAK_MB: f64 = 1.0;
const CLOSE_MS: u128 = 2000;
const EXE_MB: f64 = 5.0;

type H = *mut c_void;
#[link(name = "user32")] extern "system" { fn FindWindowW(c: *const u16, n: *const u16) -> H; fn IsWindowVisible(h: H) -> i32; fn PostMessageW(h: H, m: u32, w: usize, l: isize) -> i32; fn SendMessageTimeoutW(h: H, m: u32, w: usize, l: isize, f: u32, ms: u32, r: *mut usize) -> isize; fn GetGuiResources(p: H, f: u32) -> u32; }
#[link(name = "kernel32")] extern "system" { fn K32GetProcessMemoryInfo(p: H, m: *mut Memory, n: u32) -> i32; fn QueryProcessCycleTime(p: H, n: *mut u64) -> i32; fn GetCurrentProcess() -> H; fn GetProcessHandleCount(p: H, n: *mut u32) -> i32; }
#[repr(C)] #[derive(Default)] struct Memory { cb: u32, faults: u32, peak: usize, work: usize, pool: [usize; 4], page: usize, page_peak: usize, private: usize }

fn window() -> H { let c: Vec<u16> = env!("CARGO_PKG_NAME").encode_utf16().chain([0]).collect(); unsafe { FindWindowW(c.as_ptr(), null()) } }
fn exe() -> PathBuf { env!(concat!("CARGO_BIN_EXE_", env!("CARGO_PKG_NAME"))).into() }
fn until(ms: u128, f: impl Fn() -> bool) -> Option<u128> { let t = Instant::now(); while t.elapsed().as_millis() < ms { if f() { return Some(t.elapsed().as_millis()) } sleep(Duration::from_millis(2)) } None }

/// Thư mục dữ liệu tạm, tự xoá kể cả khi test hỏng.
struct Temp(PathBuf);
impl Drop for Temp { fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0); } }
/// Một lần chạy app trong thư mục dữ liệu riêng. Test hỏng giữa chừng thì app vẫn được tắt.
struct Run(Child);
impl Drop for Run { fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); } }
impl Run {
    fn open(data: &PathBuf) -> (Run, u128) {
        let t = Instant::now();
        let r = Run(Command::new(exe()).arg("--portable").env("APPDATA", data).spawn().unwrap());
        until(5000, || { let h = window(); !h.is_null() && unsafe { IsWindowVisible(h) } != 0 }).expect("app không hiện cửa sổ");
        assert!(r.answers(), "cửa sổ không phản hồi");
        (r, t.elapsed().as_millis())
    }
    /// Luồng giao diện còn trả lời không, tức app không bị đơ.
    fn answers(&self) -> bool { let mut r = 0; unsafe { SendMessageTimeoutW(window(), 0, 0, 0, 2, 1000, &mut r) != 0 } }
    fn h(&self) -> H { self.0.as_raw_handle() as H }
    /// RAM riêng và RAM tổng, tính bằng MB.
    fn ram(&self) -> (f64, f64) { let mut m = Memory { cb: size_of::<Memory>() as u32, ..Default::default() }; assert!(unsafe { K32GetProcessMemoryInfo(self.h(), &mut m, m.cb) } != 0); (m.private as f64 / 1048576.0, m.work as f64 / 1048576.0) }
    /// Phần trăm một nhân CPU đã dùng trong `secs` giây. Đếm chu kỳ, vì đồng hồ thường của Windows nhảy từng 15 ms, quá thô.
    fn cpu(&self, secs: f64) -> f64 {
        let count = |h: H| { let mut n = 0; assert!(unsafe { QueryProcessCycleTime(h, &mut n) } != 0); n as f64 };
        let used = |h: H, wait: &dyn Fn()| { let (t, n) = (Instant::now(), count(h)); wait(); (count(h) - n) / t.elapsed().as_secs_f64() };
        let app = used(self.h(), &|| sleep(Duration::from_secs_f64(secs)));
        // Mốc: chính test này chạy hết một nhân trong 0,2 giây.
        let full = used(unsafe { GetCurrentProcess() }, &|| { let t = Instant::now(); while t.elapsed().as_millis() < 200 { std::hint::spin_loop() } });
        app / full * 100.0
    }
    /// Số tài nguyên đang giữ: handle, GDI, USER.
    fn held(&self) -> [u32; 3] { let mut n = 0; unsafe { GetProcessHandleCount(self.h(), &mut n); [n, GetGuiResources(self.h(), 0), GetGuiResources(self.h(), 1)] } }
    /// Dùng liên tục: rê chuột, cuộn, Tab. Không bấm nút nên không gây ra hành động thật nào.
    fn busy(&self, n: usize) {
        for i in 0..n {
            let at = ((i * 37 % 560) << 16 | (i * 23 % 400)) as isize;
            unsafe { PostMessageW(window(), 0x200, 0, at); PostMessageW(window(), 0x20A, (if i % 40 < 20 { 120usize } else { 0xff88 }) << 16, at); if i % 5 == 0 { PostMessageW(window(), 0x100, 9, 0); } }
            if i % 10 == 0 { assert!(self.answers(), "app bị đơ khi dùng liên tục") }
        }
        unsafe { PostMessageW(window(), 0x100, 0x1B, 0); }
        sleep(Duration::from_millis(500));
    }
    /// Đóng như người dùng bấm nút đóng.
    fn close(mut self) -> u128 {
        unsafe { PostMessageW(window(), 0x10, 0, 0); }
        let t = Instant::now();
        while t.elapsed().as_secs() < 10 { if let Some(c) = self.0.try_wait().unwrap() { assert!(c.success(), "app tắt với lỗi {c}"); return t.elapsed().as_millis() } sleep(Duration::from_millis(2)) }
        panic!("app không chịu tắt")
    }
}

#[test] #[ignore] fn whole_app() {
    assert!(window().is_null(), "App đang mở. Tắt nó rồi chạy lại, để bài kiểm tra không đóng nhầm bản đang dùng.");
    let temp = Temp(std::env::temp_dir().join(format!("{}-kiem-{}", env!("CARGO_PKG_NAME"), std::process::id())));
    let data = temp.0.clone();
    let mine = data.join(env!("CARGO_PKG_NAME"));
    fs::create_dir_all(&mine).unwrap();
    let mut bad = vec![];
    let mut row = |name: &str, got: f64, most: f64, unit: &str| { let ok = got <= most; println!("{} {name:<26}{got:>9.2} {unit:<4} (tối đa {most} {unit})", if ok { "đạt " } else { "HỎNG" }); if !ok { bad.push(name.to_string()) } };

    // Tốc độ mở: lấy lần ở giữa trong 5 lần.
    let mut t: Vec<u128> = (0..5).map(|_| { let (r, ms) = Run::open(&data); r.close(); ms }).collect();
    t.sort();
    row("Mở app", t[2] as f64, OPEN_MS as f64, "ms");
    assert!(mine.join("config.json").exists(), "đóng app mà không lưu cấu hình");

    let (r, _) = Run::open(&data);
    sleep(Duration::from_millis(1500));
    row("RAM riêng", r.ram().0, RAM_MB, "MB");
    println!("     RAM tổng                  {:>9.2} MB", r.ram().1);
    row("CPU khi đứng yên", r.cpu(3.0), IDLE_CPU, "%");

    // Rò bộ nhớ: lượt đầu làm đầy bộ đệm, sau đó dùng thêm thì RAM và tài nguyên phải đứng yên.
    r.busy(400);
    let (ram, held) = (r.ram().0, r.held());
    r.busy(1200);
    row("RAM tăng sau dùng nhiều", r.ram().0 - ram, LEAK_MB, "MB");
    let grown = r.held().iter().zip(held).map(|(a, b)| a.saturating_sub(b)).max().unwrap();
    row("Tài nguyên tăng thêm", grown as f64, 5.0, "cái");

    // Mở bản thứ hai: bản đầu phải nhường, còn đúng một tiến trình.
    let mut first = r;
    let mut second = Run(Command::new(exe()).arg("--portable").env("APPDATA", &data).spawn().unwrap());
    let mut one = false;
    for _ in 0..500 { if first.0.try_wait().unwrap().is_some() { one = true; break } sleep(Duration::from_millis(10)) }
    assert!(one && second.0.try_wait().unwrap().is_none(), "hai bản cùng chạy hoặc bản mới không lên");
    until(5000, || !window().is_null() && unsafe { IsWindowVisible(window()) } != 0).expect("bản mới không hiện cửa sổ");
    row("Tắt app", second.close() as f64, CLOSE_MS as f64, "ms");

    // Cấu hình hỏng, sai kiểu, cửa sổ nhớ ở ngoài màn hình: vẫn phải mở được.
    for s in ["", "{", "\u{0}\u{1}", "[]", r#"{"at":["x",null],"dark":7,"lang":[]}"#, r#"{"at":[-99999,1e300],"lang":"??"}"#] {
        fs::write(mine.join("config.json"), s).unwrap();
        Run::open(&data).0.close();
    }
    assert!(!mine.join("loi.txt").exists(), "app ghi lỗi: {}", fs::read_to_string(mine.join("loi.txt")).unwrap_or_default());

    // File gửi đi: nhỏ, và chỉ cần những DLL Windows nào cũng có.
    let b = fs::read(exe()).unwrap();
    row("File exe", b.len() as f64 / 1048576.0, EXE_MB, "MB");
    for d in imports(&b) { let d = d.to_lowercase(); assert!(d.starts_with("api-ms-win-") || !d.starts_with("vcruntime") && !d.starts_with("msvcp") && PathBuf::from(r"C:\Windows\System32").join(&d).exists(), "máy khác có thể thiếu {d}") }
    assert!(bad.is_empty(), "Chưa đạt: {}", bad.join(", "));
}

/// Tên các DLL mà file exe 64 bit cần.
fn imports(b: &[u8]) -> Vec<String> {
    let u = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as usize;
    let pe = u(0x3c);
    let (n, table) = (u(pe + 4) >> 16, pe + 24 + (u(pe + 20) & 0xffff));
    let at = |rva: usize| (0..n).map(|i| table + i * 40).find(|&s| (u(s + 12)..u(s + 12) + u(s + 16)).contains(&rva)).map(|s| rva - u(s + 12) + u(s + 20)).unwrap();
    let mut i = at(u(pe + 24 + 120));
    let mut out = vec![];
    while u(i + 12) != 0 { out.push(b[at(u(i + 12))..].iter().take_while(|c| **c != 0).map(|c| *c as char).collect()); i += 20 }
    assert!(!out.is_empty());
    out
}
