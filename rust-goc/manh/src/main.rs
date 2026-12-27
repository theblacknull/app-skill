//! Ghép giao diện (`ui`) với phần xử lý (`engine`).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![allow(dead_code)] // XOÁ khi app gần xong, rồi xoá mọi thứ trình biên dịch báo thừa
mod engine;
mod install;
mod ui;
mod win;
use engine::{store, update, Cmd};
use ui::{app::App, lang, os};

pub const ID: &str = env!("CARGO_PKG_NAME");
pub const NAME: &str = env!("CARGO_PKG_DESCRIPTION");

fn main() {
    // Lỗi nặng ghi vào một tệp, lần sau đè lên lần trước.
    std::panic::set_hook(Box::new(|e| { let _ = store::put(&store::dir().join("loi.txt"), e.to_string().as_bytes()); }));
    let cfg = store::load("config.json");
    let (code, dark) = os::system();
    lang::set(lang::CODES.iter().position(|c| *c == cfg.s("lang")).unwrap_or(code));
    if install::handle() || update::ready() { return }
    let (tx, rx) = engine::start(os::wake);
    let _ = tx.send(Cmd::Update);
    let dark = if cfg.has("dark") { cfg.b("dark") } else { dark };
    if let Some(end) = os::run(|| App::new(cfg, dark, tx, rx)) { let _ = store::save("config.json", &end); }
}
