//! Lệnh gạch chéo, dùng chung cho cửa sổ lệnh, bong bóng và Telegram.
use crate::{agent::*, brain::*, cron, json::{parse, V}, kanban, proc, skills, store::*, tools, util::*};
use std::path::PathBuf;

pub enum Act { Say(String), Ask(String), Quit, Not }
/// (tên, tên khác, tham số, mô tả)
pub const LIST: &[(&str, &str, &str, &str)] = &[
    ("help", "h", "[chữ]", "Xem các lệnh"), ("new", "reset", "", "Bắt đầu cuộc chat mới"), ("clear", "", "", "Xoá màn hình và bắt đầu mới"),
    ("sessions", "", "", "Các cuộc chat cũ"), ("resume", "", "<mã|chữ>", "Mở lại cuộc chat cũ"), ("history", "", "", "Xem lại cuộc chat này"), ("title", "", "<tên>", "Đặt tên cuộc chat"), ("save", "", "[tệp]", "Xuất cuộc chat ra tệp .md"),
    ("retry", "", "", "Hỏi lại câu vừa rồi"), ("undo", "", "[n]", "Bỏ n lượt cuối"), ("branch", "fork", "[tên]", "Tách thành cuộc chat riêng"), ("compress", "compact", "[chủ đề]", "Gom cuộc chat dài"), ("rollback", "", "[n]", "Trả tệp về trước khi sửa"),
    ("stop", "", "", "Dừng việc đang làm"), ("bg", "background", "<việc>", "Làm ngầm trong phiên riêng"), ("btw", "", "<câu hỏi>", "Hỏi ngoài lề, không lưu"), ("queue", "q", "[tin]", "Xếp tin cho lượt sau"), ("steer", "", "<lời dặn>", "Chỉnh hướng khi đang làm"), ("goal", "", "[việc|pause|resume|clear]", "Tự làm tới khi đạt mục tiêu"), ("loop", "", "<5m|30m…> <việc>", "Lặp lại một việc trong cuộc chat"),
    ("plan", "", "<việc>", "Chỉ lập kế hoạch, chưa làm"), ("review", "", "", "Nhờ trợ lý khác soát việc vừa làm"), ("refine", "", "", "Rút kinh nghiệm ngay bây giờ"), ("learn", "", "<nguồn>", "Học thành kỹ năng"), ("init", "", "", "Viết AGENTS.md cho dự án"), ("moa", "", "<câu hỏi>", "Hỏi nhiều model rồi gộp"),
    ("model", "", "[tên]", "Xem hoặc đổi model"), ("provider", "", "claude|codex|api", "Đổi bộ não chạy bên dưới"), ("api", "", "", "Xem API đang đặt"), ("remote", "", "[ssh người@máy|docker tên|off]", "Làm việc trên máy khác"), ("vault", "", "[remove mã]", "Tài khoản web đã cất"), ("reasoning", "", "none|low|medium|high", "Mức suy nghĩ"), ("approvals", "", "manual|smart|off", "Khi nào phải hỏi phép"), ("yolo", "", "", "Bật tắt chạy không hỏi trong phiên"), ("personality", "", "[tên]", "Đổi giọng điệu"), ("config", "", "[khoá giá-trị]", "Xem hoặc đổi cấu hình"), ("verbose", "", "", "Đổi mức hiện công cụ"),
    ("tools", "", "[on|off tên]", "Bật tắt công cụ"), ("toolsets", "", "", "Các nhóm công cụ"), ("skills", "", "[browse|install|remove|…]", "Quản lý kỹ năng"), ("memory", "", "[clear]", "Xem trí nhớ"), ("mcp", "", "[add|remove]", "Máy chủ công cụ ngoài"), ("cron", "", "[pause|resume|remove|run mã]", "Lịch tự chạy"), ("curator", "", "[run|preview|pin|lock|restore]", "Dọn kho kỹ năng"), ("kanban", "", "[add|show|remove]", "Bảng việc nhiều hồ sơ"),
    ("agents", "tasks", "", "Việc đang chạy"), ("status", "", "", "Tình trạng phiên"), ("context", "", "", "Mức dùng ngữ cảnh"), ("usage", "", "", "Token đã dùng"), ("insights", "", "[ngày]", "Thống kê"), ("profile", "", "", "Hồ sơ đang dùng"), ("diff", "", "", "Thay đổi git"),
    ("image", "", "<tệp>", "Gắn ảnh vào tin sau"), ("paste", "", "", "Gắn ảnh trong bộ nhớ tạm"), ("copy", "", "", "Chép câu trả lời cuối"), ("prompt", "", "", "Soạn tin dài bằng Notepad"), ("version", "v", "", "Phiên bản"), ("quit", "exit", "", "Thoát"),
];
pub const PERSONAS: &[(&str, &str)] = &[("concise", "Be brief and to the point."), ("technical", "Be precise and technical, with details."), ("creative", "Be inventive and offer unusual ideas."), ("teacher", "Explain patiently with simple examples."), ("friendly", "Be warm and friendly."), ("noir", "Speak like a noir detective, briefly."), ("pirate", "Talk like a pirate.")];
/// Các mã model gợi ý.
fn table(w: &Want) -> String { format!("Đang dùng: {} · {}\nClaude: fable, opus, sonnet, haiku · Codex: tên model của Codex\nĐổi: /model tên (thêm --global để nhớ)", w.provider, if w.model.is_empty() { "mặc định" } else { &w.model }) }

pub fn run(a: &mut Agent, line: &str, ui: &mut dyn Ui) -> Act {
    let Some(l) = line.trim().strip_prefix('/') else { return Act::Not };
    let (n, arg) = l.split_once(char::is_whitespace).unwrap_or((l, ""));
    let (n, arg) = (n.to_lowercase(), arg.trim());
    let name = LIST.iter().find(|c| c.0 == n || c.1 == n && !n.is_empty()).map(|c| c.0);
    let Some(name) = name else {
        // Tên kỹ năng cũng là một lệnh.
        return match skills::get(&n) { Ok(_) => match skills::view(&n, "") { Ok(t) => Act::Ask(format!("[The person started the skill '{n}']\n{t}\n\n{arg}")), Err(e) => Act::Say(e) }, Err(_) => {
            let near: Vec<&str> = LIST.iter().map(|c| c.0).filter(|c| c.starts_with(&n)).collect();
            Act::Say(if near.len() == 1 { return run(a, &format!("/{} {arg}", near[0]), ui) } else { format!("Không có lệnh /{n}. Gõ /help.") })
        } };
    };
    match go(a, name, arg, ui) { Ok(x) => x, Err(e) => Act::Say(format!("Lỗi: {e}")) }
}
fn go(a: &mut Agent, name: &str, arg: &str, ui: &mut dyn Ui) -> Result<Act, String> {
    let say = |s: String| Ok(Act::Say(s));
    let (sub, rest) = arg.split_once(char::is_whitespace).map(|(x, y)| (x, y.trim())).unwrap_or((arg, ""));
    match name {
        "help" => { let k = skills::all(); say(LIST.iter().filter(|c| arg.is_empty() || c.0.contains(arg) || fold(c.3).contains(&fold(arg))).map(|c| format!("  {:<34}{}", format!("/{} {}", c.0, c.2), c.3)).collect::<Vec<_>>().join("\n") + &if k.is_empty() { String::new() } else { format!("\nKỹ năng: {}", k.iter().map(|s| format!("/{}", s.name)).collect::<Vec<_>>().join(" ")) }) }
        "new" | "clear" => { a.reset(); say("Cuộc chat mới.".into()) }
        "sessions" => { let l: Vec<String> = talks().iter().take(20).map(|s| format!("  {} · {} · {}", s.id, local_text(s.meta.i("updated")), s.meta.s("title"))).collect(); say(if l.is_empty() { "Chưa có cuộc chat nào.".into() } else { l.join("\n") + "\nMở lại: /resume mã hoặc vài chữ trong tên" }) }
        "resume" => {
            if arg.is_empty() { return go(a, "sessions", "", ui) }
            let q = fold(arg);
            let s = talks().into_iter().find(|s| s.id != a.s.id && (s.id.contains(arg) || fold(s.meta.s("title")).contains(&q))).ok_or("Không thấy cuộc chat đó")?;
            let t = s.log().iter().rev().find(|m| m.s("role") == "assistant").map(|m| clip(m.s("text"), 400)).unwrap_or_default();
            let h = format!("Đã mở lại: {}\n{t}", s.meta.s("title"));
            a.resume(s);
            say(h)
        }
        "history" => say(a.s.transcript(20_000, false)),
        "title" => { if arg.is_empty() { return say(a.s.meta.s("title").into()) } a.s.meta.set("title", clip(arg, 80)); a.s.save(); say("Đã đặt tên.".into()) }
        "save" => { let p = a.w.cwd.join(if arg.is_empty() { format!("chat-{}.md", a.s.id) } else { arg.into() }); if p.exists() { return Err("Tệp đã có, hãy chọn tên khác".into()) } std::fs::write(&p, format!("# {}\n\n{}\n", a.s.meta.s("title"), a.s.transcript(usize::MAX, false))).map_err(|e| e.to_string())?; say(format!("Đã lưu {}", p.display())) }
        "retry" | "undo" => {
            let l = a.s.log();
            let n = if name == "retry" { 1 } else { arg.parse().unwrap_or(1usize).max(1) };
            let at = l.iter().enumerate().filter(|(_, m)| m.s("role") == "user").map(|x| x.0).rev().nth(n - 1).ok_or("Không còn lượt nào")?;
            let text = l[at].s("text").to_string();
            a.s.keep(at);
            a.brain = None;
            if name == "retry" { return Ok(Act::Ask(text)) }
            say(format!("Đã bỏ {n} lượt. Câu đã bỏ: {}", clip(&text, 200)))
        }
        "branch" => { let l = a.s.log(); let mut n = Session::new(&a.w.source); n.meta.set("parent", &a.s.id).set("title", if arg.is_empty() { format!("{} (nhánh)", a.s.meta.s("title")) } else { arg.into() }); for m in l { n.push(m) } n.save(); let old = a.s.id.clone(); a.resume(n); say(format!("Đang ở nhánh mới. Bản gốc: {old}")) }
        "compress" => { ui.notice("Đang gom…"); say(a.compress(arg)?) }
        "rollback" => {
            let l = tools::checkpoints(&a.s.id);
            if arg.is_empty() { return say(if l.is_empty() { "Chưa có tệp nào bị sửa trong phiên này.".into() } else { l.iter().take(20).enumerate().map(|(i, c)| format!("  {}. {} · {}{}", i + 1, local_text(c.i("at")), c.s("path"), if c.b("had") { "" } else { " (mới tạo)" })).collect::<Vec<_>>().join("\n") + "\nTrả về: /rollback số" }) }
            say(format!("Đã trả lại:\n{}", tools::rollback(&a.s.id, arg.parse().map_err(|_| "Hãy gõ một số")?)?))
        }
        "stop" => { a.stop.store(true, std::sync::atomic::Ordering::SeqCst); a.every = None; a.goal_left = 0; say("Đã dừng.".into()) }
        "bg" => {
            if arg.is_empty() { return Err("Hãy gõ việc cần làm".into()) }
            let (ask, cwd, id) = (arg.to_string(), a.w.cwd.clone(), clip(arg, 40));
            let n = BUSY.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
            std::thread::spawn(move || { let r = tools::worker(&ask, &[("HERMES_LEVEL", "smart")], &cwd, &|| false); BUSY.fetch_sub(1, std::sync::atomic::Ordering::SeqCst); cron::inbox_put(&id, &r.unwrap_or_else(|e| format!("Lỗi: {e}"))) });
            say(format!("Đang làm ngầm ({n} việc)."))
        }
        "btw" => { if arg.is_empty() { return Err("Hãy gõ câu hỏi".into()) } say(once(&a.w, "", "Answer the side question briefly, in its language, using the conversation if it helps.", &format!("Conversation:\n{}\n\nSide question: {arg}", a.s.transcript(60_000, false)))?) }
        "queue" => if arg.is_empty() { say("Gõ /queue tin nhắn, hoặc cứ gõ khi đang chạy.".into()) } else { Ok(Act::Ask(arg.into())) },
        "steer" => if arg.is_empty() { Err("Hãy gõ lời dặn".into()) } else { Ok(Act::Ask(arg.into())) },
        "goal" => match sub {
            "" => say(if a.goal.is_empty() { "Chưa có mục tiêu.".into() } else { format!("Mục tiêu: {} (còn {} lượt)", a.goal, a.goal_left) }),
            "clear" => { a.goal.clear(); say("Đã bỏ mục tiêu.".into()) }
            "pause" => { a.goal_left = 0; say("Đã tạm dừng.".into()) }
            "resume" if !a.goal.is_empty() => { a.goal_left = config().i("goal_turns"); Ok(Act::Ask(format!("[Keep working on the goal: {}]", a.goal))) }
            _ => { a.goal = arg.into(); a.goal_left = config().i("goal_turns").max(1); Ok(Act::Ask(format!("[Goal set by the person. Work until it is really met and show the evidence.]\n{arg}"))) }
        },
        "loop" => {
            if matches!(sub, "" | "off" | "stop") { a.every = None; return say("Không có việc lặp.".into()) }
            let ms = cron::when(sub)?.i("ms");
            if ms == 0 || rest.is_empty() { return Err("Ví dụ: /loop 10m kiểm tra trang web".into()) }
            a.every = Some((ms, now() + ms, rest.into()));
            Ok(Act::Ask(rest.into()))
        }
        "plan" => { if arg.is_empty() { return Err("Hãy gõ việc cần lập kế hoạch".into()) } let f = home().join("plans").join(format!("{}.md", local_text(now()).replace([':', ' '], "-"))); let _ = std::fs::create_dir_all(home().join("plans")); a.grants.insert(format!("write:{}", home().join("plans").display())); Ok(Act::Ask(format!("[Plan only. Look at whatever you need, but change nothing except the plan file.] Write a step by step plan: goal, what you found, steps with exact files and commands, how to check each step, risks. Save it to {} and give a short summary.\n\n{arg}", f.display()))) }
        "review" => Ok(Act::Ask("Use delegate_task to have one independent helper review the work we just did. Give it the paths and what the work should achieve, but not your opinion. Ask for real problems with evidence, worst first. Then tell me which ones are true.".into())),
        "refine" => { a.review(); say("Đang rút kinh nghiệm từ cuộc chat này.".into()) }
        "learn" => { if arg.is_empty() { return Err("Hãy gõ thư mục, địa chỉ web hoặc điều cần học".into()) } Ok(Act::Ask(format!("Learn this and save it as a skill named after the kind of task: {arg}\nRead the source with your tools, try the commands that are safe, then skill_manage: steps in order, commands that work, traps with reasons. Patch an existing skill if one covers it."))) }
        "init" => Ok(Act::Ask("Look over this project and write AGENTS.md in the working folder (update it if it exists): what it is, how to build, run and test, layout, conventions, traps. Under 120 lines, only things you verified.".into())),
        "moa" => {
            if arg.is_empty() { return Err("Hãy gõ câu hỏi".into()) }
            let l: Vec<String> = config().get("moa").list().iter().map(|x| x.str().to_string()).collect();
            let l = if l.is_empty() { vec!["opus".to_string(), "sonnet".into(), "haiku".into()] } else { l };
            ui.notice(&format!("Hỏi {}…", l.join(", ")));
            let q = format!("{}\n\nQuestion: {arg}", a.s.transcript(30_000, false));
            let w = &a.w;
            let r: Vec<String> = std::thread::scope(|s| l.iter().map(|m| { let q = &q; s.spawn(move || once(w, m, "Answer as well as you can, in the language of the question.", q).map(|t| format!("### {m}\n{t}"))) }).collect::<Vec<_>>().into_iter().filter_map(|h| h.join().ok()?.ok()).collect());
            if r.is_empty() { return Err("Không model nào trả lời".into()) }
            Ok(Act::Ask(format!("{arg}\n\n[Drafts from other models, not from the person. Check them, keep what is right, and write one better answer.]\n{}", r.join("\n\n"))))
        }
        "model" => {
            if arg.is_empty() { return say(table(&a.w)) }
            let (m, all) = (arg.replace("--global", "").trim().to_string(), arg.contains("--global"));
            let (p, m) = match m.split_once(':') { Some((p, m)) if matches!(p, "claude" | "codex" | "api") => (Some(p.to_string()), m.to_string()), _ => (None, m) };
            if !m.bytes().all(|c| c.is_ascii_alphanumeric() || b"-._[]:/".contains(&c)) || m.starts_with('-') { return Err("Tên model không hợp lệ".into()) }
            if let Some(p) = p { a.w.provider = p }
            a.w.model = if m == "default" { String::new() } else { m };
            a.s.meta.set("model", &a.w.model);
            if all { set("model", Some(V::from(&a.w.model)))?; set("provider", Some(V::from(&a.w.provider)))? }
            say(table(&a.w))
        }
        "provider" => { if !matches!(arg, "claude" | "codex" | "api") { return Err("claude, codex hoặc api".into()) } if arg == "api" && config().at("api.url").str().is_empty() { return Err("Chưa đặt API. Mở cửa sổ lệnh rồi gõ: hermes api setup".into()) } a.w.provider = arg.into(); a.w.model.clear(); set("provider", Some(V::from(arg)))?; set("model", Some(V::from("")))?; say(format!("Đang chạy bằng {arg}.")) }
        "api" => say(crate::api::manage("")?),
        "vault" => say(if sub == "remove" { crate::vault::remove(rest)? } else { crate::vault::listing() + "\nThêm ở cửa sổ lệnh, không gõ mật khẩu vào chat: hermes vault add" }),
        "remote" => {
            if arg.is_empty() { return say(crate::remote::here().map_or("Đang làm trên máy này. Đổi: /remote ssh người@máy hoặc /remote docker tên".into(), |r| format!("Đang làm trên {}. Về máy này: /remote off", r.label()))) }
            if arg == "off" { set("remote", None)?; a.brain = None; return say("Đã về máy này.".into()) }
            let r = crate::remote::of(arg).ok_or("Gõ: ssh người@máy, ssh người@máy:cổng, docker tên, hoặc off")?;
            ui.notice("Đang thử kết nối…");
            let (c, o) = r.run("uname -sm; pwd", 20, &|| false)?;
            if c != 0 { return Err(format!("Không vào được {}: {}", r.label(), clip(o.trim(), 600))) }
            set("remote", Some(V::from(arg)))?;
            a.brain = None;
            say(format!("Lệnh và tệp giờ chạy trên {} ({}). Về máy này: /remote off", r.label(), o.split_whitespace().collect::<Vec<_>>().join(" ")))
        }
        "reasoning" => { if arg.is_empty() { return say(a.w.reasoning.clone()) } if !["none", "low", "medium", "high", "xhigh", "max"].contains(&arg) { return Err("none, low, medium, high, xhigh, max".into()) } a.w.reasoning = arg.into(); set("reasoning", Some(V::from(arg)))?; say(format!("Mức suy nghĩ: {arg}")) }
        "approvals" => { if arg.is_empty() { return say(format!("{} (manual: hỏi mọi việc có thể thay đổi máy · smart: chỉ hỏi việc nguy hiểm · off: không hỏi)", a.w.level)) } if !["manual", "smart", "off"].contains(&arg) { return Err("manual, smart hoặc off".into()) } a.w.level = arg.into(); set("approvals", Some(V::from(arg)))?; say(format!("Hỏi phép: {arg}")) }
        "yolo" => { a.w.level = if a.w.level == "off" { "manual" } else { "off" }.into(); say(if a.w.level == "off" { "Bật: phiên này chạy mọi thứ không hỏi." } else { "Tắt: sẽ hỏi trước." }.into()) }
        "personality" => { if arg.is_empty() { return say(PERSONAS.iter().map(|p| p.0).collect::<Vec<_>>().join(" · ") + " · none, hoặc tự tả") } set("personality", Some(V::from(if arg == "none" { "" } else { arg })))?; a.brain = None; /* API giữ nguyên lời dặn hệ thống trong cả phiên, nên phải mở lại. */ if config().s("provider") == "api" { a.s.meta.del("engine"); a.s.save() } say("Đã đổi giọng điệu.".into()) }
        "config" => { if arg.is_empty() { return say(config().pairs().iter().map(|(k, v)| format!("  {k} = {}", if k == "telegram" || k == "api" { "(đã đặt)".into() } else { v.dump() })).collect::<Vec<_>>().join("\n") + &format!("\nTệp: {}", home().join("config.json").display())) } if rest.is_empty() { return say(if sub.starts_with("api") || sub.starts_with("telegram") { "(đã giấu)".into() } else { config().at(sub).dump() }) } set(sub, Some(parse(rest).unwrap_or_else(|| V::from(rest))))?; say(format!("{sub} = {rest}")) }
        "verbose" => { let n = match config().s("tool_progress") { "off" => "all", "all" => "verbose", _ => "off" }; set("tool_progress", Some(V::from(n)))?; say(format!("Hiện công cụ: {n}")) }
        "toolsets" => { let off = config(); say(tools::SETS.iter().map(|s| format!("  {} {}: {}", if off.get("disabled_tools").list().iter().any(|d| d.str() == s.0) { "○" } else { "●" }, s.0, s.1.join(", "))).collect::<Vec<_>>().join("\n")) }
        "tools" => {
            let mut off = config().get("disabled_tools").list().to_vec();
            match sub {
                "on" | "enable" => off.retain(|d| d.str() != rest),
                "off" | "disable" => { if !tools::SETS.iter().any(|s| s.0 == rest || s.1.contains(&rest)) { return Err("Không có công cụ đó".into()) } off.push(V::from(rest)) }
                _ => return say(tools::defs().iter().map(|t| format!("  {:<18}{}", t.s("name"), clip(t.s("description"), 80))).collect::<Vec<_>>().join("\n") + "\nTắt: /tools off tên"),
            }
            set("disabled_tools", Some(V::Arr(off)))?;
            a.brain = None;
            say("Đã đổi.".into())
        }
        "skills" => match sub {
            "browse" | "search" => { let l = skills::hub(if rest.contains('/') { rest } else { "" })?; let q = if rest.contains('/') { "" } else { rest }; say(l.iter().filter(|p| p.contains(q)).map(|p| format!("  {}", p.rsplit('/').next().unwrap_or(p))).collect::<Vec<_>>().join("\n") + "\nCài: /skills install tên") }
            "install" => { let n = skills::install(rest)?; a.brain = None; say(format!("Đã cài {n}. Nên xem qua nội dung: {}", skills::get(&n)?.dir.display())) }
            "view" => say(skills::view(rest, "")?),
            "remove" => { skills::archive(rest)?; a.brain = None; say(format!("Đã cất {rest}. Lấy lại: /curator restore {rest}")) }
            _ => { let l = skills::all(); say(if l.is_empty() { "Chưa có kỹ năng. Xem kho: /skills browse".into() } else { l.iter().map(|s| format!("  /{} · {}", s.name, clip(&s.about, 90))).collect::<Vec<_>>().join("\n") }) }
        },
        "memory" => { if sub == "clear" { for u in [false, true] { let f = memory_file(u); if f.exists() { std::fs::rename(&f, f.with_extension("old.md")).map_err(|e| e.to_string())? } } a.brain = None; return say("Đã xoá trí nhớ (bản cũ còn ở tệp .old.md).".into()) } let m = memory_block(true) + "\n" + &memory_block(false); say(if m.trim().is_empty() { "Chưa nhớ gì.".into() } else { m }) }
        "mcp" => {
            let w: Vec<&str> = rest.split_whitespace().collect();
            match sub {
                "add" if w.len() >= 2 && good(w[0]) && w[0] != "hermes" => { let v = if w[1].starts_with("http") { obj! { "type" => "http", "url" => w[1] } } else { let exe = proc::which(w[1]).ok_or("Không tìm thấy lệnh đó")?; obj! { "command" => exe.display().to_string(), "args" => w[2..].iter().map(|x| V::from(*x)).collect::<Vec<_>>() } }; set(&format!("mcp_servers.{}", w[0]), Some(v))?; a.brain = None; say(format!("Đã thêm {}.", w[0])) }
                "remove" => { set(&format!("mcp_servers.{rest}"), None)?; a.brain = None; say("Đã gỡ.".into()) }
                _ => say(config().get("mcp_servers").pairs().iter().map(|(k, v)| format!("  {k}: {}{}", v.s("url"), v.s("command"))).collect::<Vec<_>>().join("\n") + "\nThêm: /mcp add tên lệnh… hoặc /mcp add tên https://…"),
            }
        }
        "cron" => say(if sub.is_empty() { cron::listing() + "\nTạo lịch: cứ nhờ bằng lời, ví dụ \"8h sáng mỗi ngày nhắc tôi…\"" } else { cron::tool(&obj! { "action" => sub, "job_id" => rest }, &a.s.id)? }),
        "curator" => match sub {
            "run" | "preview" => { ui.notice("Đang xem kho kỹ năng…"); let r = curate(sub == "preview")?; a.brain = None; say(r) }
            "pin" | "unpin" | "lock" | "unlock" => { skills::mark(rest, if sub.ends_with("pin") { "pinned" } else { "locked" }, !sub.starts_with("un"))?; say("Đã đánh dấu.".into()) }
            "restore" => { skills::restore(rest)?; a.brain = None; say(format!("Đã lấy lại {rest}.")) }
            _ => { let u = skills::usage(); say(format!("{}\nĐã cất: {}", skills::all().iter().map(|s| { let m = u.at(&s.name); format!("  {} · dùng {} · sửa {}{}{}", s.name, m.i("uses"), m.i("edits"), if m.b("pinned") { " · ghim" } else { "" }, if m.b("locked") { " · khoá" } else { "" }) }).collect::<Vec<_>>().join("\n"), skills::archived().join(", "))) }
        },
        "kanban" => match sub {
            "add" => { let (who, t) = rest.split_once(' ').ok_or("Ví dụ: /kanban add default viết báo cáo")?; let r = kanban::tool("kanban_create", &obj! { "title" => t, "body" => t, "assignee" => who })?; a.brain = None; say(r) }
            "show" => say(kanban::tool("kanban_show", &obj! { "task_id" => rest })?),
            "unblock" => say(kanban::tool("kanban_unblock", &obj! { "task_id" => rest })?),
            "done" => say(kanban::tool("kanban_complete", &obj! { "task_id" => rest, "summary" => "Người dùng đã duyệt" })?),
            "remove" => say(if kanban::remove(rest) { "Đã xoá thẻ." } else { "Không có thẻ đó" }.into()),
            _ => say(kanban::tool("kanban_list", &obj! {})?),
        },
        "agents" => say(format!("Việc ngầm: {}\nLịch:\n{}\nBảng việc:\n{}", BUSY.load(std::sync::atomic::Ordering::SeqCst), cron::listing(), kanban::tool("kanban_list", &obj! { "status" => "running" })?)),
        "status" => say(format!("Phiên {} · {}\n{} · {} · suy nghĩ {} · hỏi phép {}\nHồ sơ {} · thư mục {}\nNgữ cảnh {} token · {} lượt · {} lần dùng công cụ", a.s.id, a.s.meta.s("title"), a.w.provider, if a.w.model.is_empty() { "model mặc định" } else { &a.w.model }, a.w.reasoning, a.w.level, profile(), a.w.cwd.display(), a.s.meta.i("context"), a.s.meta.i("calls"), a.s.meta.i("tools"))),
        "context" => { let k = |s: usize| s / 4; let sys = system(&a.w); say(format!("Lượt gần nhất: {} token\nLời dặn: khoảng {}\nCông cụ: khoảng {}\nCuộc chat: khoảng {}\nGom lại: /compress", a.s.meta.i("context"), k(sys.len()), k(V::Arr(tools::defs()).dump().len()), k(a.s.transcript(usize::MAX, true).len()))) }
        "usage" => say(format!("Phiên này: vào {} · ra {} token, {} lượt", a.s.meta.i("in"), a.s.meta.i("out"), a.s.meta.i("calls"))),
        "insights" => {
            let days = arg.parse().unwrap_or(30i64);
            let l: Vec<Session> = Session::all(&profile()).into_iter().filter(|s| now() - s.meta.i("updated") < days * 86_400_000).collect();
            let sum = |k: &str| l.iter().map(|s| s.meta.i(k)).sum::<i64>();
            let mut t = std::collections::HashMap::<String, usize>::new();
            for s in l.iter().take(300) { for m in s.log() { if m.s("role") == "tool" { *t.entry(m.s("name").into()).or_default() += 1 } } }
            let mut t: Vec<_> = t.into_iter().collect();
            t.sort_by_key(|x| std::cmp::Reverse(x.1));
            say(format!("{days} ngày qua: {} cuộc chat, {} lượt, vào {} · ra {} token\nCông cụ hay dùng: {}", l.len(), sum("calls"), sum("in"), sum("out"), t.iter().take(8).map(|x| format!("{} {}", x.0, x.1)).collect::<Vec<_>>().join(", ")))
        }
        "profile" => say(format!("{} · {}\nCó: {}", profile(), home().display(), profiles().join(", "))),
        "diff" => { let (_, o) = proc::shell("git diff --stat; git diff", &a.w.cwd, 30, &|| false)?; say(if o.trim().is_empty() { "Không có thay đổi.".into() } else { cut(&o, 20_000).into() }) }
        "image" => { let p = a.w.cwd.join(arg.trim_matches('"')); if !p.is_file() { return Err("Không thấy tệp ảnh".into()) } a.images.push(p); say("Đã gắn ảnh, gõ câu hỏi đi.".into()) }
        "paste" => { let f = home().join("tmp").join(format!("{}.png", uuid())); let _ = std::fs::create_dir_all(home().join("tmp")); proc::shell(&format!("Add-Type -AssemblyName System.Windows.Forms,System.Drawing;$i=[Windows.Forms.Clipboard]::GetImage();if($i){{$i.Save('{}')}}", f.display().to_string().replace('\'', "''")), &a.w.cwd, 20, &|| false)?; if !f.exists() { return Err("Bộ nhớ tạm không có ảnh".into()) } a.images.push(f); say("Đã gắn ảnh, gõ câu hỏi đi.".into()) }
        "copy" => { let l = a.s.log(); let t = l.iter().rev().find(|m| m.s("role") == "assistant").ok_or("Chưa có câu trả lời")?.s("text"); proc::shell(&format!("Set-Clipboard -Value ([Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('{}')))", b64(t.as_bytes())), &a.w.cwd, 20, &|| false)?; say("Đã chép.".into()) }
        "prompt" => { let f = home().join("tmp").join("prompt.md"); put(f.clone(), arg)?; let _ = std::process::Command::new(std::env::var("EDITOR").unwrap_or("notepad".into())).arg(&f).status(); let t = read(f.clone()); let _ = std::fs::remove_file(f); if t.trim().is_empty() { say("Trống, không gửi.".into()) } else { Ok(Act::Ask(t.trim().into())) } }
        "version" => say(format!("Hermes (Galoa) {}", env!("CARGO_PKG_VERSION"))),
        "quit" => Ok(Act::Quit),
        _ => Ok(Act::Not),
    }
}
pub static BUSY: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// Các cuộc chat của người dùng, bỏ phiên phụ.
pub fn talks() -> Vec<Session> { Session::all(&profile()).into_iter().filter(|s| matches!(s.meta.s("source"), "cli" | "bubble" | "telegram")).collect() }
/// Dán ảnh hay chọn tệp để lại trong tmp: dọn cái cũ quá một ngày.
pub fn sweep() { for f in std::fs::read_dir(home().join("tmp")).into_iter().flatten().flatten() { let p: PathBuf = f.path(); if p.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() > 86_400)) { let _ = std::fs::remove_file(p); } } }
