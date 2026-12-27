//! Bong bóng Galoa: quả cầu nổi và khung chat nhỏ.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod engine;
mod os;
mod ui;
use hermes::{json, obj};

fn main() { if hermes::is_me() { std::process::exit(hermes::main()) } os::run() }
