//! Chế độ cho Galoa Bubble: nói cùng thứ tiếng `stream-json` với Claude Code nên bong bóng dùng được ngay.
//! Khi cần xin phép, câu hỏi hiện ra như một tin trả lời; tin kế tiếp của người dùng là câu đáp.
use crate::{agent::*, brain::*, cmd::{self, Act}, json::{parse, V}, store::*};
use std::{collections::VecDeque, io::Write, sync::{Arc, Mutex, atomic::Ordering::SeqCst, mpsc::{channel, Receiver, RecvTimeoutError}}, time::Duration};

fn emit(v: V) { let mut o = std::io::stdout().lock(); let _ = o.write_all((v.dump() + "\n").as_bytes()).and_then(|_| o.flush()); }
fn result(id: &str, t: &str, bad: bool) { emit(obj! { "type" => "result", "subtype" => if bad { "error" } else { "success" }, "is_error" => bad, "session_id" => id, "result" => t }) }
struct Bubble<'a> { rx: &'a Receiver<String>, id: String, buf: String, gone: bool }
impl Ui for Bubble<'_> {
    fn delta(&mut self, s: &str) { self.buf += s; emit(obj! { "type" => "stream_event", "event" => obj! { "delta" => obj! { "type" => "text_delta", "text" => s } } }) }
    fn tool(&mut self, n: &str, d: &str) { emit(obj! { "type" => "tool", "name" => n, "text" => d }) }
    fn done(&mut self, n: &str, ok: bool, o: &str) { emit(obj! { "type" => "tool_done", "name" => n, "ok" => ok, "text" => crate::util::clip(o, 1000) }) }
    fn ask(&mut self, q: &Q) -> Option<String> {
        let mut t = std::mem::take(&mut self.buf);
        if !t.is_empty() { t += "\n\n" }
        t += &if q.why.is_empty() { q.text.clone() } else { format!("{}:\n{}\n\nCho phép không? (có / luôn / không)", q.why, crate::util::clip(&q.text, 500)) };
        for (i, c) in q.choices.iter().enumerate() { t += &format!("\n{}. {c}", i + 1) }
        result(&self.id, &t, false);
        match self.rx.recv() { Ok(s) if s == "\u{3}" => None, Ok(s) => Some(s), Err(_) => { self.gone = true; None } }
    }
}
pub fn run(resume: &str) -> i32 {
    let mut s = Session::load(resume).unwrap_or_else(|| Session::new("bubble"));
    // Model do nút của bong bóng chọn.
    s.meta.del("model");
    let mut a = Agent::new(s, "bubble");
    let (tx, rx) = channel::<String>();
    let stop = a.stop.clone();
    // Ảnh và PDF gửi kèm tin, chờ lượt kế tiếp.
    let files = Arc::new(Mutex::new(vec![]));
    let got = files.clone();
    std::thread::spawn(move || {
        for l in std::io::stdin().lines().map_while(Result::ok) {
            let Some(v) = parse(&l) else { continue };
            match v.s("type") {
                "control_request" => { stop.store(true, SeqCst); let _ = tx.send("\u{3}".into()); }
                "user" => { got.lock().unwrap().extend(v.get("files").list().iter().map(|f| std::path::PathBuf::from(f.str()))); let c = v.at("message.content"); let t = if c.str().is_empty() { c.list().iter().map(|x| x.s("text")).collect::<Vec<_>>().join("\n") } else { c.str().into() }; if tx.send(t).is_err() { break } }
                _ => {}
            }
        }
        // Bong bóng đã đóng: thôi việc đang làm rồi thoát, kẹt thì thoát hẳn.
        stop.store(true, SeqCst);
        drop(tx);
        std::thread::sleep(Duration::from_secs(20));
        std::process::exit(0)
    });
    cmd::sweep();
    let _ = a.warm();
    let mut next = VecDeque::<String>::new();
    loop {
        let t = match next.pop_front() { Some(t) => t, None => match rx.recv_timeout(Duration::from_secs(1)) {
            Ok(t) => t,
            Err(RecvTimeoutError::Disconnected) => { a.leave(); return 0 }
            Err(_) => {
                // Còn việc ngầm hoặc việc lặp thì xin đừng tắt.
                if cmd::BUSY.load(SeqCst) > 0 || a.every.is_some() { emit(obj! { "type" => "keep" }) }
                if let Some((ms, at, p)) = &mut a.every { if crate::util::now() >= *at { *at = crate::util::now() + *ms; next.push_back(p.clone()) } }
                continue;
            }
        } };
        // Lệnh dừng đến khi không còn làm gì thì bỏ qua.
        if t == "\u{3}" { continue }
        let mut ui = Bubble { rx: &rx, id: a.s.id.clone(), buf: String::new(), gone: false };
        let ask = match cmd::run(&mut a, &t, &mut ui) { Act::Not => t, Act::Ask(p) => p, Act::Say(s) => { result(&a.s.id, &s, false); continue } Act::Quit => { result(&a.s.id, "Rê chuột lên quả cầu rồi bấm dấu x để thoát.", false); continue } };
        a.images.append(&mut files.lock().unwrap());
        let r = a.turn(&ask, &mut ui);
        let (buf, gone) = (std::mem::take(&mut ui.buf), ui.gone);
        match r {
            Ok(r) if r.stopped => result(&a.s.id, "error_during_execution", true),
            Ok(_) => { result(&a.s.id, buf.trim(), false); if let Some(p) = a.chase(&mut Quiet) { next.push_back(p) } }
            Err(e) => result(&a.s.id, &e, true),
        }
        if gone { return 0 }
    }
}
