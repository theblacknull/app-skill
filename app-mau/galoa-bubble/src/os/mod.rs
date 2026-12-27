//! Lớp hệ điều hành. Phần còn lại của app chỉ gọi những tên dưới đây và không biết mình chạy trên hệ nào.
//!
//! - Cửa sổ: `run`, `wake`, `focus_main`, `Edit`
//! - Vẽ: `Gfx`, `Lay`, `Target`, `picture`
//! - Tiếng: `Mic`, `Echo`, `Speaker`
//! - Máy: `home`, `data_dir`, `pictures`, `open`, `copy`, `remove`, `Map`, `sha256`
//! - Chạy lệnh: `quiet`, `shown`, `curl`, `get_cli`
#[cfg(windows)] #[path = "windows/mod.rs"] mod sys;
pub use sys::*;
