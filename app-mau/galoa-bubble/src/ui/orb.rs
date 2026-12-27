//! Quả cầu và sóng âm. Quả cầu tính màu từng điểm ảnh theo công thức của Galoa: cầu kính tối, bốn vệt sáng xoay bên trong,
//! bóng sáng phía trên và bóng tối phía dưới.
use super::geom::*;
use crate::os::Gfx;
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq)] pub enum Phase { Idle, Working, Speaking }
/// Số giây các vệt sáng xoay một vòng, một nhịp thở, và mức phồng.
fn pace(p: Phase) -> (f32, f32, f32) { match p { Phase::Idle => (14.0, 4.5, 1.03), Phase::Working => (1.8, 2.0, 1.02), Phase::Speaking => (2.6, 0.95, 1.10) } }
pub const LOOKS: [&str; 4] = ["aurora", "ember", "mono", "snow"];
pub fn theme(name: &str) -> usize { LOOKS.iter().position(|l| *l == name).unwrap_or(0) }
fn look(name: &str) -> [u32; 3] { match name { "ember" => [0xffb347, 0xff5e62, 0xffe3a3], "snow" => [0x2f9bff, 0x7a5cff, 0xff6fae], "mono" => [0xeef2fa, 0x8d97ad, 0xc9d1e2], _ => [0x4fd1ff, 0x8b6cff, 0xff7ab8] } }
/// Logo: chữ G có hai tai mèo, khung 24x24. Biểu tượng của exe vẽ từ cùng nét này.
const MARK: &str = "M12.60 12.50L19.23 12.50A7.3 7.3 0 1 1 5.38 10.41L5.10 4.10L9.15 6.78A7.3 7.3 0 0 1 14.85 6.78L18.90 4.10L18.40 8.35L15.67 9.96A5.1 5.1 0 1 0 17.00 14.50L12.60 14.50Z";
const FILL: u32 = 0x1084fe;
/// Ảnh rộng gấp mấy lần quả cầu, để đủ chỗ cho quầng sáng.
const WIDE: f32 = 1.7;

struct Light { at: (f32, f32), c: [f32; 4], cos: f32, sin: f32, far: f32 }
fn shade(p: (f32, f32), lights: &[Light; 4]) -> [f32; 3] {
    let mut o = [9.0 / 255.0, 9.0 / 255.0, 18.0 / 255.0];
    for l in lights {
        let q = (p.0 * l.cos - p.1 * l.sin - l.at.0, p.0 * l.sin + p.1 * l.cos - l.at.1);
        let t = ((q.0.hypot(q.1) - 0.02 * l.far) / (0.44 * l.far)).clamp(0.0, 1.0);
        let a = 1.0 - t * t * (3.0 - 2.0 * t);
        for (o, c) in o.iter_mut().zip(l.c) { *o += c * a * (1.0 - *o) }
    }
    let gloss = (0.16 * (1.0 - (p.0 + 0.16).hypot(p.1 + 0.36) / 0.412)).max(0.0);
    let dark = (0.35 * (0.7 - p.0.hypot(p.1 - 0.7)) / 0.2).clamp(0.0, 0.35) * (p.1 + 0.5).clamp(0.0, 1.0);
    o.map(|c| (c * (1.0 - gloss) + gloss) * (1.0 - dark))
}
/// Vẽ quả cầu rộng `size`, tâm ở `at`; `s` là tỉ lệ màn hình.
pub fn orb(g: &mut Gfx, at: (f32, f32), size: f32, t: f32, phase: Phase, name: &str, s: f32, mark: bool) {
    let (speed, breath, amp) = pace(phase);
    let radius = size * s / 2.0 * (1.0 + (amp - 1.0) * 0.5 * (1.0 - (TAU * t / breath).cos()));
    let c = look(name);
    let light = |x: f32, y: f32, c: u32, turn: f32| {
        let a = -TAU * (t / turn).fract();
        Light { at: (x, y), c: rgba(c), cos: a.cos(), sin: a.sin(), far: (0.78 + x.abs()).hypot(0.78 + y.abs()) }
    };
    let lights = [light(-0.343, -0.250, c[0], speed), light(0.343, -0.187, c[1], -speed * 1.35), light(0.0, 0.406, FILL, speed * 0.8), light(-0.218, 0.187, c[2], -speed * 1.7)];
    let n = (size * WIDE * s).ceil() as u32;
    let mid = n as f32 / 2.0;
    let glow = rgba(FILL);
    let mut px = Vec::with_capacity((n * n) as usize);
    for y in 0..n { for x in 0..n {
        let (dx, dy) = (x as f32 + 0.5 - mid, y as f32 + 0.5 - mid);
        let d = dx.hypot(dy);
        let cover = (radius - d + 0.5).clamp(0.0, 1.0);
        let k = (1.0 - d / mid).clamp(0.0, 1.0);
        let ga = 0.28 * k * k * (1.0 - cover);
        let mut o = [glow[0] * ga, glow[1] * ga, glow[2] * ga];
        if cover > 0.0 {
            // Mép tối đều quanh vòng: vệt sáng trôi ra rìa không làm quả cầu trông méo trên nền trắng.
            let edge = 1.0 - 0.55 * (d / radius).min(1.0).powi(5);
            let c = shade((dx / radius * 0.5, dy / radius * 0.5), &lights);
            // Giữa quả cầu tối bớt cho nét trắng nổi.
            let veil = if mark { 1.0 - 0.34 * (1.0 - (d / radius).powi(2)).max(0.0) } else { 1.0 };
            for i in 0..3 { o[i] += c[i] * veil * edge * cover }
        }
        let b = |v: f32| (v * 255.0 + 0.5) as u32;
        px.push(b(cover + ga) << 24 | b(o[0]) << 16 | b(o[1]) << 8 | b(o[2]));
    } }
    // Đặt đúng lưới điểm ảnh để hình không nhoè.
    let snap = |v: f32| ((v * s - mid).round()) / s;
    g.image(&px, n, rc(snap(at.0), snap(at.1), n as f32 / s, n as f32 / s));
    if mark { g.solid(MARK, size * 0.8, rc(at.0 - size / 2.0, at.1 - size / 2.0, size, size), 0xffffff) }
}

pub const WAVE: f32 = 11.0 * 3.5 + 10.0 * 3.0;
/// Các vạch nằm yên thành chấm, dâng lên khi bot làm việc hoặc trả lời.
pub fn wave(g: &mut Gfx, x: f32, y: f32, h: f32, t: f32, on: bool, name: &str) {
    let c = look(name);
    for (i, shape) in [0.35, 0.5, 0.7, 0.88, 1.0, 0.82, 0.95, 0.7, 0.55, 0.4, 0.3].into_iter().enumerate() {
        let k = i as f32;
        let level = if on { shape * (0.45 + 0.28 * (t * 9.0 + k * 1.7).sin() + 0.22 * (t * 13.0 - k * 2.3).sin()).max(0.0) } else { 0.0 };
        let bar = 4.0 + (h - 4.0) * level;
        g.fill(rc(x + k * 6.5, y + (h - bar) / 2.0, 3.5, bar), 1.75, [c[2], c[0], c[1]][i % 3] | if on { 0xff00_0000 } else { 0x8c00_0000 });
    }
}
