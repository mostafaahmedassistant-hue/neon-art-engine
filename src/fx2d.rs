//! The 2D effects layer: light, sparks, debris, streaks and impact shake.
//!
//! This is the engine's, not one style's private trick. A film asks for an event with
//!   fx impact 62 0.52 0.55 power 1.2 colour #9fd4ff hot #ff3b47
//! and every style draws it with its own colour and intensity: issen goes electric blue and blood
//! red at full strength, cartoon gets a small warm pop, shader gets a soft painted glow.
//!
//! The layers are ADDITIVE: they are stacked on top of the painted frame, so two sparks crossing
//! get brighter instead of muddy, and a spark's core clips to white with bloom around it.

use crate::canvas::Canvas;
use crate::style_2d::{Cam, D2Shot};
use crate::style_2d::look::Look;

#[derive(Clone, Debug, Default)]
pub struct Fx {
    pub kind: String,
    pub at: usize,
    pub x: f32,
    pub y: f32,
    pub power: f32,
    /// the light colour, and the hot core / secondary colour
    pub colour: [f32; 3],
    pub hot: [f32; 3],
    pub dur: usize,
}

fn hx(s: &str) -> Option<[f32; 3]> {
    let s = s.trim_start_matches('#');
    if s.len() != 6 { return None; }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some([((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0])
}

fn hash(mut x: u32) -> f32 {
    x ^= x >> 16; x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15; x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    (x & 0x00ff_ffff) as f32 / 16_777_216.0
}

/// `fx <kind> <frame> <x> <y> [power <k>] [colour #rrggbb] [hot #rrggbb] [dur <frames>]`
pub fn line(shot: &mut D2Shot, head: &str, rest: &str, at: &str) -> bool {
    if head != "fx" { return false; }
    let t: Vec<&str> = rest.split_whitespace().collect();
    let kind = t.first().map(|v| v.to_string()).unwrap_or_default();
    if !["impact", "charge", "streak"].contains(&kind.as_str()) {
        panic!("{at}: fx does not take {kind:?} (impact, charge, streak)");
    }
    let mut e = Fx { kind, at: t.get(1).and_then(|v| v.parse().ok()).unwrap_or(0), x: t.get(2).and_then(|v| v.parse().ok()).unwrap_or(0.5), y: t.get(3).and_then(|v| v.parse().ok()).unwrap_or(0.55), power: 1.0, colour: [0.0; 3], hot: [0.0; 3], dur: 0 };
    let mut i = 4;
    while i < t.len() {
        match t[i] {
            "power" => { e.power = t.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(1.0); i += 2; }
            "dur" => { e.dur = t.get(i + 1).and_then(|v| v.parse().ok()).unwrap_or(0); i += 2; }
            "colour" => { e.colour = t.get(i + 1).and_then(|v| hx(v)).unwrap_or([0.55, 0.8, 1.0]); i += 2; }
            "hot" => { e.hot = t.get(i + 1).and_then(|v| hx(v)).unwrap_or([1.0, 0.35, 0.3]); i += 2; }
            other => panic!("{at}: fx does not take {other:?} (power, dur, colour, hot)"),
        }
    }
    if e.colour == [0.0; 3] { e.colour = [0.42, 0.78, 1.0]; }
    if e.hot == [0.0; 3] { e.hot = [1.0, 0.28, 0.24]; }
    shot.fx.push(e);
    true
}

/// The shake a hit puts on the camera: a spike at the hit, gone in about half a second. Timed to the
/// event, never running continuously.
pub fn shake(fx: &[Fx], f: usize, fps: f32, w: f32) -> (f32, f32) {
    let mut s = (0.0f32, 0.0f32);
    for e in fx {
        if e.kind != "impact" || f < e.at { continue; }
        let d = (f - e.at) as f32 / (fps * 0.55);
        if d >= 1.0 { continue; }
        let spike = (1.0 - d) * (1.0 - d);
        let amp = 0.020 * e.power * w * spike;
        s.0 += (hash(f as u32 * 7919 + e.at as u32) - 0.5) * 2.0 * amp;
        s.1 += (hash(f as u32 * 6247 + e.at as u32 + 13) - 0.5) * 2.0 * amp;
    }
    s
}

/// A shake that cannot expose the frame's edge: the whole picture is resampled 6% larger about its
/// centre and then offset, so the shake moves the camera and never shows a black band.
pub fn resample_shake(c: &mut Canvas, dx: f32, dy: f32) {
    if dx.abs() < 0.3 && dy.abs() < 0.3 { return; }
    let (w, h) = c.size();
    let src = c.pixels().to_vec();
    let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
    let s = 1.06f32;
    let px = c.pixels_mut();
    for y in 0..h {
        let sy = cy + (y as f32 - cy - dy) / s;
        let y0 = sy.floor().max(0.0) as usize;
        let y1 = (y0 + 1).min(h - 1);
        let fy = (sy - y0 as f32).max(0.0).min(1.0);
        for x in 0..w {
            let sx = cx + (x as f32 - cx - dx) / s;
            let x0 = sx.floor().max(0.0) as usize;
            let x1 = (x0 + 1).min(w - 1);
            let fx = (sx - x0 as f32).max(0.0).min(1.0);
            for ch in 0..4 {
                let a = src[(y0 * w + x0) * 4 + ch] * (1.0 - fx) + src[(y0 * w + x1) * 4 + ch] * fx;
                let b = src[(y1 * w + x0) * 4 + ch] * (1.0 - fx) + src[(y1 * w + x1) * 4 + ch] * fx;
                px[(y * w + x) * 4 + ch] = a * (1.0 - fy) + b * fy;
            }
        }
    }
}

struct Buf { w: usize, h: usize, px: Vec<f32> }

impl Buf {
    fn new(w: usize, h: usize) -> Buf { Buf { w, h, px: vec![0.0; w * h * 3] } }
    fn add(&mut self, x: f32, y: f32, r: f32, c: [f32; 3], k: f32) {
        if k <= 0.0 || r <= 0.0 { return; }
        let (x0, x1) = ((x - r).floor().max(0.0) as usize, (x + r).ceil().min(self.w as f32 - 1.0).max(0.0) as usize);
        let (y0, y1) = ((y - r).floor().max(0.0) as usize, (y + r).ceil().min(self.h as f32 - 1.0).max(0.0) as usize);
        for yy in y0..=y1 {
            for xx in x0..=x1 {
                let dx = xx as f32 - x; let dy = yy as f32 - y;
                let d = (dx * dx + dy * dy).sqrt();
                if d > r { continue; }
                let fall = 1.0 - d / r;
                let i = (yy * self.w + xx) * 3;
                for ch in 0..3 { self.px[i + ch] += c[ch] * fall * fall * k; }
            }
        }
    }
    fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, c: [f32; 3], k: f32) {
        let dx = x1 - x0; let dy = y1 - y0;
        let len = (dx * dx + dy * dy).sqrt();
        if len < 0.5 { self.add(x1, y1, width, c, k); return; }
        let steps = len.ceil() as usize;
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let taper = 1.0 - t * 0.7;
            // every sample adds the same light, so a long streak is as bright as a short one and
            // overlapping samples build toward white at the core
            self.add(x0 + dx * t, y0 + dy * t, width * taper, c, k * 0.16);
        }
    }
}

fn blur(src: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let mut a = src.to_vec();
    let mut out = vec![0.0f32; src.len()];
    if r == 0 { return a; }
    let n = (2 * r + 1) as f32;
    let mut tmp = vec![0.0f32; src.len()];
    for y in 0..h {
        for ch in 0..3 {
            let mut acc = 0.0;
            for x in 0..=r.min(w - 1) { acc += a[(y * w + x) * 3 + ch]; }
            for x in 0..w {
                tmp[(y * w + x) * 3 + ch] = acc / n;
                acc += a[(y * w + (x + r + 1).min(w - 1)) * 3 + ch] - a[(y * w + x.saturating_sub(r)) * 3 + ch];
            }
        }
    }
    for x in 0..w {
        for ch in 0..3 {
            let mut acc = 0.0;
            for y in 0..=r.min(h - 1) { acc += tmp[(y * w + x) * 3 + ch]; }
            for y in 0..h {
                out[(y * w + x) * 3 + ch] = acc / n;
                acc += tmp[((y + r + 1).min(h - 1) * w + x) * 3 + ch] - tmp[(y.saturating_sub(r) * w + x) * 3 + ch];
            }
        }
    }
    out
}


/// A ring of light: the shockwave. It is drawn as overlapping dots so it adds up where it crosses
/// itself and never reads as a drawn circle.
fn ring(buf: &mut Buf, cx: f32, cy: f32, r: f32, width: f32, c: [f32; 3], k: f32) {
    if r <= 0.0 { return; }
    let steps = ((r * 5.0) as usize).clamp(72, 900);
    for s in 0..steps {
        let a = s as f32 / steps as f32 * std::f32::consts::TAU;
        buf.add(cx + a.cos() * r, cy + a.sin() * r * 0.86, width, c, k);
    }
}

/// A spray of sparks. Each one leaves the ring at its own angle and speed, carries a trail of
/// `trail` frames, and falls under gravity, so a fast particle reads as a streak and not a dot.
fn sparks(buf: &mut Buf, cx: f32, cy: f32, t: f32, life: f32, n: usize, sp_max: f32, k: f32,
          c: [f32; 3], hot: [f32; 3], seed: u32, trail: f32) {
    let grav = 1.1;
    for i in 0..n {
        let id = seed.wrapping_mul(131).wrapping_add(i as u32);
        let ang = hash(id) * std::f32::consts::TAU;
        let sp = sp_max * 0.35 + hash(id + 7) * sp_max;
        let l = life * (0.55 + hash(id + 11) * 0.45);
        if t > l { continue; }
        let at = |tt: f32| {
            (cx + ang.cos() * (34.0 + sp * tt), cy + ang.sin() * (34.0 + sp * tt) * 0.8 + grav * tt * tt * 0.5)
        };
        let (x1, y1) = at(t);
        let (x0, y0) = at((t - trail).max(0.0));
        let lf = 1.0 - t / l;
        let col = if i % 3 == 0 { hot } else { c };
        buf.line(x0, y0, x1, y1, 2.6 + 2.4 * lf, col, 1.5 * lf * k);
        buf.add(x1, y1, 3.2 + 2.4 * lf, [1.0, 0.97, 0.9], 1.0 * lf * k);
    }
}

/// How hard this look drives the effect layer, and the colours it drives it with.
fn strength(look: Look) -> f32 { match look { Look::Issen => 1.0, Look::Shader => 0.75, Look::Cartoon => 0.45, Look::Plain => 0.35 } }

pub fn draw(c: &mut Canvas, fx: &[Fx], f: usize, fps: f32, cam: &Cam, look: Look) {
    if fx.is_empty() { return; }
    let (w, h) = c.size();
    let mut buf = Buf::new(w, h);
    let k_look = strength(look);
    let mut any = false;
    for e in fx {
        let centre = cam.map((e.x * 1080.0, e.y * 1920.0), 1.0);
        let (cx, cy) = centre;
        let k = e.power * k_look;
        match e.kind.as_str() {
            "impact" => {
                if f < e.at { continue; }
                let t = (f - e.at) as f32;
                let life = if e.dur > 0 { e.dur as f32 } else { (fps * 0.9).max(14.0) };
                if t > life { continue; }
                any = true;
                let fade = 1.0 - t / life;
                // the flash: a hot core that clips to white, with a wide soft halo
                if t < 4.0 {
                    let fl = (1.0 - t / 4.0).powf(2.0);
                    buf.add(cx, cy, 54.0, [1.0, 0.98, 0.92], 1.1 * fl * k);
                    buf.add(cx, cy, 165.0, e.colour, 0.42 * fl * k);
                }
                // the shockwave ring, thinning as it opens
                ring(&mut buf, cx, cy, 18.0 + 150.0 * (t / life).powf(0.55), (14.0 * fade).max(1.0), e.colour, 0.30 * fade * k);
                // the sparks: many, each carrying a long trail, so the burst reads as a spray
                sparks(&mut buf, cx, cy, t, life * 0.85, 56, 30.0, 1.45 * k, e.colour, e.hot, e.at as u32, 8.0);
                // debris: heavier chunks that arc and fall
                for i in 0..16 {
                    let id = (e.at as u32) * 733 + i as u32 + 97;
                    let ang = -2.6 + hash(id) * 2.2;
                    let sp = 3.0 + hash(id + 3) * 11.0;
                    if t > life { continue; }
                    let x = cx + ang.cos() * sp * t;
                    let y = cy + ang.sin() * sp * t + 2.2 * t * t * 0.5;
                    let lf = (1.0 - t / life).max(0.0);
                    let sz = 4.0 + hash(id + 5) * 6.0;
                    let rot = hash(id + 9) * 6.28 + t * (0.2 + hash(id + 2) * 0.4);
                    buf.line(x, y, x + rot.cos() * sz, y + rot.sin() * sz, 2.2, [0.62, 0.66, 0.74], 1.0 * lf * k);
                }
                // a second, smaller hit five frames later and to the side: one event is a flash,
                // two is a fight
                let t2 = t - 5.0;
                let l2 = life * 0.6;
                if t2 >= 0.0 && t2 < l2 {
                    let f2 = 1.0 - t2 / l2;
                    let (sx, sy) = (cx + 74.0, cy + 30.0);
                    if t2 < 3.0 {
                        let fl = (1.0 - t2 / 3.0).powf(2.0);
                        buf.add(sx, sy, 30.0, [1.0, 0.97, 0.9], 0.95 * fl * k);
                        buf.add(sx, sy, 96.0, e.hot, 0.34 * fl * k);
                    }
                    ring(&mut buf, sx, sy, 8.0 + 72.0 * (t2 / l2).powf(0.6), (9.0 * f2).max(1.0), e.hot, 0.24 * f2 * k);
                    sparks(&mut buf, sx, sy, t2, l2, 24, 18.0, 1.05 * k, e.hot, e.colour, e.at as u32 + 501, 6.0);
                }
                // motion streaks on the first frames: the line the hit travelled
                if t < 4.0 {
                    let sl = (1.0 - t / 4.0) * 420.0;
                    for s2 in 0..9 {
                        let off = (s2 as f32 - 4.0) * 9.0;
                        buf.line(cx - sl, cy + off, cx + 30.0, cy + off * 0.2, 3.0, e.colour, 0.5 * k);
                    }
                }
            }
            "charge" => {
                let dur = if e.dur > 0 { e.dur } else { (fps * 0.6) as usize };
                if f + dur < e.at || f > e.at + 3 { continue; }
                any = true;
                let p = if e.at > dur { ((f + dur).min(e.at) - (e.at - dur)) as f32 / dur as f32 } else { 1.0 };
                let p = p.max(0.0).min(1.0);
                let after = if f > e.at { 1.0 - (f - e.at) as f32 / 3.0 } else { 1.0 };
                buf.add(cx, cy, 40.0 + 110.0 * p, e.colour, 0.9 * p * after * k);
                for i in 0..24 {
                    let id = (e.at as u32) * 977 + i as u32;
                    let ang = hash(id) * std::f32::consts::TAU;
                    let r0 = 420.0 * (1.0 - p) + 30.0;
                    let r1 = r0 * 0.45;
                    buf.line(cx + ang.cos() * r0, cy + ang.sin() * r0 * 0.9, cx + ang.cos() * r1, cy + ang.sin() * r1 * 0.9, 2.2, e.colour, 0.35 * p * after * k);
                }
            }
            "streak" => {
                let t = f as f32 - e.at as f32;
                if t < -2.0 || t > 10.0 { continue; }
                any = true;
                let lf = (1.0 - (t / 10.0).max(0.0)).max(0.0);
                for s in 0..12 {
                    let off = (s as f32 - 5.5) * 16.0;
                    buf.line(cx - 380.0 * lf, cy + off, cx + 380.0 * lf, cy + off * 0.15, 2.0, e.colour, 0.30 * lf * k);
                }
            }
            _ => {}
        }
    }
    if !any { return; }
    // bloom: blur the light layer and add it back, so glow surrounds the core
    let bloom = blur(&buf.px, w, h, 9);
    let px = c.pixels_mut();
    let n = w * h;
    for i in 0..n {
        let a = px[i * 4 + 3];
        if a <= 0.003 { continue; }
        for ch in 0..3 {
            let e = buf.px[i * 3 + ch] + bloom[i * 3 + ch] * 0.85;
            if e <= 0.0 { continue; }
            // additive on the premultiplied frame, clamped: the core goes white, the halo stays coloured
            px[i * 4 + ch] = (px[i * 4 + ch] + e * a).min(a);
        }
    }
}
