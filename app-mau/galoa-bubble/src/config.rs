//! Những gì chọn trong cài đặt, lưu ở `%APPDATA%\galoa-bubble\config.json`. Khoá lạ trong tệp được giữ nguyên.
use crate::json::{parse, V};
use std::path::PathBuf;

#[derive(Clone, Default)]
pub struct Config {
    raw: V,
    /// "hermes" (mặc định), "claude" hoặc "codex".
    pub cli: String,
    /// Rỗng là model mặc định của CLI.
    pub model: String,
    pub look: String,
    /// Tên giọng đọc của live chat.
    pub voice: String,
    /// Plugin làm ảnh và live chat; bật lần đầu thì mới tải về.
    pub poster: bool,
    pub live: bool,
}
pub fn dir() -> PathBuf { PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("galoa-bubble") }

impl Config {
    pub fn load() -> Config { Config::from(std::fs::read_to_string(dir().join("config.json")).ok().and_then(|s| parse(&s)).unwrap_or_default()) }
    fn from(raw: V) -> Config {
        let s = |k: &str| raw.s(k).trim().trim_matches('"').to_string();
        let on = |k: &str| raw.b(k);
        Config {
            // Tệp cũ ghi "claude" vì đó từng là mặc định, không phải do người dùng chọn.
            cli: match raw.s("cli") { "codex" => "codex", "claude" if raw.b("hermes") => "claude", _ => "hermes" }.into(), model: s("model"), look: if raw.s("look").is_empty() { "aurora".into() } else { s("look") },
            voice: s("voice"), poster: on("poster"), live: on("live"), raw,
        }
    }
    fn json(&self) -> V {
        let mut v = self.raw.clone();
        v.set("hermes", true).set("cli", &self.cli).set("model", &self.model).set("look", &self.look).set("voice", &self.voice).set("poster", self.poster).set("live", self.live);
        v
    }
    pub fn save(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(dir())?;
        let (p, t) = (dir().join("config.json"), dir().join("config.tmp"));
        std::fs::write(&t, self.json().dump())?;
        std::fs::rename(t, p)
    }
}
/// Lời dặn gửi cho model.
pub const TELL: &str = "Answer briefly in the language of the message.";
/// Model dùng khi chưa chọn gì; `haiku` của Claude Code là Haiku 5.5.
pub const MODEL: &str = "haiku";
/// Các model chọn được. Codex tự ghi danh sách của nó ra tệp.
pub fn models(cli: &str) -> Vec<String> {
    let mut o = vec![];
    if cli != "codex" { o.extend(["haiku", "sonnet", "opus", "fable"].map(String::from)); return o }
    let home = std::env::var_os("CODEX_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(".codex"));
    if let Some(v) = std::fs::read_to_string(home.join("models_cache.json")).ok().and_then(|s| parse(&s)) { o.extend(v.get("models").list().iter().filter(|m| m.s("visibility") == "list").map(|m| m.s("slug").to_string()).take(6)) }
    o
}

#[cfg(test)]
mod tests { use super::*;
    #[test] fn old_file_keeps_working() {
        let c = Config::from(parse(r#"{"cli":"claude","model":"sonnet","look":"ember","prompt":"hi","prompt_file":"","plugins":"C:\\a; \"C:\\b\"","la":[1]}"#).unwrap());
        assert!(c.cli == "hermes" && c.model == "sonnet" && c.look == "ember" && !c.poster && !c.live);
        let back = Config::from(c.json());
        assert_eq!((back.json().dump(), (back.raw.get("la").list().len(), back.raw.s("prompt"))), (c.json().dump(), (1, "hi")));
    }
}
