//! Hermes: lõi trợ lý tự học của Galoa, viết lại bằng Rust, không dùng thư viện ngoài.
//! Chạy một mình là chương trình lệnh `hermes`; Galoa Bubble gọi thẳng vào đây.
#[macro_use] pub mod json;
mod win;
mod util;
mod net;
mod proc;
mod store;
mod rx;
mod web;
mod skills;
mod cron;
mod kanban;
mod browser;
mod tools;
mod api;
mod remote;
mod vault;
mod brain;
mod agent;
mod cmd;
mod stream;
mod telegram;
mod term;
pub use {brain::find, browser::attachment, util::{b64, clip}};
/// Bộ não người dùng đã đặt cho Hermes: claude, codex hoặc api.
pub fn provider() -> String { store::config().s("provider").into() }
use std::{io::Read, time::Duration};
use store::*;

const HELP: &str = "hermes                      chat trong cửa sổ này
hermes -c | --resume MÃ     mở lại cuộc chat gần nhất | cuộc chat đó
hermes -z \"câu hỏi\"         hỏi một câu, chỉ in câu trả lời (đọc thêm chữ từ ống nếu có)
hermes gateway [run|setup|install|uninstall]   Telegram và lịch chạy nền
hermes pairing MÃ           duyệt người nhắn Telegram
hermes profile [list|create|delete TÊN]        mỗi hồ sơ một trí nhớ, kỹ năng riêng
hermes sessions [list|search CHỮ|delete MÃ|export MÃ]
hermes backup TỆP.zip       cất toàn bộ dữ liệu
hermes api [setup|forget]   chạy bằng khoá API thay cho Claude Code
hermes remote [ssh NGƯỜI@MÁY | docker TÊN | off]   làm việc trên máy khác
hermes vault [add|import|remove]   tài khoản web để tự đăng nhập
hermes doctor               kiểm tra máy
hermes model|tools|skills|memory|cron|mcp|kanban|curator|config|insights …   như lệnh / trong chat
Thêm: -p HỒ_SƠ · -m MODEL · --yolo (không hỏi phép) · --cwd THƯ_MỤC";

/// Bong bóng gọi đều đặn: chạy lịch tới giờ, trả về lời nhắc và kết quả mới.
pub fn idle() -> Vec<String> {
    if !root().exists() { return vec![] }
    cron::tick();
    kanban::tick();
    cron::inbox_take().iter().filter(|m| m.s("name") != "💾").map(|m| m.s("text").to_string()).collect()
}
/// Có cổng chạy nền nào đang mở không.
fn gateway_on() -> bool { home().join("gateway.on").metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() < 90)) }
pub fn is_me() -> bool { std::env::args().nth(1).is_some_and(|a| a == "--hermes") || std::env::current_exe().is_ok_and(|e| proc::named(&e)) }

pub fn main() -> i32 {
    let mut a: Vec<String> = std::env::args().skip(1).filter(|x| x != "--hermes").collect();
    // Các cờ chung, đứng đâu cũng được trước lệnh con.
    let mut take = |names: &[&str], val: bool| -> Option<String> { let i = a.iter().position(|x| names.contains(&&**x))?; a.remove(i); if val && i < a.len() { Some(a.remove(i)) } else { Some(String::new()) } };
    if let Some(p) = take(&["-p", "--profile"], true) { if !profiles().contains(&p) { eprintln!("Không có hồ sơ '{p}'. Tạo: hermes profile create {p}"); return 2 } std::env::set_var("HERMES_PROFILE", p) }
    if let Some(m) = take(&["-m", "--model"], true) { std::env::set_var("HERMES_MODEL", m) }
    if let Some(m) = take(&["--reasoning"], true) { std::env::set_var("HERMES_REASONING", m) }
    if take(&["--yolo"], false).is_some() { std::env::set_var("HERMES_LEVEL", "off") }
    if let Some(d) = take(&["--cwd"], true) { if let Err(e) = std::env::set_current_dir(&d) { eprintln!("{d}: {e}"); return 2 } }
    let _ = std::fs::create_dir_all(home());
    let arg = |i: usize| a.get(i).map(|s| s.as_str()).unwrap_or("");
    let from = |i: usize| a.get(i..).unwrap_or_default().join(" ");
    let show = |r: Result<String, String>| match r { Ok(t) => { println!("{t}"); 0 } Err(e) => { eprintln!("{e}"); 1 } };
    // Chữ tiếng Việt in ra cửa sổ lệnh cần bảng mã UTF-8.
    if !arg(0).starts_with("--") { unsafe { win::SetConsoleOutputCP(65001); } }
    match arg(0) {
        "--tools" => tools::serve(),
        "--stream" => stream::run(arg(1)),
        "--cron-run" => cron::run(arg(1)),
        "--kanban-run" => kanban::run(arg(1)),
        "--review" => agent::review(arg(1)),
        "--worker" => { let mut s = vec![]; let _ = std::io::stdin().read_to_end(&mut s); match agent::quiet(&String::from_utf8_lossy(&s), "helper", "", None) { Ok(t) => { println!("{t}"); 0 } Err(e) => { println!("{e}"); 1 } } }
        "" => term::chat(None, None),
        "-c" | "--continue" => term::chat(cmd::talks().into_iter().next(), None),
        "-r" | "--resume" => match Session::load(arg(1)).or_else(|| cmd::talks().into_iter().find(|s| !arg(1).is_empty() && fold(s.meta.s("title")).contains(&fold(arg(1))))) { Some(s) => term::chat(Some(s), None), None => { eprintln!("Không thấy cuộc chat đó"); 1 } },
        "chat" if arg(1).is_empty() => term::chat(None, None),
        "-z" | "-q" | "chat" => {
            let i = if arg(0) == "chat" && matches!(arg(1), "-q" | "-z") { 2 } else { 1 };
            let mut q = from(i);
            use std::io::IsTerminal;
            if q.is_empty() && !std::io::stdin().is_terminal() { let mut s = vec![]; let _ = std::io::stdin().read_to_end(&mut s); q = String::from_utf8_lossy(&s).trim().into() }
            if q.is_empty() { eprintln!("Thiếu câu hỏi"); return 2 }
            show(agent::quiet(&q, "cli", "", None))
        }
        "gateway" => gateway(arg(1)),
        "api" => show(api::manage(arg(1))),
        "vault" => show(vault::manage(&a[1..].iter().map(|s| s.as_str()).collect::<Vec<_>>())),
        "pairing" => show(telegram::approve(arg(a.len().saturating_sub(1).max(1)))),
        "profile" => show(match arg(1) {
            "create" if good(arg(2)) && arg(2) != "default" => { let d = home_of(arg(2)); if d.exists() { Err("Đã có hồ sơ này".into()) } else { put(d.join("SOUL.md"), &from(3)).map(|_| format!("Đã tạo. Dùng: hermes -p {}\nTính cách: {}", arg(2), d.join("SOUL.md").display())) } }
            // Không xoá hẳn: dời sang một bên.
            "delete" if good(arg(2)) && arg(2) != "default" => { let (d, t) = (home_of(arg(2)), root().join("profiles-old").join(format!("{}-{}", arg(2), util::now()))); std::fs::create_dir_all(root().join("profiles-old")).and_then(|_| std::fs::rename(d, &t)).map(|_| format!("Đã bỏ. Bản cũ ở {}", t.display())).map_err(|e| e.to_string()) }
            "create" | "delete" => Err("Tên hồ sơ: a-z, 0-9, -".into()),
            _ => Ok(profiles().iter().map(|p| format!("{} {p}", if *p == profile() { "●" } else { "○" })).collect::<Vec<_>>().join("\n")),
        }),
        "sessions" => show(match arg(1) {
            "search" => tools::recall(&obj! { "query" => from(2), "limit" => 10 }, ""),
            "delete" => { if Session::load(arg(2)).is_none() { Err("Không có cuộc chat đó".into()) } else { Session::delete(arg(2)); Ok("Đã xoá".into()) } }
            "export" => Session::load(arg(2)).map(|s| s.transcript(usize::MAX, false)).ok_or("Không có cuộc chat đó".into()),
            _ => Ok(cmd::talks().iter().take(30).map(|s| format!("{} · {} · {}", s.id, util::local_text(s.meta.i("updated")), s.meta.s("title"))).collect::<Vec<_>>().join("\n")),
        }),
        "backup" => { let f = std::env::current_dir().unwrap_or_default().join(arg(1)); if !arg(1).ends_with(".zip") || f.exists() { eprintln!("Hãy cho tên tệp .zip chưa có"); return 2 } let mut c = proc::quiet(&std::path::Path::new(&std::env::var("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32\\tar.exe")); let ok = c.args(["-a", "-c", "-f"]).arg(&f).args(["--exclude", "browser", "--exclude", "tmp", "--exclude", "*.lock", "-C"]).arg(root()).arg(".").status().is_ok_and(|s| s.success()); show(if ok { Ok(format!("Đã cất vào {}", f.display())) } else { Err("Không nén được".into()) }) }
        "doctor" => {
            let yes = |n: &str, ok: Option<String>, hint: &str| println!("{} {n:<12} {}", if ok.is_some() { "✓" } else { "✗" }, ok.unwrap_or(hint.into()));
            yes("Claude", brain::find("claude").map(|p| p.display().to_string()), "chưa cài: irm https://claude.ai/install.ps1 | iex");
            yes("Codex", brain::find("codex").map(|p| p.display().to_string()), "chưa cài (không bắt buộc)");
            yes("API", Some(config().at("api.url").str().to_string()).filter(|u| !u.is_empty()), "chưa đặt (không bắt buộc): hermes api setup");
            yes("Máy khác", remote::here().map(|r| r.label()), "không, đang làm trên máy này");
            yes("Python", proc::which("python").filter(|p| !p.to_string_lossy().contains("WindowsApps")).map(|p| p.display().to_string()), "chưa cài: execute_code sẽ không chạy");
            yes("Dữ liệu", Some(home().display().to_string()), "");
            yes("Chạy nền", gateway_on().then(|| "đang mở".into()), "đang tắt: hermes gateway install");
            0
        }
        "-h" | "--help" | "help" => { println!("{HELP}"); 0 }
        "-V" | "--version" | "version" => { println!("Hermes (Galoa) {}", env!("CARGO_PKG_VERSION")); 0 }
        c if cmd::LIST.iter().any(|x| x.0 == c) && !matches!(c, "quit" | "stop" | "queue" | "steer") => {
            struct P; impl brain::Ui for P { fn notice(&mut self, s: &str) { eprintln!("{s}") } }
            let mut g = agent::Agent::new(cmd::talks().into_iter().next().unwrap_or_else(|| Session::new("cli")), "cli");
            match cmd::run(&mut g, &format!("/{}", from(0)), &mut P) { cmd::Act::Say(s) => { println!("{s}"); s.starts_with("Lỗi:") as i32 } cmd::Act::Ask(q) => show(agent::quiet(&q, "cli", "", None)), _ => 0 }
        }
        x => { eprintln!("Không có lệnh '{x}'.\n\n{HELP}"); 2 }
    }
}
fn gateway(what: &str) -> i32 {
    let run = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run";
    let reg = |a: &[&str]| std::process::Command::new("reg").args(a).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status().is_ok_and(|s| s.success());
    match what {
        "setup" => {
            println!("1. Trong Telegram, nhắn @BotFather, gõ /newbot rồi làm theo.\n2. Dán mã bot vào đây rồi bấm Enter:");
            let mut s = String::new();
            let _ = std::io::stdin().read_line(&mut s);
            match telegram::set_key(&s) { Ok(()) => { println!("Đã lưu (mã hoá theo tài khoản Windows này). Chạy: hermes gateway"); 0 } Err(e) => { eprintln!("{e}"); 1 } }
        }
        "install" => {
            let e = std::env::current_exe().unwrap_or_default().display().to_string();
            // Chạy ẩn khi đăng nhập Windows.
            let c = format!("powershell -NoProfile -WindowStyle Hidden -Command \"Start-Process -WindowStyle Hidden '{}' 'gateway','run'\"", e.replace('\'', "''"));
            if reg(&["add", run, "/v", "HermesGateway", "/d", &c, "/f"]) { println!("Đã đặt chạy nền khi mở máy. Bỏ: hermes gateway uninstall"); 0 } else { eprintln!("Không đặt được"); 1 }
        }
        "uninstall" => { if reg(&["delete", run, "/v", "HermesGateway", "/f"]) { println!("Đã bỏ"); 0 } else { println!("Chưa đặt"); 1 } }
        "" | "run" => {
            if gateway_on() { eprintln!("Đã có một cổng đang chạy"); return 1 }
            println!("Hermes đang chạy nền. Đóng cửa sổ này để tắt.");
            let _ = put(home().join("gateway.on"), "");
            std::thread::spawn(telegram::listen);
            let mut day = 0;
            loop {
                let _ = put(home().join("gateway.on"), "");
                cron::tick();
                kanban::tick();
                // Mỗi ngày một lần cất kỹ năng quá cũ.
                if util::now() / 86_400_000 != day { day = util::now() / 86_400_000; if config().b("curator") { skills::tidy_old(); } cmd::sweep() }
                std::thread::sleep(Duration::from_secs(5));
            }
        }
        _ => { eprintln!("run, setup, install hoặc uninstall"); 2 }
    }
}
