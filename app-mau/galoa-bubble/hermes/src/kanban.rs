//! Bảng việc chung cho nhiều hồ sơ: mỗi thẻ do một hồ sơ nhận và chạy trong tiến trình riêng.
use crate::{json::{parse, V}, proc, store::*, util::*};
use std::process::Stdio;

fn file() -> std::path::PathBuf { root().join("kanban.json") }
pub fn tasks() -> Vec<V> { parse(&read(file())).map(|v| v.list().to_vec()).unwrap_or_default() }
fn edit<T>(f: impl FnOnce(&mut Vec<V>) -> T) -> T { let _g = lock("kanban"); let mut t = tasks(); let r = f(&mut t); let _ = put(file(), &V::Arr(t).dump()); r }
pub fn mine() -> String { std::env::var("HERMES_KANBAN_TASK").unwrap_or_default() }
/// Chỉ đưa công cụ này cho model khi bảng đang được dùng.
pub fn on() -> bool { !mine().is_empty() || !tasks().is_empty() }
pub const TOOLS: [&str; 14] = ["kanban_show", "kanban_list", "kanban_create", "kanban_complete", "kanban_block", "kanban_unblock", "kanban_comment", "kanban_link", "kanban_heartbeat", "kanban_request_review", "kanban_request_changes", "kanban_attach", "kanban_attach_url", "kanban_attachments"];
pub fn defs() -> Vec<V> {
    let s = |d: &str| obj! { "type" => "string", "description" => d };
    let t = |n: &str, d: &str, p: V, r: V| obj! { "name" => n, "description" => d, "inputSchema" => obj! { "type" => "object", "properties" => p, "required" => r } };
    let id = || s("Card id; default is the card you are working on");
    vec![
        t("kanban_show", "Read one card of the shared board: text, results of its parents, comments.", obj! { "task_id" => id() }, arr![]),
        t("kanban_list", "List the cards.", obj! { "status" => s("ready, running, blocked, review or done") }, arr![]),
        t("kanban_create", "Add a card that another profile runs on its own. It cannot see this chat: put everything it needs in body. It starts when all parents are done.", obj! { "title" => s("Short title"), "body" => s("The whole task"), "assignee" => s("An existing profile"), "parents" => obj! { "type" => "array", "items" => s("Card id") } }, arr!["title", "body", "assignee"]),
        t("kanban_complete", "Finish a card with a summary that the next cards can use. Only when the work is really done.", obj! { "task_id" => id(), "summary" => s("What was done and where it is") }, arr!["summary"]),
        t("kanban_block", "Stop a card because a person has to decide something.", obj! { "task_id" => id(), "reason" => s("What is needed") }, arr!["reason"]),
        t("kanban_unblock", "Put a blocked card back in line.", obj! { "task_id" => id() }, arr!["task_id"]),
        t("kanban_comment", "Write a comment on a card.", obj! { "task_id" => id(), "text" => s("Comment") }, arr!["text"]),
        t("kanban_link", "Make a card wait for another.", obj! { "task_id" => id(), "parent" => s("Card that must finish first") }, arr!["task_id", "parent"]),
        t("kanban_heartbeat", "Say that long work is still going.", obj! { "note" => s("Progress") }, arr![]),
        t("kanban_request_review", "Hand the card to a reviewer before it counts as done.", obj! { "summary" => s("What to review"), "reviewer" => s("Profile; empty is a person") }, arr!["summary"]),
        t("kanban_attach", "Keep a copy of a finished file (report, picture, export) with a card, up to 25 MB.", obj! { "task_id" => id(), "path" => s("Full path of the file") }, arr!["path"]),
        t("kanban_attach_url", "Download a file from the web and keep it with a card, up to 25 MB.", obj! { "task_id" => id(), "url" => s("http(s) address"), "name" => s("File name") }, arr!["url"]),
        t("kanban_attachments", "List a card's files with their paths.", obj! { "task_id" => id() }, arr![]),
        t("kanban_request_changes", "As the reviewer: send the card back with what to fix.", obj! { "task_id" => id(), "text" => s("What to fix") }, arr!["text"]),
    ]
}
const MOST: usize = 25 << 20;
fn files(id: &str) -> String { let mut l: Vec<String> = std::fs::read_dir(root().join("kanban-files").join(id)).into_iter().flatten().flatten().map(|f| format!("{} ({} bytes)", f.path().display(), f.metadata().map_or(0, |m| m.len()))).collect(); l.sort(); l.join("\n") }
fn attach(id: &str, name: &str, b: &[u8]) -> Result<String, String> {
    if !tasks().iter().any(|t| t.s("id") == id) { return Err("No card with that id".into()) }
    if b.len() > MOST { return Err("The file is over 25 MB".into()) }
    // Chỉ giữ tên tệp, không nhận đường dẫn.
    let n: String = name.rsplit(['/', '\\']).next().unwrap_or("").chars().map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c }).take(120).collect();
    let n = n.trim_matches([' ', '.']);
    let d = root().join("kanban-files").join(id);
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let mut p = d.join(if n.is_empty() { "file" } else { n });
    if p.exists() { p = d.join(format!("{}-{}", hex(&random::<2>()), if n.is_empty() { "file" } else { n })) }
    std::fs::write(&p, b).map_err(|e| e.to_string())?;
    Ok(format!("Attached: {}", p.display()))
}
fn line(t: &V) -> String { format!("[{}] {} · {} · {}", t.s("id"), t.s("status"), t.s("assignee"), t.s("title")) }
pub fn tool(n: &str, a: &V) -> Result<String, String> {
    let id = if a.s("task_id").is_empty() { mine() } else { a.s("task_id").into() };
    let me = profile();
    let one = |f: &dyn Fn(&mut V)| edit(|l| l.iter_mut().find(|t| t.s("id") == id).map(|t| { f(t); line(t) }).ok_or_else(|| "No card with that id".to_string()));
    let note = |t: &mut V, s: &str| { let c = obj! { "by" => &me, "text" => s, "at" => now() }; t.sub("comments").list_mut().push(c) };
    match n {
        "kanban_list" => { let l: Vec<String> = tasks().iter().filter(|t| a.s("status").is_empty() || t.s("status") == a.s("status")).map(line).collect(); Ok(if l.is_empty() { "(empty)".into() } else { l.join("\n") }) }
        "kanban_show" => {
            let l = tasks();
            let t = l.iter().find(|t| t.s("id") == id).ok_or("No card with that id")?;
            let up: String = t.get("parents").list().iter().filter_map(|p| l.iter().find(|x| x.s("id") == p.str())).map(|p| format!("\nParent {}\n{}\n", line(p), p.s("summary"))).collect();
            let c: String = t.get("comments").list().iter().map(|c| format!("\n{} ({}): {}", c.s("by"), local_text(c.i("at")), c.s("text"))).collect();
            Ok(format!("{}\n\n{}\n{up}\nSummary: {}\nFiles:\n{}\nComments:{c}", line(t), t.s("body"), t.s("summary"), files(&id)))
        }
        "kanban_create" => {
            if !profiles().iter().any(|p| p == a.s("assignee")) { return Err(format!("No profile '{}'. Profiles: {}", a.s("assignee"), profiles().join(", "))) }
            if a.s("title").trim().is_empty() { return Err("title is empty".into()) }
            edit(|l| {
                for p in a.get("parents").list() { if !l.iter().any(|t| t.s("id") == p.str()) { return Err(format!("No card {}", p.str())) } }
                let t = obj! { "id" => format!("t{}", hex(&random::<3>())), "title" => clip(a.s("title"), 100), "body" => a.s("body"), "assignee" => a.s("assignee"), "parents" => V::Arr(a.get("parents").list().to_vec()), "status" => "ready", "comments" => arr![], "at" => now(), "by" => &me };
                let s = line(&t);
                l.push(t);
                Ok(s)
            })
        }
        "kanban_complete" => one(&|t| { t.set("status", "done").set("summary", a.s("summary")); }),
        "kanban_block" => one(&|t| { t.set("status", "blocked"); note(t, &format!("Blocked: {}", a.s("reason"))) }),
        "kanban_unblock" => one(&|t| { t.set("status", "ready").set("tries", 0); }),
        "kanban_comment" => one(&|t| note(t, a.s("text"))),
        "kanban_heartbeat" => one(&|t| { t.set("beat", now()); if !a.s("note").is_empty() { note(t, a.s("note")) } }),
        "kanban_request_review" => { let r = a.s("reviewer"); if !r.is_empty() && !profiles().iter().any(|p| p == r) { return Err("No such profile".into()) } one(&|t| { let w = t.s("assignee").to_string(); t.set("worker", w).set("status", "review").set("reviewer", r).set("summary", a.s("summary")); }) }
        "kanban_request_changes" => one(&|t| { let w = t.s("worker").to_string(); if !w.is_empty() { t.set("assignee", w); } t.set("status", "ready"); note(t, &format!("Changes needed: {}", a.s("text"))) }),
        "kanban_attach" => { let p = std::path::Path::new(a.s("path")); if !p.is_absolute() { return Err("Give the full path".into()) } if p.metadata().map_err(|e| e.to_string())?.len() > MOST as u64 { return Err("The file is over 25 MB".into()) } attach(&id, &p.file_name().unwrap_or_default().to_string_lossy(), &std::fs::read(p).map_err(|e| e.to_string())?) }
        "kanban_attach_url" => { let u = a.s("url"); let n = if a.s("name").is_empty() { u.split(['?', '#']).next().unwrap_or("") } else { a.s("name") }; attach(&id, n, &crate::web::bytes(u, MOST)?) }
        "kanban_attachments" => { let l = files(&id); Ok(if l.is_empty() { "(none)".into() } else { l }) }
        "kanban_link" => {
            let p = a.s("parent").to_string();
            edit(|l| {
                // Không cho hai thẻ chờ lẫn nhau.
                fn above(l: &[V], from: &str, to: &str, n: u8) -> bool { from == to || n < 50 && l.iter().find(|t| t.s("id") == from).is_some_and(|t| t.get("parents").list().iter().any(|p| above(l, p.str(), to, n + 1))) }
                if !l.iter().any(|t| t.s("id") == p) { return Err("No parent card".into()) }
                if above(l, &p, &id, 0) { return Err("That would make a circle".into()) }
                let t = l.iter_mut().find(|t| t.s("id") == id).ok_or("No card with that id")?;
                t.sub("parents").list_mut().push(V::from(p));
                Ok(line(t))
            })
        }
        _ => Err(format!("There is no tool named {n}")),
    }
}
pub fn remove(id: &str) -> bool { edit(|l| { let n = l.len(); l.retain(|t| t.s("id") != id); l.len() < n }) }
/// Phát thẻ sẵn sàng cho hồ sơ nhận nó; tối đa 3 thẻ cùng lúc.
pub fn tick() {
    if !tasks().iter().any(|t| matches!(t.s("status"), "ready" | "running" | "review")) { return }
    let go = edit(|l| {
        let t = now();
        for x in l.iter_mut().filter(|x| x.s("status") == "running" && t - x.i("beat") > 300_000) { x.set("status", "ready"); }
        let done: Vec<String> = l.iter().filter(|x| x.s("status") == "done").map(|x| x.s("id").into()).collect();
        let mut room = 3usize.saturating_sub(l.iter().filter(|x| x.s("status") == "running").count());
        let mut o = vec![];
        for x in l.iter_mut() {
            let review = x.s("status") == "review" && !x.s("reviewer").is_empty();
            if room == 0 || !(review || x.s("status") == "ready" && x.get("parents").list().iter().all(|p| done.iter().any(|d| d == p.str()))) { continue }
            let n = x.i("tries") + 1;
            if n > 6 { x.set("status", "blocked"); continue }
            if review { let r = x.s("reviewer").to_string(); x.set("assignee", r).set("reviewer", ""); }
            x.set("tries", n).set("status", "running").set("beat", t).set("reviewing", review);
            room -= 1;
            o.push((x.s("id").to_string(), x.s("assignee").to_string()));
        }
        o
    });
    for (id, who) in go { let _ = proc::me().env("HERMES_PROFILE", who).env("HERMES_KANBAN_TASK", &id).env_remove("HERMES_SESSION").args(["--kanban-run", &id]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn(); }
}
pub fn run(id: &str) -> i32 {
    let i = id.to_string();
    std::thread::spawn(move || loop { std::thread::sleep(std::time::Duration::from_secs(60)); edit(|l| if let Some(t) = l.iter_mut().find(|t| t.s("id") == i) { t.set("beat", now()); }) });
    let Some(t) = tasks().into_iter().find(|t| t.s("id") == id) else { return 1 };
    let how = if t.b("reviewing") { "You are the reviewer. Check the work; approve with kanban_complete or send it back with kanban_request_changes." } else { "Do the work, then call kanban_complete with a real summary. If a person has to decide something, call kanban_block. Never complete work that is not done." };
    let r = crate::agent::quiet(&format!("[Card {id} of the shared board is yours. Nobody is here to answer questions. {how}]\n\n{}", tool("kanban_show", &obj! { "task_id" => id }).unwrap_or_default()), "kanban", "", None);
    // Dừng mà chưa chốt thẻ thì để người xem, không tự coi là xong.
    let left = tasks().iter().any(|t| t.s("id") == id && t.s("status") == "running");
    if left { let _ = tool("kanban_block", &obj! { "task_id" => id, "reason" => match &r { Ok(t) => format!("It ended without closing the card. It said: {}", clip(t, 1000)), Err(e) => e.clone() } }); }
    if let Some(t) = tasks().iter().find(|t| t.s("id") == id && t.s("status") != "ready") { crate::cron::inbox_put("Kanban", &line(t)) }
    r.is_err() as i32
}
#[cfg(test)]
mod tests { use super::*;
    #[test] fn board() {
        crate::store::tests::data();
        let mk = |t: &str, p: V| tool("kanban_create", &obj! { "title" => t, "body" => "b", "assignee" => "default", "parents" => p }).unwrap()[1..8].to_string();
        let a = mk("A", arr![]); let b = mk("B", arr![&*a]);
        assert!(tool("kanban_link", &obj! { "task_id" => &a, "parent" => &b }).unwrap_err().contains("circle"));
        assert!(tool("kanban_create", &obj! { "title" => "x", "assignee" => "nobody" }).is_err());
        let f = std::env::temp_dir().join(format!("k-{}.txt", hex(&random::<4>())));
        std::fs::write(&f, "x").unwrap();
        tool("kanban_attach", &obj! { "task_id" => &a, "path" => f.display().to_string() }).unwrap();
        assert!(tool("kanban_attachments", &obj! { "task_id" => &a }).unwrap().contains("k-") && attach(&a, "..\\..\\x/..", b"").unwrap().ends_with("file"));
        let _ = std::fs::remove_file(f);
        tool("kanban_complete", &obj! { "task_id" => &a, "summary" => "kết quả A" }).unwrap();
        assert!(tool("kanban_show", &obj! { "task_id" => &b }).unwrap().contains("kết quả A"));
        assert!(remove(&a) && remove(&b) && !on());
    }
}
