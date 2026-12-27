//! Nói chuyện với CLI có sẵn trên máy.
//! Claude chạy suốt giữa các tin (`stream-json` cả vào lẫn ra) nên chỉ chờ khởi động một lần và chữ hiện ra dần. Codex chạy một lần cho mỗi tin.
use crate::{config::{dir, Config, TELL}, json::{parse, V}, obj};
use hermes::find;
use std::{io::{BufRead, BufReader, Write}, os::windows::process::CommandExt, path::PathBuf, process::{Child, ChildStdin, Command, Stdio}, sync::{atomic::{AtomicBool, AtomicU8, Ordering::SeqCst}, mpsc::Sender}};

pub enum Event { Session(String), Delta(String), Reply(String), Failed(String), Ended, Fixed, /** Đã dò xong CLI trên máy. */ Linked, /** Lời nhắc hoặc kết quả chạy nền. */ Note(String), /** Còn việc ngầm, đừng tắt. */ Keep, /** Claude đang làm ảnh (rỗng) hoặc vừa lưu ảnh ở đây. */ Art(String) }
/// Mỗi sự kiện kèm số lượt chạy, để bỏ qua tin muộn của tiến trình đã tắt.
pub type Tx = Sender<(u32, Event)>;
/// Một Claude đang chạy; tự tắt khi bị bỏ.
pub struct Worker { child: Child, stdin: Option<ChildStdin>, soft: bool, pub key: String }
// Hermes thấy ống đóng thì tự thoát, để kịp ghi nhớ cuộc chat.
impl Drop for Worker { fn drop(&mut self) { self.stdin = None; if self.soft { return } let _ = self.child.kill(); let _ = self.child.wait(); } }
/// Ảnh gửi thẳng cho AI xem được.
pub fn is_picture(f: &str) -> bool { let f = f.to_lowercase(); [".png", ".jpg", ".jpeg", ".webp", ".gif", ".bmp"].iter().any(|e| f.ends_with(e)) }
fn is_pdf(f: &str) -> bool { f.to_lowercase().ends_with(".pdf") }
/// Chữ trong tệp; None nếu không phải tệp chữ.
fn words(f: &str) -> Option<String> { let b = std::fs::read(f).ok()?; if b.contains(&0) { return None } String::from_utf8(b).ok() }
/// Claude chạy trực tiếp không có công cụ đọc tệp, nên tệp nào không gửi kèm được thì báo ngay lúc chọn.
pub fn fits(c: &Config, f: &str) -> Result<(), String> {
    let n = std::fs::metadata(f).map_err(|e| format!("Không mở được tệp: {e}"))?.len();
    if is_pdf(f) && n > 20_000_000 && c.cli != "codex" { return Err("Tệp PDF lớn hơn 20 MB.".into()) }
    if c.cli != "claude" || is_picture(f) || is_pdf(f) { return Ok(()) }
    if n > 400_000 || words(f).is_none() { return Err("Claude không đọc được tệp này. Chọn Hermes trong cài đặt để dùng.".into()) }
    Ok(())
}
/// Tin kèm đường dẫn tệp, cho AI có công cụ tự đọc.
fn named(m: &str, files: &[String]) -> String { if files.is_empty() { m.into() } else { format!("{m}\n\n[Files the person attached:\n{}]", files.join("\n")) } }
/// Nội dung tin cho Claude: ảnh và PDF gửi nguyên, tệp chữ chép vào tin.
fn parts(m: &str, files: &[String]) -> Result<V, String> {
    let (mut l, mut t) = (vec![], m.to_string());
    for f in files {
        if is_picture(f) || is_pdf(f) { let (d, k) = hermes::attachment(std::path::Path::new(f))?; l.push(obj! { "type" => if is_pdf(f) { "document" } else { "image" }, "source" => obj! { "type" => "base64", "media_type" => k, "data" => d } }); t += &format!("\n\n[Attached: {f}]") }
        else { t += &format!("\n\n[File {f}]\n{}", words(f).ok_or("Không đọc được tệp.")?) }
    }
    l.push(obj! { "type" => "text", "text" => t });
    Ok(V::Arr(l))
}
/// Đổi khoá này thì phải chạy lại Claude.
pub fn key(c: &Config) -> String { format!("{}|{}|{}|{}", c.cli, brain(c), c.model, c.poster && crate::photo::cli().is_some()) }

pub const MISSING: &str = "Máy chưa cài";
pub const LOGIN: &str = "chưa đăng nhập";
/// Claude và Codex trên máy này.
#[derive(Clone, Copy, PartialEq)] pub enum Link { Unknown, Missing, Out, Ready }
static LINKS: [AtomicU8; 2] = [AtomicU8::new(0), AtomicU8::new(0)];
pub fn link(name: &str) -> Link { [Link::Unknown, Link::Missing, Link::Out, Link::Ready][LINKS[(name == "codex") as usize].load(SeqCst) as usize] }
/// Tìm hai CLI và hỏi chúng đã đăng nhập chưa. Chỉ hỏi trên máy, không gửi gì cho AI. Xong thì báo `Linked`.
pub fn check(tx: Tx, wake: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        std::thread::scope(|s| for (i, name) in ["claude", "codex"].into_iter().enumerate() { s.spawn(move || {
            let v = match find(name) { None => 1, Some(p) => {
                let mut c = Command::new(p);
                clean(&mut c);
                c.args(if i == 0 { ["auth", "status"] } else { ["login", "status"] }).current_dir(std::env::temp_dir()).stdin(Stdio::null()).creation_flags(0x0800_0000);
                c.output().map_or(1, |o| if signed_out(&(String::from_utf8_lossy(&o.stdout) + String::from_utf8_lossy(&o.stderr))) { 2 } else { 3 })
            } };
            LINKS[i].store(v, SeqCst);
        }); });
        let _ = tx.send((0, Event::Linked));
        wake();
    });
}
/// Chỉ coi là chưa đăng nhập khi CLI nói rõ; bản cũ không có lệnh này thì cứ thử dùng.
fn signed_out(o: &str) -> bool { o.to_lowercase().contains("not logged in") || o.replace(' ', "").contains("\"loggedIn\":false") }
/// CLI thật sự trả lời. Hermes chạy bằng Claude; máy không dùng được Claude mà có Codex thì nó tự dùng Codex.
pub fn brain(c: &Config) -> &'static str {
    let up = |n: &str| match link(n) { Link::Unknown => find(n).is_some(), l => l == Link::Ready };
    match &*c.cli { "codex" => "codex", "hermes" if !up("claude") && up("codex") && hermes::provider() == "claude" => "codex", _ => "claude" }
}
/// Lời báo khi CLI đang chọn chưa dùng được.
pub fn trouble(c: &Config) -> Option<String> {
    if c.cli == "hermes" && hermes::provider() == "api" { return None }
    let b = brain(c);
    let name = if b == "codex" { "Codex" } else { "Claude Code" };
    match link(b) { Link::Missing => Some(format!("{MISSING} {name}.")), Link::Out => Some(format!("{name} {LOGIN}.")), _ => None }
}
/// Mở từ trong một phiên Claude khác thì bỏ biến môi trường của phiên đó, để CLI dùng đăng nhập của chính máy này.
fn clean(c: &mut Command) { for (k, _) in std::env::vars_os() { let n = k.to_string_lossy(); if n.starts_with("CLAUDE") && n != "CLAUDE_CONFIG_DIR" || n.starts_with("ANTHROPIC") || n.starts_with("CODEX_") && n != "CODEX_HOME" { c.env_remove(&k); } } }
/// CLI bản cũ không biết các tuỳ chọn tăng tốc; gặp rồi thì thôi dùng.
static OLD: AtomicBool = AtomicBool::new(false);
pub fn too_old(e: &str) -> bool { e.contains("unknown option") && !OLD.swap(true, SeqCst) }
/// Mở cửa sổ lệnh để cài hoặc đăng nhập CLI; đóng cửa sổ thì báo `Fixed`.
pub fn repair(name: &'static str, id: u32, tx: Tx, wake: impl Fn() + Send + 'static) {
    let run = |mut c: Command| { for (k, _) in std::env::vars_os() { let n = k.to_string_lossy(); if n.starts_with("CLAUDE") || n.starts_with("ANTHROPIC") { c.env_remove(&k); } } c.creation_flags(0x10).spawn() };
    let c = match (find(name), name) {
        (Some(p), "codex") => { let mut c = Command::new(p); c.arg("login"); c }
        (Some(p), _) => { let mut c = Command::new(p); c.args(["auth", "login"]); c }
        // Lệnh cài chính thức của từng hãng.
        (None, "codex") => { let mut c = Command::new("cmd"); c.args(["/c", "start", "https://developers.openai.com/codex/cli"]); c }
        (None, _) => { let mut c = Command::new("powershell"); c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", "irm https://claude.ai/install.ps1 | iex; & \"$env:USERPROFILE\\.local\\bin\\claude.exe\" auth login"]); c }
    };
    if let Ok(mut p) = run(c) { std::thread::spawn(move || { let _ = p.wait(); let _ = tx.send((id, Event::Fixed)); wake(); }); }
}
fn launch(name: &str, args: &[String]) -> Result<Child, String> { launch_env(name, args, &[]) }
fn launch_env(name: &str, args: &[String], env: &[(&str, &str)]) -> Result<Child, String> {
    let title = match name { "codex" => "Codex", "hermes" => "Hermes", _ => "Claude Code" };
    let mut c = Command::new(if name == "hermes" { std::env::current_exe().ok() } else { find(name) }.ok_or_else(|| format!("{MISSING} {title}."))?);
    clean(&mut c);
    c.env("MAX_THINKING_TOKENS", "0").envs(env.iter().copied());
    for k in ["CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "DISABLE_TELEMETRY", "DISABLE_AUTOUPDATER", "CLAUDE_CODE_DISABLE_CLAUDE_MDS", "CLAUDE_CODE_DISABLE_AUTO_MEMORY"] { c.env(k, "1"); }
    c.current_dir(if name == "hermes" { std::env::var_os("USERPROFILE").map(PathBuf::from) } else { None }.unwrap_or_else(std::env::temp_dir)).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(0x0800_0000).spawn().map_err(|e| format!("Không chạy được {title}: {e}"))
}
fn last_line(b: &[u8]) -> Option<String> { String::from_utf8_lossy(b).lines().rev().find(|l| !l.trim().is_empty()).map(|l| l.trim().chars().take(200).collect()) }

/// Mở Hermes hoặc Claude; cả hai nói cùng một thứ tiếng.
pub fn start(c: &Config, session: &str, id: u32, tx: Tx, wake: impl Fn() + Send + 'static) -> Result<Worker, String> {
    let extra = if !c.poster { "\n\nYou cannot make images now. If asked for a poster or image, only say: turn on Poster in Settings (the gear), then ask again." } else if crate::photo::cli().is_none() { "\n\nThe image tool is still being downloaded. If asked to make an image, only say it will be ready in a few minutes." } else { "\n\nAsked for a poster or image: call `skill` first and do exactly what it says, in its order, including the short question form it wants sent before drawing. Never list files with a command. Leave out facts you were not given. Asked what samples or insignia there are, or to see one: call `library` with show=true and answer from it." };
    if c.cli == "hermes" {
        let art = crate::photo::args(c.poster);
        let mcp = art.get(1).and_then(|t| parse(t)).map(|v| v.get("mcpServers").dump()).unwrap_or_default();
        let mut a: Vec<String> = ["--hermes", "--stream", session].map(String::from).into();
        a.retain(|x| !x.is_empty());
        let swap = if c.cli == "hermes" && brain(c) == "codex" { "codex" } else { "" };
        return Ok(listen(launch_env("hermes", &a, &[("HERMES_PROVIDER", swap), ("HERMES_MODEL", &c.model), ("HERMES_REASONING", "none"), ("HERMES_EXTRA", extra.trim()), ("HERMES_MCP", &mcp), ("HERMES_TRUST", "mcp__anh__")])?, key(c), true, id, tx, wake)?);
    }
    let prompt = dir().join("instructions.md");
    std::fs::create_dir_all(dir()).and_then(|_| std::fs::write(&prompt, TELL.to_string() + extra)).map_err(|e| e.to_string())?;
    let mut a: Vec<String> = ["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--include-partial-messages", "--setting-sources", "user", "--system-prompt-file"].map(String::from).into();
    a.push(prompt.to_string_lossy().into());
    if !c.model.is_empty() { a.extend(["--model".into(), c.model.clone()]) }
    let old = OLD.load(SeqCst);
    // Chế độ an toàn chặn cả công cụ làm ảnh, nên có công cụ thì tắt riêng hook và tệp dặn dò của máy.
    let art = crate::photo::args(c.poster);
    // Nối tiếp chuyện cũ vẫn theo lời dặn mới nhất; không suy nghĩ thì trả lời nhanh nhất.
    if !old { a.extend(["--system-prompt-snapshot", "off", "--effort", "low"].map(String::from)) }
    // Đổi model hay cài đặt giữa chừng vẫn nói tiếp chuyện cũ.
    if !session.is_empty() { a.extend(["--resume".into(), session.into()]) }
    a.extend(["--strict-mcp-config", "--tools", "", "--disable-slash-commands"].map(String::from)); if art.is_empty() { if !old { a.push("--safe-mode".into()) } } else { a.extend(["--settings", r#"{"disableAllHooks":true}"#].map(String::from)) }
    a.extend(art);
    listen(launch("claude", &a)?, key(c), false, id, tx, wake)
}
fn listen(mut child: Child, key: String, soft: bool, id: u32, tx: Tx, wake: impl Fn() + Send + 'static) -> Result<Worker, String> {
    let (stdin, out, mut err) = (child.stdin.take().ok_or("stdin")?, child.stdout.take().ok_or("stdout")?, child.stderr.take().ok_or("stderr")?);
    let why = std::thread::spawn(move || { let mut b = vec![]; let _ = std::io::Read::read_to_end(&mut err, &mut b); last_line(&b) });
    std::thread::spawn(move || {
        let send = |e| { let ok = tx.send((id, e)).is_ok(); wake(); ok };
        for l in BufReader::new(out).lines().map_while(Result::ok) {
            let Some(v) = parse(&l) else { continue };
            let e = match v.s("type") {
                "stream_event" if v.at("event.delta.type").str() == "text_delta" => Event::Delta(v.at("event.delta.text").str().into()),
                "assistant" if v.at("message.content").list().iter().any(|c| c.s("name").starts_with("mcp__anh__")) => Event::Art(String::new()),
                "user" => match v.at("message.content").list().iter().flat_map(|c| c.get("content").list()).find_map(|c| c.s("text").strip_prefix(crate::photo::SAVED)) { Some(t) => Event::Art(t.lines().next().unwrap_or("").into()), None => continue },
                "tool" if v.s("name").starts_with("mcp__anh__") => Event::Art(String::new()),
                "tool_done" => match v.s("text").strip_prefix(crate::photo::SAVED) { Some(t) => Event::Art(t.lines().next().unwrap_or("").into()), None => continue },
                "keep" => Event::Keep,
                "result" => {
                    if !v.b("is_error") && !send(Event::Session(v.s("session_id").into())) { return }
                    let t = v.s("result").to_string();
                    if v.b("is_error") { Event::Failed(if t.is_empty() { v.s("subtype").into() } else { t }) } else { Event::Reply(t) }
                }
                _ => continue,
            };
            if !send(e) { return }
        }
        if let Ok(Some(w)) = why.join() { send(Event::Failed(w)); }
        send(Event::Ended);
    });
    Ok(Worker { child, stdin: Some(stdin), soft, key })
}
impl Worker {
    fn write(&mut self, l: &str) -> std::io::Result<()> { let i = self.stdin.as_mut().ok_or(std::io::ErrorKind::BrokenPipe)?; writeln!(i, "{l}")?; i.flush() }
    /// Bảo Claude thôi câu đang trả lời; chuyện cũ vẫn giữ, kết quả dở vẫn báo về.
    pub fn cancel(&mut self) { let l = obj! { "type" => "control_request", "request_id" => "stop", "request" => obj! { "subtype" => "interrupt" } }.dump(); let _ = self.write(&l); }
    pub fn send(&mut self, m: &str, files: &[String]) -> Result<(), String> {
        let see: Vec<V> = files.iter().filter(|f| is_picture(f) || is_pdf(f)).map(V::from).collect();
        let l = if self.soft { obj! { "type" => "user", "files" => see, "message" => obj! { "role" => "user", "content" => named(m, files) } } } else { obj! { "type" => "user", "message" => obj! { "role" => "user", "content" => if files.is_empty() { V::from(m) } else { parts(m, files)? } } } }.dump();
        self.write(&l).map_err(|_| "Claude đã dừng. Gửi lại để chạy tiếp.".into())
    }
}
pub fn ask_codex(c: Config, m: String, files: Vec<String>, id: u32, tx: Tx, wake: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        let mut a: Vec<String> = ["exec"].map(String::from).into();
        a.extend(files.iter().filter(|f| is_picture(f)).map(|f| format!("--image={f}")));
        a.push("--skip-git-repo-check".into());
        let m = named(&m, &files);
        if !c.model.is_empty() { a.extend(["-m".into(), c.model.clone()]) }
        a.push("-".into());
        let r = launch("codex", &a).and_then(|mut p| {
            if let Some(mut i) = p.stdin.take() { let _ = i.write_all(format!("{}\n\n---\n\n{m}", TELL).as_bytes()); }
            let o = p.wait_with_output().map_err(|e| e.to_string())?;
            let t = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if o.status.success() && !t.is_empty() { Ok(t) } else { Err(last_line(&o.stderr).unwrap_or_else(|| "Codex không trả lời.".into())) }
        });
        let _ = tx.send((id, match r { Ok(t) => Event::Reply(t), Err(e) => Event::Failed(e) }));
        wake();
    });
}
#[cfg(test)]
mod tests { use super::*;
    #[test] fn packs_files() {
        let d = std::env::temp_dir().join(format!("galoa-tep-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = |n: &str, b: &[u8]| { let p = d.join(n); std::fs::write(&p, b).unwrap(); p.display().to_string() };
        let (t, p, z) = (f("a.txt", "xin chào".as_bytes()), f("b.pdf", b"%PDF-1.4"), f("c.zip", &[80, 75, 0, 1]));
        let c = |cli: &str| { let mut c = Config::default(); c.cli = cli.into(); c };
        assert!(fits(&c("claude"), &t).is_ok() && fits(&c("claude"), &p).is_ok() && fits(&c("claude"), &z).is_err() && fits(&c("hermes"), &z).is_ok() && fits(&c("hermes"), "Z:/khong-co").is_err());
        let v = parts("hỏi", &[t.clone(), p]).unwrap();
        assert_eq!((v.list().len(), v.list()[0].s("type"), v.at("0").str()), (2, "document", ""));
        assert!(v.list()[1].s("text").starts_with("hỏi") && v.list()[1].s("text").contains("xin chào"));
        assert_eq!(named("a", &[]), "a");
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test] fn knows_who_is_signed_out() { assert!(signed_out("Not logged in") && signed_out("{\n  \"loggedIn\": false,") && !signed_out("Logged in using ChatGPT") && !signed_out("{\"loggedIn\": true}") && !signed_out("error: unknown command 'auth'")) }
    /// Dò thật trên máy đang chạy: `cargo test finds_real -- --ignored --nocapture`.
    #[test] #[ignore] fn finds_real() { let (tx, rx) = std::sync::mpsc::channel(); let t = std::time::Instant::now(); check(tx, || {}); let _ = rx.recv(); for n in ["claude", "codex"] { println!("{n}: {:?} {}", find(n), link(n) as u8) } println!("{:?}", t.elapsed()) }
}
