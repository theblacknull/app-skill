//! Lớp hệ điều hành của lõi trợ lý. Mỗi hệ có đủ các tên dưới đây.
//!
//! - Máy: `home`, `data_dir`, `random`, `crypt`, `offset`, `autostart`
//! - Chạy lệnh: `quiet`, `Job`, `NAMES`, `tool_dirs`, `real`, `shell`, `then_where`, `console_text`, `tar`
//! - Chữ cho AI biết đang ở máy nào: `SHELL`, `SHELL_RULE`, `ENTER`, `EDITOR`, `GET_CLAUDE`
//! - Tìm CLI và trình duyệt: `cli_places`, `cli_in_apps`, `browsers`
//! - Màn hình, tiếng, bộ nhớ tạm: `shrink`, `point`, `type_text`, `press_keys`, `say_to_file`, `paste_image`, `copy_text`
//! - Cửa sổ lệnh: `Con`, `key`, `cols`, `echo`, `utf8`
//! - Ống cho mã Python gọi lại công cụ: `Line`, `flush`, `PY_CALL`
//! - Mạng: `Http`, `Abort`
#[cfg(windows)] #[path = "windows/mod.rs"] mod sys;
mod key;
pub use {key::K, sys::*};
use std::path::{Path, PathBuf};

/// Việc của chuột trên màn hình.
pub enum Hit { Move, Click, Double, Right, Scroll(bool) }
/// Các mục trong thư mục có tên bắt đầu bằng `start`.
pub fn under(d: &Path, start: &str) -> Vec<PathBuf> { std::fs::read_dir(d).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(start)).map(|e| e.path()).collect() }
