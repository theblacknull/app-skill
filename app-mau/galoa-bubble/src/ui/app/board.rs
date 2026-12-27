//! Bảng ảnh cạnh khung chat: bấm chọn chữ hay hình trong ảnh, kéo để dời, kéo góc để đổi cỡ, đổi chữ, đổi màu, xoá, hoàn tác.
//! Cột trái là các việc dùng nhanh; chuột phải vào ảnh để lưu về máy.
//! Mỗi thay đổi ghi thẳng vào tệp ảnh, nên lần sau Claude sửa tiếp trên bản mới nhất.
use super::*;
use crate::{engine::photo::{home, tidy, Craft, Pic}, json::V, obj};
use std::sync::mpsc::Sender;

pub const WIDE: f32 = 528.0;
/// Cột công cụ bên trái.
const RAIL: f32 = 48.0;
const TOOLS: f32 = 9.0 * 38.0 + 9.0;
const COLORS: [u32; 9] = [0xffffff, 0x1a1a2e, 0xe5322d, 0xff8a32, 0xffd400, 0x2fa84f, 0x2563eb, 0x7c3aed, 0xff5fa2];

enum Do { Open(String), Run(&'static str, V), Undo, Text, Say(i64, String), Twin(i64), Pic(String), Save(String) }
/// Việc vừa làm: có đổi ảnh không, lớp mới cần chọn, lời báo.
#[derive(Default)] struct Did { changed: bool, made: Option<i64>, said: &'static str }
/// Một lớp chọn được. `r` là trái, trên, phải, dưới theo điểm của ảnh gốc.
#[derive(Clone)]
struct Layer { id: i64, text: Option<String>, icon: bool, shape: bool, r: [f32; 4] }
struct View { pic: Pic, w: f32, h: f32, layers: Vec<Layer>, undo: bool, made: Option<i64>, said: &'static str }
/// Đang kéo: chỗ bắt đầu, chỗ hiện tại, và có phải kéo góc để đổi cỡ không.
#[derive(Clone, Copy)]
struct Pull { from: (f32, f32), to: (f32, f32), size: bool }
pub struct Board { pub file: String, tx: Sender<Do>, rx: Receiver<Result<View, String>>, view: Option<View>, error: String, said: &'static str, pick: Option<i64>, pull: Option<Pull>, area: R, fresh: bool, pub hide: bool }

/// Chữ hay hình chọn được, lớp trên cùng đứng đầu; nền phủ gần kín ảnh thì bỏ qua.
fn layers(doc: &V) -> Vec<Layer> {
    let n = |v: &V| if let V::Num(n) = v { *n as f32 } else { 0.0 };
    let all = n(doc.get("width")) * n(doc.get("height"));
    doc.get("layers").list().iter().filter(|l| l.b("visible")).filter_map(|l| {
        let b: Vec<f32> = l.get("bounds").list().iter().map(n).collect();
        if b.len() != 4 || b[2] * b[3] > all * 0.85 { return None }
        let icon = l.at("text.font").str() == "Segoe UI Emoji";
        Some(Layer { id: n(l.get("id")) as i64, icon, text: (l.s("kind") == "Type" && !icon).then(|| l.at("text.text").str().replace('\r', "\n")), shape: l.s("kind") == "Shape", r: [b[0], b[1], b[0] + b[2], b[1] + b[3]] })
    }).collect()
}
fn look(c: &mut Craft) -> Result<View, String> {
    let doc = c.call("doc.inspect", obj! {})?;
    let n = |k: &str| if let V::Num(n) = doc.get(k) { *n as f32 } else { 1.0 };
    Ok(View { pic: c.picture()?.shrink(1000), w: n("width"), h: n("height"), layers: layers(&doc), undo: doc.b("canUndo"), made: None, said: "" })
}
fn made(v: &V) -> Did { Did { changed: true, made: if let V::Num(n) = v.get("layer") { Some(*n as i64) } else { None }, said: "" } }
/// Chỗ trống cho một dòng cao `h` quanh chiều ngang [a, b]: gần giữa ảnh nhất mà không đè lên chữ hay hình đang có.
fn gap(l: &[Layer], a: f32, b: f32, h: f32, tall: f32) -> f32 {
    let mut o: Vec<f32> = (1..40).map(|i| tall * i as f32 / 40.0).filter(|y| y - h > 0.0 && y + h < tall).collect();
    o.sort_by(|x, y| (x - tall / 2.0).abs().total_cmp(&(y - tall / 2.0).abs()));
    o.iter().copied().find(|y| l.iter().all(|l| l.r[2] < a || l.r[0] > b || l.r[3] < y - h || l.r[1] > y + h)).unwrap_or(tall / 2.0)
}
/// Thêm dòng chữ mẫu vào chỗ trống gần giữa ảnh, trắng hoặc đen tuỳ nền.
fn add_text(c: &mut Craft) -> Result<Did, String> {
    let p = c.picture()?;
    let (w, h) = (p.w as f64, p.h as f64);
    let size = w.min(h) * 0.08;
    let y = gap(&layers(&c.call("doc.inspect", obj! {})?), (w / 2.0 - size * 2.1) as f32, (w / 2.0 + size * 2.1) as f32, size as f32 * 0.7, h as f32) as f64;
    let mid: Vec<u32> = ((y - size * 0.5).max(0.0) as u32..((y + size * 0.5) as u32).min(p.h)).step_by(5).flat_map(|y| (p.w / 4..p.w * 3 / 4).step_by(9).map(move |x| (x, y))).map(|(x, y)| p.px[(y * p.w + x) as usize]).collect();
    let light = mid.iter().map(|c| ((c >> 16 & 255) * 3 + (c >> 8 & 255) * 6 + (c & 255)) as u64).sum::<u64>() / mid.len().max(1) as u64 > 1400;
    let o = obj! { "text" => "Chữ mới", "x" => w / 2.0, "y" => y + size * 0.35, "size" => size, "font" => "Segoe UI", "weight" => 700, "align" => "center", "color" => if light { "#111111" } else { "#ffffff" } };
    c.call("engine.execute", obj! { "command" => "type.create", "params" => o }).map(|v| made(&v))
}
/// Đổi chữ của một lớp; dài quá thì thu lại và đẩy vào cho nằm trọn trong ảnh.
fn say(c: &mut Craft, id: i64, t: &str) -> Result<Did, String> {
    c.call("engine.execute", obj! { "command" => "type.edit", "params" => obj! { "layer" => id as f64, "text" => t } })?;
    let doc = c.call("doc.inspect", obj! {})?;
    if let (V::Num(w), Some(l)) = (doc.get("width"), layers(&doc).into_iter().find(|l| l.id == id)) {
        let (g, dx) = tuck(l.r[0], l.r[2], *w as f32);
        if g < 1.0 || dx != 0.0 { c.call("engine.execute", obj! { "command" => "edit.transform", "params" => obj! { "layer" => id as f64, "scaleX" => (g * 100.0) as f64, "scaleY" => (g * 100.0) as f64, "dx" => dx.round() as f64 } })?; }
    }
    Ok(Did { changed: true, said: "Đã lưu chữ", ..Did::default() })
}
/// Tỉ lệ thu quanh tâm và quãng dời ngang để đoạn [a, b] nằm trong khung rộng `w`, chừa lề 4%.
fn tuck(a: f32, b: f32, w: f32) -> (f32, f32) {
    let edge = w * 0.04;
    let g = ((w - edge * 2.0) / (b - a).max(1.0)).min(1.0);
    let (mid, half) = ((a + b) / 2.0, (b - a) / 2.0 * g);
    (g, (edge - (mid - half)).max(0.0) + (w - edge - (mid + half)).min(0.0))
}
/// Thêm ảnh có sẵn trên máy, thu vừa sáu phần mười khung. PhotoCraft chỉ đọc trong thư mục ảnh nên chép tạm vào đó.
fn add_pic(c: &mut Craft, f: &str) -> Result<Did, String> {
    let ext = std::path::Path::new(f).extension().unwrap_or_default().to_string_lossy().to_lowercase();
    let n = format!("~$them-{}.{ext}", std::process::id());
    std::fs::copy(f, home().join(&n)).map_err(|e| e.to_string())?;
    let r = c.call("doc.place", obj! { "path" => &n });
    let _ = std::fs::remove_file(home().join(&n));
    let r = r?;
    let n = |v: &V| if let V::Num(n) = v { *n } else { 0.0 };
    let doc = c.call("doc.inspect", obj! {})?;
    let b: Vec<f64> = r.get("bounds").list().iter().map(n).collect();
    if b.len() == 4 {
        let k = (n(doc.get("width")) * 0.6 / (b[2] - b[0]).max(1.0)).min(n(doc.get("height")) * 0.6 / (b[3] - b[1]).max(1.0));
        if k < 1.0 { c.call("engine.execute", obj! { "command" => "edit.transform", "params" => obj! { "layer" => r.get("layer"), "scaleX" => k * 100.0, "scaleY" => k * 100.0 } })?; }
    }
    Ok(made(&r))
}
/// Lưu một bản ra chỗ người dùng chọn: PNG, hoặc JPG nếu tên có đuôi đó.
fn save(c: &mut Craft, name: &str, to: &str) -> Result<Did, String> {
    let jpg = [".jpg", ".jpeg"].iter().any(|x| to.to_lowercase().ends_with(x));
    let n = if jpg { format!("~$luu-{}.jpg", std::process::id()) } else { format!("{name}.png") };
    if jpg { c.call("doc.save", obj! { "path" => &n })?; }
    let r = std::fs::copy(home().join(&n), to).map_err(|e| e.to_string());
    if jpg { let _ = std::fs::remove_file(home().join(&n)); }
    r.map(|_| Did { said: "Đã lưu ảnh", ..Did::default() })
}
impl Board {
    pub fn open(file: &str, wake: fn()) -> Board {
        let ((tx, jobs), (out, rx)) = (channel(), channel());
        std::thread::spawn(move || {
            let (mut craft, mut name): (Option<Craft>, String) = (None, String::new());
            loop {
                // Rảnh một phút rưỡi thì tắt PhotoCraft cho nhẹ máy; bấm tiếp thì mở lại bản đã lưu.
                let first = match jobs.recv_timeout(std::time::Duration::from_secs(90)) { Ok(j) => j, Err(std::sync::mpsc::RecvTimeoutError::Timeout) => { craft = None; continue } Err(_) => return };
                let mut step = |job: Do| -> Result<Did, String> {
                    if craft.is_none() { let mut c = Craft::start()?; if !name.is_empty() && !matches!(job, Do::Open(_)) { c.open(&format!("{name}.pcraft"))? } craft = Some(c) }
                    let c = craft.as_mut().unwrap();
                    match job {
                        Do::Open(f) => { name = tidy(&f); c.open(&format!("{name}.pcraft"))?; Ok(Did::default()) }
                        Do::Run(id, p) => c.call("engine.execute", obj! { "command" => id, "params" => p }).map(|_| Did { changed: true, ..Did::default() }),
                        Do::Undo => c.call("engine.execute", obj! { "command" => "edit.undo", "params" => obj! {} }).map(|_| Did { changed: true, ..Did::default() }),
                        Do::Text => add_text(c),
                        Do::Say(id, t) => say(c, id, &t),
                        Do::Twin(id) => c.call("engine.execute", obj! { "command" => "layer.duplicate", "params" => obj! { "layer" => id as f64 } }).and_then(|v| {
                            let d = made(&v);
                            // Đặt bản mới ngay dưới bản cũ, hết chỗ thì ở trên.
                            let doc = c.call("doc.inspect", obj! {})?;
                            if let Some(l) = layers(&doc).into_iter().find(|l| Some(l.id) == d.made) {
                                let (h, tall) = ((l.r[3] - l.r[1]) * 1.15, if let V::Num(n) = doc.get("height") { *n as f32 } else { 0.0 });
                                let dy = if l.r[3] + h < tall { h } else { -h };
                                c.call("engine.execute", obj! { "command" => "edit.transform", "params" => obj! { "layer" => l.id as f64, "dy" => dy.round() as f64 } })?;
                            }
                            Ok(d)
                        }),
                        Do::Pic(f) => add_pic(c, &f),
                        Do::Save(f) => save(c, &name, &f),
                    }
                };
                // Làm hết việc đang đợi rồi mới vẽ lại một lần.
                let (mut r, mut next) = (Ok(Did::default()), Some(first));
                while let Some(j) = next { r = match (r, step(j)) { (Err(e), _) | (_, Err(e)) => Err(e), (Ok(a), Ok(b)) => Ok(Did { changed: a.changed | b.changed, made: b.made.or(a.made), said: b.said }) }; next = jobs.try_recv().ok() }
                let r = r.and_then(|d| {
                    let c = craft.as_mut().ok_or("PhotoCraft stopped")?;
                    let mut v = look(c)?;
                    (v.made, v.said) = (d.made, d.said);
                    if d.changed {
                        for x in ["png", "pcraft"] { c.call("doc.save", obj! { "path" => format!("{name}.{x}") })?; }
                        // Bản trong kho mẫu của người dùng cũng theo bản mới sửa.
                        let kept = home().join("kho-mau").join(format!("{name}.png"));
                        if kept.is_file() { let _ = std::fs::copy(home().join(format!("{name}.png")), kept); }
                    }
                    Ok(v)
                });
                if out.send(r).is_err() { return }
                wake();
            }
        });
        let _ = tx.send(Do::Open(file.into()));
        Board { file: file.into(), tx, rx, view: None, error: String::new(), said: "", pick: None, pull: None, area: R::default(), fresh: false, hide: false }
    }
    /// Claude vừa sửa hoặc làm ảnh khác: nạp lại.
    /// Cùng một ảnh thì giữ chữ người dùng đang chọn; `typing` là đang gõ dở, chữ trong ô được giữ nguyên.
    pub fn reload(&mut self, file: &str, typing: bool) { if self.file != file { self.pick = None } self.fresh = self.pick.is_some() && !typing; self.file = file.into(); self.pull = None; self.hide = false; let _ = self.tx.send(Do::Open(file.into())); }
    /// Nhận ảnh vẽ lại. Trả về chữ của lớp vừa thêm, hoặc chữ sau khi hoàn tác, để đưa vào ô sửa.
    pub fn drain(&mut self) -> Option<String> {
        let mut new = None;
        let back = self.fresh && !matches!(self.view, None);
        let mut came = false;
        while let Ok(r) = self.rx.try_recv() { match r {
            Ok(v) => { self.error.clear(); self.said = v.said; if v.made.is_some() { self.pick = v.made; new = v.made } self.view = Some(v); came = true }
            Err(e) => self.error = e,
        } }
        if self.pick.is_some() && self.layer().is_none() { self.pick = None }
        if came { self.fresh = false }
        new.or((back && came).then_some(0)).and_then(|_| self.layer()).map(|l| l.text.clone().unwrap_or_default())
    }
    /// Lưu ra tệp `f`, hoặc thêm ảnh `f` vào.
    pub fn file_act(&mut self, save: bool, f: String) { let _ = self.tx.send(if save { Do::Save(f) } else { Do::Pic(f) }); }
    fn layer(&self) -> Option<&Layer> { self.view.as_ref()?.layers.iter().find(|l| Some(l.id) == self.pick) }
    fn run(&self, id: &'static str, p: V) { let _ = self.tx.send(Do::Run(id, p)); }
    /// Khung của một lớp trên màn hình, tính cả đoạn đang kéo.
    fn frame(&self, l: &Layer) -> R {
        let k = self.area.w() / self.view.as_ref().map_or(1.0, |v| v.w);
        let mut r = R { x: self.area.x + l.r[0] * k, y: self.area.y + l.r[1] * k, r: self.area.x + l.r[2] * k, b: self.area.y + l.r[3] * k };
        if let Some(p) = self.pull.filter(|_| Some(l.id) == self.pick) {
            if p.size { let g = grow(r, p); r = rc(r.x, r.y, r.w() * g, r.h() * g) } else { let (dx, dy) = (p.to.0 - p.from.0, p.to.1 - p.from.1); r = rc(r.x + dx, r.y + dy, r.w(), r.h()) }
        }
        r
    }
    fn press(&mut self, p: (f32, f32)) {
        self.said = "";
        let corner = self.layer().map(|l| self.frame(l)).is_some_and(|r| (p.0 - r.r).abs() < 12.0 && (p.1 - r.b).abs() < 12.0);
        if !corner { self.pick = self.view.as_ref().and_then(|v| v.layers.iter().find(|l| self.frame(l).pad(-3.0).has(p)).map(|l| l.id)) }
        self.pull = self.pick.map(|_| Pull { from: p, to: p, size: corner });
    }
    fn drop(&mut self) {
        let (Some(p), Some(l), Some(v)) = (self.pull, self.layer().cloned(), &self.view) else { self.pull = None; return };
        let k = self.area.w() / v.w;
        self.pull = None;
        let (dx, dy) = (p.to.0 - p.from.0, p.to.1 - p.from.1);
        if dx.abs().max(dy.abs()) < 3.0 { return }
        if p.size { let g = grow(self.frame(&l), p); self.scale(&l, g, true) } else { self.run("edit.transform", obj! { "layer" => l.id as f64, "dx" => (dx / k).round() as f64, "dy" => (dy / k).round() as f64 }); self.shift(l.id, [dx / k, dy / k, dx / k, dy / k]) }
    }
    /// Đổi cỡ quanh tâm, hoặc giữ nguyên góc trên trái khi kéo góc.
    fn scale(&mut self, l: &Layer, g: f32, corner: bool) {
        let (w, h) = ((l.r[2] - l.r[0]) * (g - 1.0), (l.r[3] - l.r[1]) * (g - 1.0));
        let (dx, dy) = if corner { (w / 2.0, h / 2.0) } else { (0.0, 0.0) };
        self.run("edit.transform", obj! { "layer" => l.id as f64, "scaleX" => (g * 100.0) as f64, "scaleY" => (g * 100.0) as f64, "dx" => dx as f64, "dy" => dy as f64 });
        self.shift(l.id, [dx - w / 2.0, dy - h / 2.0, dx + w / 2.0, dy + h / 2.0]);
    }
    /// Dời khung chọn ngay, không đợi ảnh vẽ lại.
    fn shift(&mut self, id: i64, d: [f32; 4]) { if let Some(l) = self.view.as_mut().and_then(|v| v.layers.iter_mut().find(|l| l.id == id)) { for i in 0..4 { l.r[i] += d[i] } } }
    fn size(&self, room: f32) -> (f32, f32) {
        let (w, h) = self.view.as_ref().map_or((4.0, 5.0), |v| (v.w, v.h));
        let k = ((WIDE - RAIL - PAD * 2.0) / w).min((room - 42.0 - 100.0 - PAD * 2.0).clamp(120.0, 640.0) / h);
        (w * k, h * k)
    }
}
/// Tỉ lệ phóng khi kéo góc dưới phải.
fn grow(r: R, p: Pull) -> f32 { (((p.to.0 - r.x) / (p.from.0 - r.x).max(1.0) + (p.to.1 - r.y) / (p.from.1 - r.y).max(1.0)) / 2.0).clamp(0.1, 8.0) }

impl App {
    /// Mở ảnh ở bảng bên cạnh, hoặc nạp lại nếu bảng đang mở.
    pub fn show(&mut self, file: &str) { match &mut self.board { Some(b) => b.reload(file, self.retype.is_some()), None => self.board = Some(Board::open(file, wake)) } }
    pub fn board_h(&mut self, room: f32) -> f32 { let h = self.board.as_ref().map_or(0.0, |b| b.size(room).1.max(TOOLS)); PAD * 2.0 + 42.0 + h + 10.0 + self.bar_h() }
    /// Thanh sửa dưới ảnh: thêm một hàng ô chữ khi đang chọn chữ.
    fn bar_h(&self) -> f32 { 36.0 + if self.words().is_some() { self.edits[1].height(1, 3) / self.s + 24.0 } else { 0.0 } }
    fn words(&self) -> Option<&String> { self.board.as_ref()?.layer()?.text.as_ref() }
    pub fn press(&mut self, p: (f32, f32)) {
        self.write();
        let Some(b) = &mut self.board else { return };
        let old = b.pick;
        b.press(p);
        if b.pick != old { let t = self.words().cloned().unwrap_or_default(); self.edits[1].set(&t) }
    }
    pub fn pull(&mut self, p: (f32, f32)) { if let Some(d) = self.board.as_mut().and_then(|b| b.pull.as_mut()) { d.to = p } }
    /// Thả chuột: chỉ bấm chứ không kéo vào chữ thì cho gõ luôn.
    pub fn drop(&mut self) { let Some(b) = &mut self.board else { return }; let still = b.pull.is_some_and(|p| (p.to.0 - p.from.0).abs().max((p.to.1 - p.from.1).abs()) < 3.0); b.drop(); self.aim = still && self.words().is_some() }
    /// Đưa con trỏ vào ô sửa chữ và chọn hết, gõ là thay. Gọi sau khi khung đã vẽ, lúc ô đã hiện.
    pub fn aim(&mut self) { if std::mem::take(&mut self.aim) && self.words().is_some() { self.edits[1].focus(); self.edits[1].all() } }
    /// Ghi chữ vừa sửa vào ảnh.
    pub fn write(&mut self) {
        self.retype = None;
        let t = self.edits[1].text();
        if t.trim().is_empty() || self.words().is_none_or(|w| *w == t) { return }
        let Some(b) = &mut self.board else { return };
        let Some(id) = b.pick else { return };
        let _ = b.tx.send(Do::Say(id, t.clone()));
        if let Some(l) = b.view.as_mut().and_then(|v| v.layers.iter_mut().find(|l| l.id == id)) { l.text = Some(t) }
    }
    pub fn board_act(&mut self, a: &Act) {
        if *a == Act::Outside { if let Some(b) = &self.board { os::open(&b.file) } return }
        if *a == Act::Shut { self.write(); self.board = None; return }
        if *a == Act::Hide { self.write(); if let Some(b) = &mut self.board { b.pick = None; b.hide = true } return }
        // Bấm dấu tích: ghi chữ, đóng ô sửa và báo đã lưu.
        if *a == Act::Write { self.write(); if let Some(b) = &mut self.board { b.pick = None; b.said = "Đã lưu chữ" } return }
        if *a == Act::Undo { self.retype = None; if let Some(b) = &mut self.board { b.fresh = true; let _ = b.tx.send(Do::Undo); } return }
        self.write();
        let Some(b) = &mut self.board else { return };
        if *a == Act::AddText { let _ = b.tx.send(Do::Text); return }
        let Some(l) = b.layer().cloned() else { return };
        let id = l.id as f64;
        match a {
            Act::Grow(up) => b.scale(&l, if *up { 1.1 } else { 1.0 / 1.1 }, false),
            Act::Paint(c) => { let c = format!("#{c:06x}"); if l.shape { b.run("shape.edit", obj! { "layer" => id, "fill" => c }) } else { b.run("type.setStyle", obj! { "layer" => id, "color" => c }) } }
            Act::Twin => { let _ = b.tx.send(Do::Twin(l.id)); }
            Act::Front => b.run("layer.arrange.bringToFront", obj! { "layer" => id }),
            Act::Erase => { b.pick = None; b.run("layer.delete", obj! { "layer" => id }) }
            _ => {}
        }
    }
    pub fn board_ui(&mut self, x: f32, y: f32, room: f32) {
        let Some(mut b) = self.board.take() else { return };
        let wide = WIDE - PAD * 2.0;
        let name = std::path::Path::new(&b.file).file_stem().unwrap_or_default().to_string_lossy().into_owned();
        self.g().line(&name, med(15), rc(x + 6.0, y, wide - 120.0, 32.0), INK);
        let mut name = "";
        for (i, (icon, say, a)) in [("out", "Mở bằng app khác", Act::Outside), ("minus", "Ẩn, bấm tên ảnh trong khung chat để mở lại", Act::Hide), ("x", "Đóng", Act::Shut)].into_iter().enumerate() {
            let r = rc(x + wide - 104.0 + i as f32 * 36.0, y, 32.0, 32.0);
            if self.zone(r, a) { name = say; self.g().fill(r, 16.0, HOVER) }
            self.g().icon(icon, 17.0, r, INK);
        }
        let (w, h) = b.size(room);
        b.area = rc(x + RAIL + (wide - RAIL - w) / 2.0, y + 42.0, w, h);
        let area = b.area;
        // Cột công cụ: nửa trên dùng lúc nào cũng được, nửa dưới cho lớp đang chọn. Rê chuột thì tên hiện dưới ảnh.
        let (ready, one, back) = (b.view.is_some(), b.layer().is_some(), b.view.as_ref().is_some_and(|v| v.undo));
        for (i, (icon, say, a, on)) in [("save", "Lưu ảnh về máy", Act::Save, ready), ("undo", "Hoàn tác", Act::Undo, back), ("type", "Thêm chữ", Act::AddText, ready), ("image", "Thêm ảnh", Act::AddPic, ready),
            ("copy", "Nhân đôi", Act::Twin, one), ("front", "Đưa lên trên", Act::Front, one), ("plus", "Phóng to", Act::Grow(true), one), ("minus", "Thu nhỏ", Act::Grow(false), one), ("trash", "Xoá", Act::Erase, one)].into_iter().enumerate() {
            let r = rc(x, y + 42.0 + i as f32 * 38.0 + if i > 3 { 9.0 } else { 0.0 }, 34.0, 34.0);
            if i == 4 { self.g().fill(rc(x + 7.0, r.y - 7.0, 20.0, 1.0), 0.0, LINE) }
            let bad = icon == "trash";
            if on && self.zone(r, a) { name = say; self.g().fill(r, 12.0, if bad { 0x33181c } else { HOVER }) }
            self.g().icon(icon, 18.0, r, if !on { 0x505050 } else if bad { BAD } else { INK });
        }
        let mut hint = "Bấm vào chữ rồi gõ để đổi, kéo để dời";
        if let Some(v) = &b.view {
            self.g().photo(&v.pic.px, v.pic.w, v.pic.h, area);
            self.zones.push((area, Act::Canvas));
            self.g().clip(area);
            if let Some(l) = b.layer() { let r = b.frame(l).pad(-3.0); for (r, c) in [(r, 0x4c8dff), (r.pad(-1.0), INK)] { self.g().frame(r, 3.0, c) } let q = rc(r.r - 6.0, r.b - 6.0, 12.0, 12.0); self.g().fill(q, 6.0, 0x4c8dff); self.g().fill(q.pad(2.5), 4.0, INK) }
            else if b.pull.is_none() && area.has(self.mouse) { if let Some(l) = v.layers.iter().find(|l| b.frame(l).has(self.mouse)) { let r = b.frame(l).pad(-3.0); self.g().frame(r, 3.0, 0x4c8dff) } }
            self.g().unclip();
        } else { self.g().fill(area, 12.0, FIELD); hint = "Đang mở ảnh…" }
        if !b.said.is_empty() { hint = b.said }
        if !b.error.is_empty() { hint = "Chưa làm được, thử lại nhé" }
        if !name.is_empty() { hint = name }
        let (left, x, wide) = (x, x + RAIL, wide - RAIL);
        let mut y = area.b.max(y + 42.0 + TOOLS) + 10.0;
        let layer = b.layer().cloned();
        let said = !b.said.is_empty();
        self.board = Some(b);
        let Some(l) = layer else { self.g().mid(hint, text(13), rc(x, y, wide, 36.0), DIM); return self.pop_ui(left) };
        if l.text.is_some() {
            let h = self.edits[1].height(1, 3) / self.s;
            let f = rc(x, y, wide, h + 16.0);
            self.g().fill(f, 12.0, FIELD);
            self.zones.push((f, Act::Nothing));
            self.places.push((1, rc(f.x + 12.0, f.y + 8.0, wide - 58.0, h)));
            let q = rc(f.r - 38.0, f.b - 34.0, 32.0, 32.0);
            if self.zone(q, Act::Write) { self.g().fill(q, 16.0, HOVER) }
            self.g().icon("check", 17.0, q, INK);
            y = f.b + 8.0;
        }
        if !l.icon { for (i, c) in COLORS.into_iter().enumerate() {
            let r = rc(x + 4.0 + i as f32 * 33.0, y + 5.0, 26.0, 26.0);
            let hot = self.zone(r.pad(-3.0), Act::Paint(c));
            if hot { self.g().fill(r.pad(-2.0), 15.0, INK) }
            self.g().fill(r, 13.0, 0x6a6a6a);
            self.g().dye(r.pad(1.0), 12.0, c);
        } }
        if !name.is_empty() || said { self.g().mid(hint, text(13), rc(x + 306.0, y, wide - 306.0, 36.0), DIM) }
        self.pop_ui(left)
    }
    /// Menu chuột phải trên ảnh.
    fn pop_ui(&mut self, left: f32) {
        let (Some(p), Some(b)) = (self.pop, &self.board) else { return };
        let mut l = vec![("save", "Lưu ảnh về máy…", Act::Save), ("out", "Mở bằng app khác", Act::Outside), ("type", "Thêm chữ", Act::AddText), ("image", "Thêm ảnh…", Act::AddPic)];
        if b.layer().is_some() { l.extend([("copy", "Nhân đôi", Act::Twin), ("trash", "Xoá", Act::Erase)]) }
        let (w, h) = (190.0, l.len() as f32 * 32.0 + 12.0);
        let r = rc(p.0.min(left + WIDE - PAD * 2.0 - w), p.1.min(b.area.b.max(b.area.y + TOOLS) - h), w, h);
        (self.menu, self.hole) = (Some(r), Some(r));
        self.zones.push((r, Act::Nothing));
        self.g().fill(r, 14.0, FIELD);
        self.g().frame(r, 14.0, 0x454545);
        for (i, (icon, say, a)) in l.into_iter().enumerate() {
            let q = rc(r.x + 6.0, r.y + 6.0 + i as f32 * 32.0, w - 12.0, 32.0);
            if q.has(self.mouse) { self.g().fill(q, 9.0, HOVER) }
            let c = if a == Act::Erase { BAD } else { INK };
            self.g().icon(icon, 16.0, rc(q.x + 8.0, q.y, 18.0, 32.0), c);
            self.g().line(say, text(13), rc(q.x + 36.0, q.y, w - 56.0, 32.0), c);
            self.zones.push((q, a));
        }
    }
}

#[cfg(test)]
mod tests { use super::*;
    #[test] fn new_text_finds_room() {
        let l = |a, b| Layer { id: 1, text: None, icon: false, shape: false, r: [0.0, a, 100.0, b] };
        assert_eq!((gap(&[], 20.0, 80.0, 5.0, 200.0), gap(&[l(90.0, 110.0)], 20.0, 80.0, 5.0, 200.0)), (100.0, 80.0));
    }
    #[test] fn long_text_stays_inside() {
        assert_eq!((tuck(100.0, 900.0, 1000.0), tuck(300.0, 1000.0, 1000.0)), ((1.0, 0.0), (1.0, -40.0)));
        let (g, dx) = tuck(100.0, 1940.0, 1000.0);
        assert_eq!((g, dx), (0.5, -520.0));
    }
    #[test] fn picks_and_pulls() {
        let doc = crate::json::parse(r#"{"width":100,"height":100,"layers":[{"id":3,"visible":true,"kind":"Type","bounds":[10,10,40,20],"text":{"font":"Arial","text":"A\rB"}},{"id":2,"visible":true,"kind":"Shape","bounds":[0,0,60,60]},{"id":1,"visible":true,"kind":"Pixel","bounds":[0,0,100,100]},{"id":4,"visible":true,"kind":"Fill","bounds":null}]}"#).unwrap();
        let l = layers(&doc);
        assert_eq!((l.len(), l[0].text.as_deref(), l[1].shape), (2, Some("A\nB"), true));
        let (tx, jobs) = channel();
        let mut b = Board { file: String::new(), hide: false, tx, rx: channel().1, view: Some(View { pic: Pic { px: vec![], w: 0, h: 0 }, w: 100.0, h: 100.0, layers: l, undo: false, made: None, said: "" }), error: String::new(), said: "", pick: None, pull: None, area: rc(0.0, 0.0, 200.0, 200.0), fresh: false };
        b.press((190.0, 190.0)); assert_eq!(b.pick, None);
        b.press((110.0, 110.0)); assert_eq!(b.pick, Some(2));
        b.press((40.0, 40.0)); assert_eq!(b.pick, Some(3));
        b.pull.as_mut().unwrap().to = (60.0, 30.0);
        b.drop();
        assert_eq!(b.layer().unwrap().r, [20.0, 5.0, 60.0, 25.0]);
        assert!(matches!(jobs.try_recv(), Ok(Do::Run("edit.transform", p)) if p.dump() == obj! { "layer" => 3, "dx" => 10, "dy" => -5 }.dump()));
        // Kéo góc: góc trên trái đứng yên.
        b.press((120.0, 50.0)); assert!(b.pull.unwrap().size);
        b.pull.as_mut().unwrap().to = (200.0, 90.0);
        b.drop();
        let r = b.layer().unwrap().r;
        assert_eq!((r[0].round(), r[1].round(), r[2].round(), r[3].round()), (20.0, 5.0, 100.0, 45.0));
    }
}
