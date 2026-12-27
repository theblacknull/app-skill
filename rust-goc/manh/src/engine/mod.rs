//! Phần xử lý: chạy ở luồng riêng, nhận `Cmd`, trả `Event`. Không biết gì về giao diện nên thử được mà không cần cửa sổ.
pub mod hash;
pub mod json;
pub mod net;
pub mod proc;
pub mod store;
pub mod update;
use std::sync::mpsc::{channel, Receiver, Sender};

/// Việc giao diện nhờ làm. Mỗi app tự thêm.
pub enum Cmd { /** Tìm bản mới. */ Update, /** Cài bản đã tải. */ Install, Uninstall, Save(json::V) }
/// Kết quả báo về giao diện. Lỗi cũng là một kết quả, không bao giờ làm sập app.
#[derive(Debug, PartialEq)]
pub enum Event { Updated(String), Failed(String), Quit }

/// Mở phần xử lý. `wake` được gọi sau mỗi kết quả để giao diện tới lấy. Bỏ `Sender` đi là nó tự dừng.
pub fn start(wake: fn()) -> (Sender<Cmd>, Receiver<Event>) {
    let ((tx, jobs), (out, rx)) = (channel(), channel());
    std::thread::spawn(move || for c in jobs { if let Some(e) = run(c) { if out.send(e).is_err() { return } wake() } });
    (tx, rx)
}
fn run(c: Cmd) -> Option<Event> {
    match c {
        Cmd::Update => match update::fetch() { Ok(v) => v.map(Event::Updated), Err(e) => Some(Event::Failed(e)) },
        Cmd::Install => update::ready().then_some(Event::Quit),
        Cmd::Uninstall => { crate::os::remove(); None }
        Cmd::Save(v) => store::save("config.json", &v).err().map(|e| Event::Failed(e.to_string())),
    }
}
