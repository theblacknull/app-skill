//! Mọi chữ trong app. Mỗi câu đủ bốn thứ tiếng, thiếu một là không build được. `{}` là chỗ điền tên.
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
pub type T = [&'static str; 4]; // Anh, Trung, Nga, Việt
pub const CODES: T = ["en", "zh", "ru", "vi"];
pub const NAMES: T = ["English", "中文", "Русский", "Tiếng Việt"];

pub const SETTINGS: T = ["Settings", "设置", "Настройки", "Cài đặt"];
pub const DARK: T = ["Dark mode", "深色模式", "Тёмная тема", "Giao diện tối"];
pub const LANGUAGE: T = ["Language", "语言", "Язык", "Ngôn ngữ"];
pub const UPDATE: T = ["Update", "更新", "Обновить", "Cập nhật"];
pub const UNINSTALL: T = ["Uninstall", "卸载", "Удалить", "Gỡ cài đặt"];
pub const SURE: T = ["Uninstall {} and its data?", "卸载 {} 及其数据？", "Удалить {} и данные?", "Gỡ {} và dữ liệu của app?"];
pub const CANCEL: T = ["Cancel", "取消", "Отмена", "Huỷ"];
pub const HINT: T = ["Type something…", "输入内容…", "Введите текст…", "Nhập gì đó…"];
pub const STUCK: T = ["{} is running and could not be closed. Close it and try again.", "{} 正在运行且无法关闭。请先关闭再试。", "{} работает и не закрывается. Закройте его и попробуйте снова.", "{} đang chạy và không tự tắt được. Hãy thoát nó rồi thử lại."];
pub const NO_COPY: T = ["Could not write the file: {}", "无法写入文件：{}", "Не удалось записать файл: {}", "Không ghi được tệp: {}"];

static NOW: AtomicUsize = AtomicUsize::new(0);
pub fn now() -> usize { NOW.load(Relaxed) }
pub fn set(i: usize) { NOW.store(i.min(3), Relaxed) }
pub fn t(s: T) -> &'static str { s[now()] }
pub fn with(s: T, v: &str) -> String { t(s).replace("{}", v) }
