//! Gọi thẳng model qua API, không cần Claude Code hay Codex: vòng lặp công cụ chạy ngay trong tiến trình này nên nhẹ hơn nhiều.
//! Hai kiểu: Messages của Claude, và chat/completions mà OpenAI, OpenRouter, Ollama, LM Studio… cùng dùng.
use crate::{brain::*, json::{parse, V}, net, proc::*, store::*, tools::{self, Box_}, util::*};
use std::{collections::HashSet, fs, io::Write, path::PathBuf, process::{Child, ChildStdin, Stdio}, sync::{atomic::{AtomicBool, Ordering::SeqCst}, mpsc::Receiver, Mutex}, time::{Duration, Instant}};

struct Conf { claude: bool, url: String, key: String, model: String }
const NAMES: [(&str, &str); 4] = [("fable", "claude-fable-5-2"), ("opus", "claude-opus-5-6"), ("sonnet", "claude-sonnet-5-6"), ("haiku", "claude-haiku-5-5")];
fn conf(model: &str) -> Result<Conf, String> {
    let c = config();
    let a = c.get("api");
    if a.s("url").is_empty() { return Err("Chưa đặt API. Mở cửa sổ lệnh rồi gõ: hermes api setup".into()) }
    let key = if a.s("key").is_empty() { String::new() } else { seal(a.s("key"), true).ok_or("Không mở được khoá API đã lưu. Gõ lại: hermes api setup")? };
    let claude = a.s("kind") == "claude";
    // Nút model của bong bóng gửi tên ngắn; máy chủ khác thì không có các model đó.
    let model = match NAMES.iter().find(|n| n.0 == model) { Some(n) if claude => n.1, Some(_) => a.s("model"), None if model.is_empty() => a.s("model"), None => model };
    if model.is_empty() { return Err("Chưa chọn model. Gõ: /model tên --global".into()) }
    Ok(Conf { claude, url: a.s("url").into(), key, model: model.into() })
}
impl Conf {
    fn official(&self) -> bool { net::url(&self.url).is_some_and(|u| u.https && u.host == "api.anthropic.com") }
    fn head(&self) -> Vec<(&'static str, String)> {
        let mut h = vec![("Content-Type", "application/json".to_string())];
        if self.claude { h.push(("anthropic-version", if self.official() { "2026-10-21" } else { "2023-06-01" }.into())) }
        if self.key.is_empty() { return h }
        if self.claude { h.push(("x-api-key", self.key.clone())) }
        if !self.official() { h.push(("Authorization", format!("Bearer {}", self.key))) }
        h
    }
    fn at(&self, path: &str) -> String { format!("{}/{path}", self.url) }
    /// Lời báo lỗi của máy chủ, không bao giờ kèm khoá.
    fn fail(&self, status: u32, t: &str) -> String {
        let v = parse(t).unwrap_or_default();
        let m = [v.at("error.message").str(), v.s("message"), v.s("error"), t].into_iter().find(|s| !s.is_empty()).unwrap_or("").to_string();
        let m = if self.key.is_empty() { m } else { m.replace(&self.key, "•••") };
        format!("API {status}: {}", if status == 401 && m.is_empty() { "khoá không đúng".into() } else { clip(&m, 400) })
    }
}
/// Địa chỉ gốc gọn lại, có sẵn /v1. Khoá không được đi qua http ra ngoài mạng nội bộ.
fn base(u: &str, key: &str) -> Result<String, String> {
    let u = u.trim().trim_end_matches('/');
    let u = ["/chat/completions", "/messages", "/models"].iter().fold(u, |u, e| u.strip_suffix(e).unwrap_or(u));
    let p = net::url(u).ok_or("Địa chỉ phải bắt đầu bằng https:// hoặc http://")?;
    let near = net::loopback(&p.host) || p.host.trim_matches(['[', ']']).parse().is_ok_and(|ip| !crate::web::public(ip));
    if !p.https && !near && !key.is_empty() { return Err("Máy chủ ngoài mạng nội bộ phải dùng https, nếu không khoá sẽ bị lộ".into()) }
    Ok(if p.path == "/" { format!("{u}/v1") } else { u.into() })
}

#[derive(Default)] struct Got { text: String, msg: V, calls: Vec<(String, String, Option<V>)>, input: i64, output: i64, why: String, stopped: bool }
fn grow(v: &mut V, k: &str, t: &str) { if let V::Str(s) = v.sub(k) { s.push_str(t) } else { v.set(k, t); } }
/// Một lần hỏi model, đọc câu trả lời khi nó đang chảy về.
fn ask(c: &Conf, sys: &str, defs: &[V], msgs: &[V], effort: &str, stop: &AtomicBool, say: &mut dyn FnMut(&str)) -> Result<Got, String> {
    let cache = obj! { "type" => "ephemeral" };
    let (path, mut b, mut last) = if c.claude {
        let mut b = obj! { "model" => &c.model, "max_tokens" => config().i("max_tokens").max(1024), "stream" => true, "system" => arr![obj! { "type" => "text", "text" => sys, "cache_control" => &cache }] };
        // Đời cũ không hiểu cách suy nghĩ này.
        if c.model.contains("claude") && !["claude-3", "-4-0", "-4-1", "-4-5", "4-2025"].iter().any(|k| c.model.contains(k)) { b.set("thinking", obj! { "type" => "adaptive" }).set("output_config", obj! { "effort" => effort }); }
        // Bị bộ lọc từ chối nhầm thì máy chủ tự thử model dự phòng.
        if c.official() && ["fable-5-", "opus-5", "sonnet-5-"].iter().any(|k| c.model.contains(k)) { b.set("fallbacks", "default"); }
        if !defs.is_empty() { b.set("tools", defs.iter().map(|d| obj! { "name" => d.s("name"), "description" => d.s("description"), "input_schema" => d.get("inputSchema") }).collect::<Vec<_>>()); }
        ("messages", b, msgs.last().cloned().unwrap_or_default())
    } else {
        let mut b = obj! { "model" => &c.model, "stream" => true, "stream_options" => obj! { "include_usage" => true } };
        if !defs.is_empty() { b.set("tools", defs.iter().map(|d| obj! { "type" => "function", "function" => obj! { "name" => d.s("name"), "description" => d.s("description"), "parameters" => d.get("inputSchema") } }).collect::<Vec<_>>()); }
        ("chat/completions", b, msgs.last().cloned().unwrap_or_default())
    };
    // Đánh dấu chỗ nhớ đệm ở cuối để lượt sau không trả tiền lại phần đã gửi.
    if c.claude { if let Some(x) = last.sub("content").list_mut().last_mut() { x.set("cache_control", cache); } }
    let mut h = c.head();
    if b.has("fallbacks") { h.push(("anthropic-beta", "server-side-fallback-2026-07-01".into())) }
    b.del("messages");
    // Ghép chữ thẳng, không chép cả cuộc chat thêm một lần trong bộ nhớ.
    let mut body = b.dump();
    body.pop();
    body += ",\"messages\":[";
    if !c.claude { body += &obj! { "role" => "system", "content" => sys }.dump(); body.push(',') }
    for m in &msgs[..msgs.len().saturating_sub(1)] { body += &m.dump(); body.push(',') }
    body += &last.dump();
    body += "]}";
    let abort = net::Abort::default();
    let over = AtomicBool::new(false);
    std::thread::scope(|s| {
        let w = s.spawn(|| while !over.load(SeqCst) { if stop.load(SeqCst) { abort.cancel(); return } std::thread::park_timeout(Duration::from_millis(60)) });
        let r = stream(c, path, &h, body.as_bytes(), &abort, stop, say);
        over.store(true, SeqCst);
        w.thread().unpark();
        r
    })
}
fn stream(c: &Conf, path: &str, h: &[(&str, String)], body: &[u8], abort: &net::Abort, stop: &AtomicBool, say: &mut dyn FnMut(&str)) -> Result<Got, String> {
    let mut g = Got::default();
    let mut n = 0;
    let mut r = loop {
        let r = net::send("POST", &c.at(path), h, body, 300_000, abort);
        if stop.load(SeqCst) { g.stopped = true; return Ok(g) }
        n += 1;
        let wait = match r {
            Ok(r) if r.status < 300 => break r,
            // Máy chủ bận thì thử lại, tối đa ba lần.
            Ok(mut r) => { let e = c.fail(r.status, &r.text(64 << 10)); if n > 3 || !matches!(r.status, 408 | 429 | 500..=599) { return Err(e) } r.header("retry-after").parse().unwrap_or(1u64 << n) }
            Err(e) => { if n > 2 { return Err(e) } n as u64 }
        };
        if wait > 60 { return Err("Máy chủ báo hết lượt, hãy thử lại sau ít phút".into()) }
        let end = Instant::now() + Duration::from_secs(wait);
        while Instant::now() < end { if stop.load(SeqCst) { g.stopped = true; return Ok(g) } std::thread::sleep(Duration::from_millis(50)) }
    };
    let (mut l, mut part, mut end) = (Vec::<V>::new(), Vec::<String>::new(), false);
    loop {
        let line = match r.line() { Ok(Some(l)) => l, Ok(None) => break, Err(_) if stop.load(SeqCst) => break, Err(_) if end => break, Err(e) => return Err(e) };
        let Some(d) = line.strip_prefix("data:").map(str::trim) else { continue };
        if d == "[DONE]" { end = true; break }
        let Some(v) = parse(d) else { continue };
        if v.has("error") && !v.get("error").is_null() { return Err(c.fail(r.status, d)) }
        if c.claude {
            let i = v.i("index") as usize;
            let u = if v.s("type") == "message_start" { v.at("message.usage") } else { v.get("usage") };
            if u.has("input_tokens") { g.input = u.i("input_tokens") + u.i("cache_read_input_tokens") + u.i("cache_creation_input_tokens") }
            if u.has("output_tokens") { g.output = u.i("output_tokens") }
            match v.s("type") {
                "content_block_start" => { if i > 1000 { return Err("Trả lời sai dạng".into()) } while l.len() <= i { l.push(V::Null); part.push(String::new()) } l[i] = v.get("content_block").clone(); let t = l[i].s("text").to_string(); if !t.is_empty() { g.text += &t; say(&t) } }
                "content_block_delta" if i < l.len() => { let d = v.get("delta"); match d.s("type") {
                    "text_delta" => { grow(&mut l[i], "text", d.s("text")); g.text += d.s("text"); say(d.s("text")) }
                    "input_json_delta" => part[i] += d.s("partial_json"),
                    "thinking_delta" => grow(&mut l[i], "thinking", d.s("thinking")),
                    "signature_delta" => grow(&mut l[i], "signature", d.s("signature")),
                    _ => {}
                } }
                "message_delta" => if !v.at("delta.stop_reason").str().is_empty() { g.why = v.at("delta.stop_reason").str().into() },
                "message_stop" => { end = true; break }
                _ => {}
            }
        } else {
            if v.has("usage") && !v.get("usage").is_null() { g.input = v.at("usage.prompt_tokens").num().unwrap_or(0.0) as i64; g.output = v.at("usage.completion_tokens").num().unwrap_or(0.0) as i64 }
            let Some(x) = v.get("choices").list().first() else { continue };
            let t = x.at("delta.content").str();
            if !t.is_empty() { g.text += t; say(t) }
            for k in x.at("delta.tool_calls").list() {
                // Có máy chủ không gửi số thứ tự hoặc mã.
                let i = k.n("index").map_or_else(|| if k.s("id").is_empty() { l.len().saturating_sub(1) } else { l.len() }, |i| i as usize);
                if i > 1000 { return Err("Trả lời sai dạng".into()) }
                while l.len() <= i { l.push(obj! { "id" => format!("call_{}", hex(&random::<8>())), "name" => "" }); part.push(String::new()) }
                if !k.s("id").is_empty() { l[i].set("id", k.s("id")); }
                grow(&mut l[i], "name", k.at("function.name").str());
                part[i] += k.at("function.arguments").str();
            }
            if !x.s("finish_reason").is_empty() { g.why = x.s("finish_reason").into(); end = true }
        }
    }
    if stop.load(SeqCst) { g.stopped = true; return Ok(g) }
    if !end { return Err("Kết nối bị ngắt giữa chừng".into()) }
    match &*g.why { "refusal" | "content_filter" => return Err("Model từ chối trả lời câu này".into()), "model_context_window_exceeded" => return Err("API 400: context window exceeded".into()), _ => {} }
    let input = |s: &str| if s.trim().is_empty() { Some(obj! {}) } else { parse(s).filter(|v| matches!(v, V::Obj(_))) };
    // Bị cắt vì quá dài thì lời gọi công cụ có thể thiếu một nửa: bỏ đi.
    let whole = !matches!(&*g.why, "max_tokens" | "length");
    if c.claude {
        // Model dự phòng nói tiếp: suy nghĩ và lời gọi của model trước không gửi lại được, còn khối đánh dấu phải giữ đúng chỗ.
        let turn = l.iter().rposition(|x| x.s("type") == "fallback");
        let mut o = vec![];
        for (i, mut x) in l.into_iter().enumerate() {
            if turn.is_some_and(|t| i < t) && x.s("type") != "text" && x.s("type") != "fallback" { continue }
            match x.s("type") {
                "tool_use" => { if !whole { continue } let a = if part[i].is_empty() && !x.get("input").pairs().is_empty() { Some(x.get("input").clone()) } else { input(&part[i]) }; x.set("input", a.clone().unwrap_or_else(|| obj! {})); g.calls.push((x.s("id").into(), x.s("name").into(), a)) }
                "text" if x.s("text").is_empty() => continue,
                "" => continue,
                _ => {}
            }
            o.push(x);
        }
        g.msg = obj! { "role" => "assistant", "content" => o };
    } else {
        g.msg = obj! { "role" => "assistant", "content" => &g.text };
        if whole { for (x, p) in l.iter().zip(&part) { g.calls.push((x.s("id").into(), x.s("name").into(), input(p))) } }
        if !g.calls.is_empty() { g.msg.set("tool_calls", g.calls.iter().map(|x| obj! { "id" => &x.0, "type" => "function", "function" => obj! { "name" => &x.1, "arguments" => x.2.clone().unwrap_or_else(|| obj! {}).dump() } }).collect::<Vec<_>>()); }
    }
    if g.calls.is_empty() && g.text.trim().is_empty() { return Err(if whole { "Model trả về câu trống" } else { "Câu trả lời dài quá mức cho phép (max_tokens)" }.into()) }
    Ok(g)
}
/// Hỏi một câu ngoài lề, không công cụ.
pub fn once(w: &Want, model: &str, sys: &str, q: &str) -> Result<String, String> {
    let c = conf(if model.is_empty() { &w.model } else { model })?;
    let m = if c.claude { obj! { "role" => "user", "content" => arr![obj! { "type" => "text", "text" => q }] } } else { obj! { "role" => "user", "content" => q } };
    ask(&c, sys, &[], &[m], effort(w), &AtomicBool::new(false), &mut |_| {}).map(|g| g.text.trim().to_string())
}

/// Công cụ ngoài nói chuyện bằng MCP qua stdio.
struct Mcp { name: String, tools: Vec<V>, io: Mutex<(ChildStdin, Receiver<V>, i64)>, _ch: Child, _job: Job }
impl Mcp {
    fn open(name: &str, v: &V) -> Result<Mcp, String> {
        if v.s("command").is_empty() { return Err("chế độ API mới dùng được công cụ chạy bằng lệnh".into()) }
        let mut c = quiet(&which(v.s("command")).ok_or("không thấy lệnh")?);
        c.args(v.get("args").list().iter().map(|a| a.str())).envs(v.get("env").pairs().iter().map(|(k, v)| (k, v.str()))).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut ch = c.spawn().map_err(|e| e.to_string())?;
        let job = Job::new();
        job.add(&ch);
        let mut m = Mcp { name: name.into(), tools: vec![], io: Mutex::new((ch.stdin.take().unwrap(), lines(&mut ch), 0)), _ch: ch, _job: job };
        m.call("initialize", obj! { "protocolVersion" => "2025-06-18", "capabilities" => obj! {}, "clientInfo" => obj! { "name" => "hermes", "version" => env!("CARGO_PKG_VERSION") } }, 20, &|| false)?;
        let _ = writeln!(m.io.lock().unwrap().0, "{}", obj! { "jsonrpc" => "2.0", "method" => "notifications/initialized" }.dump());
        m.tools = m.call("tools/list", obj! {}, 20, &|| false)?.get("tools").list().iter().map(|t| obj! { "name" => format!("mcp__{name}__{}", t.s("name")), "description" => t.s("description"), "inputSchema" => t.get("inputSchema") }).collect();
        Ok(m)
    }
    fn call(&self, method: &str, p: V, secs: u64, stop: &dyn Fn() -> bool) -> Result<V, String> {
        let mut io = self.io.lock().unwrap_or_else(|e| e.into_inner());
        io.2 += 1;
        let id = io.2;
        writeln!(io.0, "{}", obj! { "jsonrpc" => "2.0", "id" => id, "method" => method, "params" => p }.dump()).and_then(|_| io.0.flush()).map_err(|_| "The tool server closed")?;
        let end = Instant::now() + Duration::from_secs(secs);
        loop {
            if stop() || Instant::now() > end { return Err(if stop() { "Stopped by the person" } else { "Timed out" }.into()) }
            match io.1.recv_timeout(Duration::from_millis(60)) {
                Ok(v) if v.i("id") == id && !v.has("method") => return if v.has("error") { Err(v.at("error.message").str().into()) } else { Ok(v.get("result").clone()) },
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Err("The tool server closed".into()),
                _ => {}
            }
        }
    }
}

/// Cuộc chat đang mở. Lời dặn, danh sách công cụ và các tin cũ không đổi giữa chừng, chỉ nối thêm: nhớ đệm và phần suy nghĩ của model mới còn dùng được.
pub struct Api { pub key: String, b: Box_, head: V, msgs: Vec<V>, mcp: Vec<Mcp>, file: PathBuf }
impl Drop for Api { fn drop(&mut self) { self.b.quit(); crate::browser::quit() } }
impl Api {
    pub fn open(s: &Session, w: &Want, sys: &str, servers: &V, key: String) -> Result<Api, String> {
        let c = conf(&w.model)?;
        let mcp: Vec<Mcp> = std::thread::scope(|t| servers.pairs().iter().map(|(k, v)| t.spawn(move || Mcp::open(k, v).map_err(|e| eprintln!("{k}: {e}")))).collect::<Vec<_>>().into_iter().filter_map(|h| h.join().ok()?.ok()).collect());
        let mut defs = tools::defs();
        for m in &mcp { defs.extend(m.tools.iter().cloned()) }
        let file = home().join("sessions").join(format!("{}.api", s.id));
        let mut a = Api { key, b: Box_::new(s.id.clone(), w.cwd.clone(), w.level.clone()), head: obj! { "claude" => c.claude, "system" => sys, "tools" => defs, "cwd" => w.cwd.display().to_string() }, msgs: vec![], mcp, file };
        if s.meta.at("engine.p").str() == "api" {
            let t = read(a.file.clone());
            let mut l = t.lines().filter_map(parse);
            let h = l.next().unwrap_or_default();
            // Đổi máy chủ hoặc bộ công cụ: phần cũ không dùng tiếp được, kể lại từ bản lưu.
            if h.get("tools") != a.head.get("tools") || h.get("claude") != a.head.get("claude") { return Err("No conversation found".into()) }
            a.msgs = l.collect();
            a.head = h;
        } else { put(a.file.clone(), &(a.head.dump() + "\n"))? }
        Ok(a)
    }
    fn add(&mut self, m: V) {
        if let Ok(mut f) = fs::OpenOptions::new().append(true).open(&self.file) { let _ = f.write_all((m.dump() + "\n").as_bytes()); }
        self.msgs.push(m);
    }
    fn note(&mut self, claude: bool, t: &str) { let m = if claude { obj! { "role" => "assistant", "content" => arr![obj! { "type" => "text", "text" => t }] } } else { obj! { "role" => "assistant", "content" => t } }; self.add(m) }
    pub fn turn(&mut self, s: &mut Session, w: &Want, text: &str, images: &[(String, &'static str)], grants: &mut HashSet<String>, stop: &AtomicBool, ui: &mut dyn Ui) -> Result<Reply, String> {
        let c = conf(&w.model)?;
        let cwd = w.cwd.display().to_string();
        let text = if self.msgs.is_empty() || self.head.s("cwd") == cwd { text.to_string() } else { format!("[Working folder now: {cwd}]\n{text}") };
        let mut b: Vec<V> = images.iter().map(|(d, m)| picture(c.claude, d, m)).collect();
        b.push(obj! { "type" => "text", "text" => text });
        self.add(obj! { "role" => "user", "content" => b });
        s.meta.set("engine", obj! { "p" => "api" });
        let mut r = Reply::default();
        let halt = || stop.load(SeqCst);
        for _ in 0..config().i("max_rounds").max(1) {
            let mut gap = !r.text.is_empty();
            let g = ask(&c, self.head.s("system"), self.head.get("tools").list(), &self.msgs, effort(w), stop, &mut |t| { if gap { gap = false; r.text += "\n\n"; ui.delta("\n\n") } r.text += t; ui.delta(t) });
            let g = match g { Ok(g) => g, Err(e) => { if e.starts_with("API 400") || e.starts_with("API 413") { s.meta.del("engine"); } return Err(e) } };
            if g.stopped { if !g.text.trim().is_empty() { self.note(c.claude, g.text.trim_end()) } r.stopped = true; return Ok(r) }
            r.input += g.input;
            r.output += g.output;
            s.meta.set("size", g.input + g.output);
            self.add(g.msg);
            if g.calls.is_empty() { return Ok(r) }
            // Hỏi phép lần lượt, rồi chạy cùng lúc.
            let mut jobs = vec![];
            for (id, n, a) in g.calls {
                let bare = n.strip_prefix("mcp__hermes__").unwrap_or(&n).to_string();
                let a = a.ok_or("INVALID_JSON: the arguments were not a JSON object; send the call again".to_string());
                let d = a.as_ref().map(|a| tools::summary(&bare, a)).unwrap_or_default();
                ui.tool(&bare, &d);
                r.tools += 1;
                let known = self.head.get("tools").list().iter().any(|t| t.s("name") == bare);
                let a = if halt() { Err("Stopped by the person".into()) } else if !known { Err(format!("There is no tool named {bare}")) } else { a.and_then(|a| permit(&bare, &a, w, grants, ui)) };
                jobs.push((id, bare, d, a));
            }
            let (bx, mcp) = (&self.b, &self.mcp);
            let done: Vec<(String, Vec<V>, bool)> = std::thread::scope(|t| {
                let l: Vec<_> = jobs.into_iter().map(|(id, n, d, a)| { let name = n.clone(); (id, n, d, t.spawn(move || match a {
                    Err(e) => (vec![obj! { "type" => "text", "text" => e }], true),
                    Ok(a) => match mcp.iter().find_map(|m| Some((m, n_of(&name, &m.name)?))) {
                        Some((m, tool)) => match m.call("tools/call", obj! { "name" => tool, "arguments" => a }, 3600, &halt) { Ok(v) => (v.get("content").list().to_vec(), v.b("isError")), Err(e) => (vec![obj! { "type" => "text", "text" => e }], true) },
                        None => bx.call(&name, &a, &halt),
                    },
                })) }).collect();
                l.into_iter().map(|(id, n, d, h)| {
                    let (o, bad) = h.join().unwrap_or_else(|_| (vec![obj! { "type" => "text", "text" => "Internal error in the tool" }], true));
                    let t = words(&V::Arr(o.clone()));
                    ui.done(&n, !bad, &t);
                    s.push(obj! { "role" => "tool", "name" => n, "args" => d, "text" => clip(&t, 4000), "ok" => !bad });
                    (id, o, bad)
                }).collect()
            });
            if c.claude {
                self.add(obj! { "role" => "user", "content" => done.into_iter().map(|(id, o, bad)| {
                    let l: Vec<V> = o.iter().filter_map(|x| if x.s("type") == "image" { Some(picture(true, x.s("data"), x.s("mimeType"))) } else { Some(obj! { "type" => "text", "text" => Some(x.s("text")).filter(|t| !t.is_empty())? }) }).collect();
                    let v = obj! { "type" => "tool_result", "tool_use_id" => id, "is_error" => bad };
                    if l.is_empty() { v } else { v.with("content", l) }
                }).collect::<Vec<_>>() });
            } else {
                // Kiểu này không cho ảnh trong kết quả công cụ: gửi ảnh ở tin ngay sau.
                let mut pics = vec![];
                for (id, o, bad) in done {
                    for x in o.iter().filter(|x| x.s("type") == "image") { pics.push(picture(false, x.s("data"), x.s("mimeType"))) }
                    self.add(obj! { "role" => "tool", "tool_call_id" => id, "content" => format!("{}{}", if bad { "ERROR: " } else { "" }, words(&V::Arr(o))) });
                }
                if !pics.is_empty() { pics.push(obj! { "type" => "text", "text" => "[Pictures returned by the tools above]" }); self.add(obj! { "role" => "user", "content" => pics }) }
            }
            if halt() { r.stopped = true; return Ok(r) }
        }
        ui.notice("Đã dùng công cụ quá nhiều lần trong một lượt nên dừng lại.");
        self.note(c.claude, "[Stopped: too many tool rounds in one turn]");
        Ok(r)
    }
}
fn n_of<'a>(n: &'a str, server: &str) -> Option<&'a str> { n.strip_prefix("mcp__")?.strip_prefix(server)?.strip_prefix("__") }
fn picture(claude: bool, d: &str, m: &str) -> V {
    if claude { obj! { "type" => "image", "source" => obj! { "type" => "base64", "media_type" => m, "data" => d } } } else { obj! { "type" => "image_url", "image_url" => obj! { "url" => format!("data:{m};base64,{d}") } } }
}

/// `hermes api …`: người dùng tự nhập địa chỉ và khoá ở cửa sổ lệnh.
pub fn manage(what: &str) -> Result<String, String> {
    match what {
        "setup" => {
            let line = |q: &str| { print!("{q}"); let _ = std::io::stdout().flush(); let mut s = String::new(); let _ = std::io::stdin().read_line(&mut s); s.trim().to_string() };
            let l = [("Claude", "claude", "https://api.anthropic.com"), ("OpenAI", "openai", "https://api.openai.com"), ("OpenRouter", "openai", "https://openrouter.ai/api/v1"), ("Ollama trên máy này", "openai", "http://127.0.0.1:11434"), ("LM Studio trên máy này", "openai", "http://127.0.0.1:1234")];
            for (i, x) in l.iter().enumerate() { println!("{}. {}", i + 1, x.0) }
            println!("6. Máy chủ khác");
            let n = line("Chọn số: ").parse::<usize>().ok().filter(|n| (1..=6).contains(n)).ok_or("Hãy chọn 1 tới 6")?;
            let (kind, u) = if n < 6 { (l[n - 1].1, l[n - 1].2.to_string()) } else { let u = line("Địa chỉ (https://…): "); (if line("Kiểu: 1 giống OpenAI, 2 giống Claude: ") == "2" { "claude" } else { "openai" }, u) };
            let key = hidden("Khoá API (không hiện khi gõ, không cần thì Enter): ");
            if !key.bytes().all(|b| b.is_ascii_graphic()) { return Err("Khoá có chữ lạ, hãy chép lại".into()) }
            let u = base(&u, &key)?;
            let c = Conf { claude: kind == "claude", url: u.clone(), key: key.clone(), model: String::new() };
            let mut r = net::send("GET", &c.at("models"), &c.head(), b"", 20_000, &net::Abort::default())?;
            let t = r.text(4 << 20);
            if matches!(r.status, 401 | 403) { return Err(c.fail(r.status, &t)) }
            let names: Vec<String> = parse(&t).unwrap_or_default().get("data").list().iter().map(|m| m.s("id").to_string()).collect();
            if !names.is_empty() { println!("Có {} model: {}{}", names.len(), names.iter().take(30).cloned().collect::<Vec<_>>().join(", "), if names.len() > 30 { ", …" } else { "" }) }
            let d = if kind == "claude" { "claude-opus-5-6".to_string() } else { names.first().cloned().unwrap_or_default() };
            let m = line(&format!("Model [{d}]: "));
            let m = if m.is_empty() { d } else { m };
            if m.is_empty() { return Err("Cần tên model".into()) }
            set("api", Some(obj! { "kind" => kind, "url" => u, "key" => if key.is_empty() { String::new() } else { seal(&key, false).ok_or("Không mã hoá được khoá")? }, "model" => &m }))?;
            set("provider", Some("api".into()))?;
            set("model", Some("".into()))?;
            Ok(format!("Xong. Hermes chạy bằng API, model {m}.\nThử: hermes -z \"chào\" · Về lại Claude Code: hermes provider claude"))
        }
        "forget" => { set("api", None)?; if config().s("provider") == "api" { set("provider", None)? } Ok("Đã xoá địa chỉ và khoá.".into()) }
        _ => { let c = config(); let a = c.get("api"); Ok(if a.s("url").is_empty() { "Chưa đặt. Gõ: hermes api setup".into() } else { format!("{} · {} · khoá {}\nĐang dùng: {}\nĐặt lại: hermes api setup · Xoá: hermes api forget", a.s("url"), a.s("model"), if a.s("key").is_empty() { "không có" } else { "đã lưu, mã hoá" }, c.s("provider")) }) }
    }
}

#[cfg(test)]
mod tests { use super::*;
    use std::{io::{BufRead, BufReader, Read}, net::TcpListener};
    /// Máy chủ giả: trả lần lượt các câu soạn sẵn, giữ lại những gì được gửi tới.
    fn fake(l: Vec<(u32, String)>) -> (String, std::thread::JoinHandle<Vec<(String, V)>>) {
        let s = TcpListener::bind("127.0.0.1:0").unwrap();
        let u = format!("http://{}", s.local_addr().unwrap());
        (u, std::thread::spawn(move || l.into_iter().map(|(st, body)| {
            let (mut c, _) = s.accept().unwrap();
            let mut r = BufReader::new(c.try_clone().unwrap());
            let (mut h, mut n) = (String::new(), 0);
            loop { let mut x = String::new(); r.read_line(&mut x).unwrap(); if let Some(v) = x.to_lowercase().strip_prefix("content-length:") { n = v.trim().parse().unwrap() } if x == "\r\n" { break } h += &x }
            let mut b = vec![0; n];
            r.read_exact(&mut b).unwrap();
            write!(c, "HTTP/1.1 {st} X\r\nContent-Type: text/event-stream\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
            (h, parse(&String::from_utf8_lossy(&b)).unwrap_or_default())
        }).collect()))
    }
    fn sse(l: &[V]) -> String { l.iter().map(|v| format!("event: x\ndata: {}\n\n", v.dump())).collect() }
    fn want() -> Want { Want { provider: "api".into(), model: String::new(), reasoning: "low".into(), level: "smart".into(), cwd: std::env::temp_dir(), source: "test".into() } }
    #[derive(Default)] struct U(String, Vec<String>);
    impl Ui for U { fn delta(&mut self, s: &str) { self.0 += s } fn done(&mut self, n: &str, ok: bool, o: &str) { self.1.push(format!("{n} {ok} {o}")) } }
    // Một bài cho cả hai kiểu vì chúng dùng chung tệp cấu hình.
    #[test] fn both_kinds() {
        crate::store::tests::data();
        // Tắt công cụ của bảng việc để bài thử khác không làm danh sách đổi giữa chừng.
        set("disabled_tools", Some(V::from(crate::kanban::TOOLS.iter().map(|t| V::from(*t)).collect::<Vec<_>>()))).unwrap();
        let block = |i: usize, b: V, d: V| vec![obj! { "type" => "content_block_start", "index" => i, "content_block" => b }, obj! { "type" => "content_block_delta", "index" => i, "delta" => d }, obj! { "type" => "content_block_stop", "index" => i }];
        let mut one = vec![obj! { "type" => "message_start", "message" => obj! { "usage" => obj! { "input_tokens" => 10, "cache_read_input_tokens" => 5 } } }];
        one.extend(block(0, obj! { "type" => "thinking", "thinking" => "", "signature" => "" }, obj! { "type" => "signature_delta", "signature" => "ký" }));
        one.extend(block(1, obj! { "type" => "tool_use", "id" => "t1", "name" => "todo_list", "input" => obj! {} }, obj! { "type" => "input_json_delta", "partial_json" => "{\"todos\":[{\"id\":\"1\",\"content\":\"việc\",\"status\":\"pending\"}]}" }));
        one.extend(block(2, obj! { "type" => "tool_use", "id" => "t2", "name" => "terminal", "input" => obj! {} }, obj! { "type" => "input_json_delta", "partial_json" => "{\"command\":\"Remove-Item x\"}" }));
        one.extend([obj! { "type" => "message_delta", "delta" => obj! { "stop_reason" => "tool_use" }, "usage" => obj! { "output_tokens" => 7 } }, obj! { "type" => "message_stop" }]);
        let mut two = block(0, obj! { "type" => "text", "text" => "" }, obj! { "type" => "text_delta", "text" => "Xong ạ" });
        two.extend([obj! { "type" => "message_delta", "delta" => obj! { "stop_reason" => "end_turn" }, "usage" => obj! { "output_tokens" => 3 } }, obj! { "type" => "message_stop" }]);
        let (u, h) = fake(vec![(529, "{}".into()), (200, sse(&one)), (200, sse(&two)), (200, sse(&two))]);
        set("api", Some(obj! { "kind" => "claude", "url" => base(&u, "k").unwrap(), "key" => seal("bi-mat", false).unwrap(), "model" => "claude-opus-5-6" })).unwrap();
        let (mut s, w, stop, mut ui, mut g) = (Session::new("test"), want(), AtomicBool::new(false), U::default(), HashSet::new());
        let mut a = Api::open(&s, &w, "dặn", &obj! {}, String::new()).unwrap();
        let r = a.turn(&mut s, &w, "chào", &[], &mut g, &stop, &mut ui).unwrap();
        assert!(ui.0 == "Xong ạ" && r.tools == 2 && r.output == 10 && r.input == 15, "{}", ui.0);
        assert!(ui.1[0].contains("todo_list true [ ] 1. việc") && ui.1[1].contains("terminal false"), "{:?}", ui.1);
        drop(a);
        // Mở lại từ tệp: phần đã gửi phải y nguyên, chỉ nối thêm.
        let mut a = Api::open(&s, &w, "dặn khác", &obj! {}, String::new()).unwrap();
        a.turn(&mut s, &w, "nữa", &[], &mut g, &stop, &mut ui).unwrap();
        drop(a);
        let q = h.join().unwrap();
        assert!(q[1].0.contains("/v1/messages") && q[1].0.contains("claude") == false && q[1].1.at("output_config.effort").str() == "low" && !q[1].1.has("fallbacks"));
        let clean = |v: &V| { let mut m = v.get("messages").clone(); for x in m.list_mut() { for b in x.sub("content").list_mut() { b.del("cache_control"); } } m };
        let (m2, m3) = (clean(&q[2].1), clean(&q[3].1));
        assert!(m2.list().len() == 3 && m2.list()[1].get("content").list()[0].s("signature") == "ký" && m2.list()[2].get("content").list()[1].b("is_error"));
        assert!(m3.list()[..3] == m2.list()[..] && m3.list().len() == 5 && q[3].1.get("system") == q[2].1.get("system") && q[3].1.get("tools") == q[2].1.get("tools"));
        assert!(!config().dump().contains("bi-mat"));

        let d = |v: V| obj! { "choices" => arr![v] };
        let one = [d(obj! { "delta" => obj! { "content" => "Đợi" } }), d(obj! { "delta" => obj! { "tool_calls" => arr![obj! { "index" => 0, "id" => "c1", "function" => obj! { "name" => "todo_list", "arguments" => "{\"mer" } }] } }), d(obj! { "delta" => obj! { "tool_calls" => arr![obj! { "index" => 0, "function" => obj! { "arguments" => "ge\":true}" } }] }, "finish_reason" => "tool_calls" }), obj! { "choices" => arr![], "usage" => obj! { "prompt_tokens" => 9, "completion_tokens" => 2 } }];
        let two = [d(obj! { "delta" => obj! { "content" => "Đây" }, "finish_reason" => "stop" })];
        let (u, h) = fake(vec![(200, sse(&one) + "data: [DONE]\n\n"), (200, sse(&two) + "data: [DONE]\n\n"), (401, "{\"error\":{\"message\":\"sai khoá bi-mat\"}}".into())]);
        set("api", Some(obj! { "kind" => "openai", "url" => base(&u, "").unwrap(), "key" => seal("bi-mat", false).unwrap(), "model" => "m" })).unwrap();
        assert!(Api::open(&s, &w, "", &obj! {}, String::new()).is_err_and(|e| e.contains("No conversation")));
        let (mut s, mut ui) = (Session::new("test"), U::default());
        let w = Want { model: "opus".into(), ..want() };
        let mut a = Api::open(&s, &w, "dặn", &obj! {}, String::new()).unwrap();
        a.turn(&mut s, &w, "chào", &[("AAAA".into(), "image/png")], &mut g, &stop, &mut ui).unwrap();
        assert_eq!(ui.0, "Đợi\n\nĐây");
        assert!(once(&w, "", "x", "y").is_err_and(|e| e.contains("401") && !e.contains("bi-mat")));
        let q = h.join().unwrap();
        assert!(q[0].0.contains("/v1/chat/completions") && q[0].1.s("model") == "m" && q[0].1.get("messages").list()[0].s("role") == "system");
        let m = q[1].1.get("messages").list();
        assert!(m[2].get("tool_calls").list()[0].at("function.arguments").str() == "{\"merge\":true}" && m[3].s("tool_call_id") == "c1");
        set("api", None).unwrap();
    }
    #[test] fn addresses() {
        assert_eq!(base("https://a.b/", "k").unwrap(), "https://a.b/v1");
        assert_eq!(base("https://a.b/api/v1/chat/completions", "k").unwrap(), "https://a.b/api/v1");
        assert!(base("http://a.b", "k").is_err() && base("http://8.8.8.8", "k").is_err() && base("http://192.168.1.5:11434", "k").is_ok() && base("http://a.b", "").is_ok() && base("a.b", "").is_err());
    }
}
