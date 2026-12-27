//! Gắn biểu tượng, phiên bản và manifest vào exe.
use std::{env, fs, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=assets");
    println!("cargo:rerun-if-changed=build.rs");
    // Thiếu crt-static thì máy khác có thể báo thiếu vcruntime140.dll.
    assert!(env::var("CARGO_CFG_TARGET_FEATURE").is_ok_and(|f| f.contains("crt-static")), "Hãy chạy cargo trong thư mục galoa-bubble");
    let (out, v) = (PathBuf::from(env::var("OUT_DIR").unwrap()), env::var("CARGO_PKG_VERSION").unwrap());
    let (n, a) = (v.replace('.', ","), env::current_dir().unwrap().join("assets").display().to_string().replace('\\', "\\\\"));
    let (src, res) = (out.join("app.rc"), out.join("app.res"));
    fs::write(&src, format!("1 ICON \"{a}\\\\icon.ico\"\n1 24 \"{a}\\\\app.manifest\"\n1 VERSIONINFO\nFILEVERSION {n},0\nPRODUCTVERSION {n},0\nFILEOS 0x40004\nFILETYPE 1\nBEGIN\nBLOCK \"StringFileInfo\"\nBEGIN\nBLOCK \"040904B0\"\nBEGIN\nVALUE \"FileDescription\", \"Galoa Bubble\"\nVALUE \"ProductName\", \"Galoa Bubble\"\nVALUE \"CompanyName\", \"Galoa\"\nVALUE \"FileVersion\", \"{v}\"\nVALUE \"ProductVersion\", \"{v}\"\nEND\nEND\nBLOCK \"VarFileInfo\"\nBEGIN\nVALUE \"Translation\", 0x409, 1200\nEND\nEND\n")).unwrap();
    let mut kits: Vec<PathBuf> = fs::read_dir(r"C:\Program Files (x86)\Windows Kits\10\bin").expect("Thiếu Windows SDK").flatten().map(|e| e.path().join(r"x64\rc.exe")).filter(|p| p.exists()).collect();
    kits.sort();
    assert!(Command::new(kits.pop().expect("Thiếu rc.exe")).args(["/nologo", "/fo"]).arg(&res).arg(&src).status().unwrap().success());
    println!("cargo:rustc-link-arg-bins={}", res.display());
}
