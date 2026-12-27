//! Lớp hệ điều hành. Phần còn lại của app chỉ gọi những tên dưới đây và không biết mình chạy trên hệ nào.
//!
//! - Cửa sổ: `run`, `wake`, `system`, `Edit`
//! - Cài và gỡ: `handle`, `remove`, `PACK`, `SETUP`, `open_pack`
//! - Máy: `data_dir`, `write_private`, `map_file`, `font_files`, `crypt`
//! - Chạy lệnh: `quiet`, `group`, `Job`, `NAMES`, `tool_dirs`, `console_text`
//! - Mạng: `Http`, `Abort`
#[cfg(windows)] #[path = "windows/mod.rs"] mod sys;
#[cfg(target_vendor = "apple")] #[path = "macos/mod.rs"] mod sys;
#[cfg(target_os = "linux")] #[path = "linux/mod.rs"] mod sys;
#[cfg(unix)] mod unix;
pub use sys::*;
#[cfg(unix)] pub use unix::*;
