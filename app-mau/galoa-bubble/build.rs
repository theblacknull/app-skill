//! Gắn biểu tượng, phiên bản và manifest vào exe.
use std::{env, fs, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=assets");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-changed=hermes/src");
    no_keys("src".as_ref());
    no_keys("hermes/src".as_ref());
    no_keys("assets".as_ref());
    for d in ["src/ui", "src/engine", "hermes/src"] { one_code(d.as_ref()) }
    if env::var("CARGO_CFG_TARGET_OS").is_ok_and(|o| o != "windows") { return }
    // Rust GNU: bản để thử, không có rc.exe nên bỏ biểu tượng và phiên bản.
    if env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|e| e == "gnu") { return println!("cargo:warning=Ban GNU chi de thu, khong gui cho nguoi khac") }
    // Thiếu crt-static thì máy khác có thể báo thiếu vcruntime140.dll.
    assert!(env::var("CARGO_CFG_TARGET_FEATURE").is_ok_and(|f| f.contains("crt-static")), "Hãy chạy cargo trong thư mục của app");
    let (out, v) = (PathBuf::from(env::var("OUT_DIR").unwrap()), env::var("CARGO_PKG_VERSION").unwrap());
    let name = env::var("CARGO_PKG_DESCRIPTION").unwrap();
    assert!(!name.is_empty(), "Thiếu description trong Cargo.toml: đó là tên app hiện cho người dùng");
    let (n, a) = (v.replace('.', ","), env::current_dir().unwrap().join("assets").display().to_string().replace('\\', "\\\\"));
    let (src, res) = (out.join("app.rc"), out.join("app.res"));
    fs::write(&src, format!("1 ICON \"{a}\\\\icon.ico\"\n1 24 \"{a}\\\\app.manifest\"\n1 VERSIONINFO\nFILEVERSION {n},0\nPRODUCTVERSION {n},0\nFILEOS 0x40004\nFILETYPE 1\nBEGIN\nBLOCK \"StringFileInfo\"\nBEGIN\nBLOCK \"040904B0\"\nBEGIN\nVALUE \"FileDescription\", \"{name}\"\nVALUE \"ProductName\", \"{name}\"\nVALUE \"CompanyName\", \"Galoa\"\nVALUE \"FileVersion\", \"{v}\"\nVALUE \"ProductVersion\", \"{v}\"\nEND\nEND\nBLOCK \"VarFileInfo\"\nBEGIN\nVALUE \"Translation\", 0x409, 1200\nEND\nEND\n")).unwrap();
    let mut kits: Vec<PathBuf> = fs::read_dir(r"C:\Program Files (x86)\Windows Kits\10\bin").expect("Thiếu Windows SDK").flatten().map(|e| e.path().join(r"x64\rc.exe")).filter(|p| p.exists()).collect();
    kits.sort();
    assert!(Command::new(kits.pop().expect("Thiếu rc.exe")).args(["/nologo", "/c65001", "/fo"]).arg(&res).arg(&src).status().unwrap().success());
    println!("cargo:rustc-link-arg-bins={}", res.display());
    // DLL hệ thống chỉ nạp từ System32: tệp giả đặt cạnh bộ cài trong thư mục Tải xuống không chen vào được.
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
}
/// Giao diện và phần xử lý dùng chung cho mọi hệ điều hành. Lỡ viết riêng cho một hệ thì không cho build, để bản Windows chạy được là bản macOS và Linux cũng build được.
fn one_code(d: &std::path::Path) {
    for e in fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() { if p.file_name() != Some("os".as_ref()) { one_code(&p) } continue }
        let s = fs::read_to_string(&p).unwrap_or_default();
        let code = s.lines().position(|l| l.trim() == "#[cfg(test)]").unwrap_or(usize::MAX);
        // Đường dẫn mẫu trong bài test thì được.
        for (i, l) in s.lines().enumerate() { for k in ["#[cfg(windows", "#[cfg(unix", "target_os", "std::os::", "os::windows", "os::unix", "extern \"", "C:\\"] { assert!(!l.contains(k) || k == "C:\\" && i > code, "{}:{}: `{k}` chỉ được nằm trong src/os/", p.display(), i + 1) } }
    }
}
/// Khoá bí mật lọt vào mã thì không cho build: ai có exe cũng lấy ra được.
fn no_keys(d: &std::path::Path) {
    for e in fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() { no_keys(&p); continue }
        let b = fs::read(&p).unwrap_or_default();
        for k in ["sk-", "ghp_", "gho_", "github_pat_", "AKIA", "AIza", "xoxb-", "hf_"] {
            for i in b.windows(k.len()).enumerate().filter(|w| w.1 == k.as_bytes()).map(|w| w.0) {
                let free = i == 0 || !b[i - 1].is_ascii_alphanumeric();
                let n = b[i + k.len()..].iter().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')).count();
                assert!(!(free && n >= 16), "Có khoá bí mật trong {}: bỏ ra khỏi mã rồi huỷ khoá đó", p.display());
            }
        }
        assert!(!b.windows(16).any(|w| w == b"PRIVATE KEY-----"), "Có khoá riêng trong {}", p.display());
    }
}
