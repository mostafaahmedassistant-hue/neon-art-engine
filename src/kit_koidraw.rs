// KOI DRAW KIT, ported from art-engine 0.18.0 src/canvas-core/koiDrawKit.ts (95 lines).
// Process primitives for plates seen being MADE: a marker laying a flat in parallel chisel strokes,
// a line growing along its centreline, and a cue table that turns a frame into per-(element, pass)
// progress. Pure geometry; randomness only from Rng(seed). No divergence: the TypeScript binds to a
// bare Ctx.
use crate::canvas::{Canvas, Paint, Path, Rgba};
use crate::gallery::{clamp, hex, P};
use crate::texpass::Rng;

pub const KIT: &str = "koidraw";
pub fn plates() -> usize { 1 }
pub fn manifest() -> &'static [(&'static str, &'static str)] {
    &[("part", "k-th of n sub-steps inside a pass"), ("stagger", "an item starting inside a pass"),
      ("cut", "the first q of a polyline"), ("streaks", "a marker's parallel chisel passes"),
      ("streakClip", "clip to what the marker has laid"), ("cueClock", "frames -> progress"),
      ("sequence", "lay steps out back to back")]
}

pub fn part(p: f64, k: f64, n: f64) -> f64 { if p >= 1.0 { 1.0 } else { clamp(p * n - k, 0.0, 1.0) } }
pub fn stagger(p: f64, start: f64, dur: f64) -> f64 { if p >= 1.0 { 1.0 } else { clamp((p - start) / dur, 0.0, 1.0) } }
pub fn cut(s: &[P], q: f64) -> Vec<P> { crate::gallery::cut_poly(s, q) }

#[derive(Clone, Copy)]
pub struct Streak { pub v0: f64, pub v1: f64, pub u0: f64, pub u1: f64, pub dir: f64 }
pub struct Streaks { pub c: f64, pub s: f64, pub w: f64, pub list: Vec<Streak>, pub len: Vec<f64>, pub total: f64 }

pub fn streaks(shapes: &[Vec<P>], width: f64, angle: f64, seed: u32, reach: f64) -> Streaks {
    let (c, s) = (angle.cos(), angle.sin());
    let mut r = Rng::new(seed);
    let gap = width * 0.74;
    let uv: Vec<Vec<P>> = shapes.iter().map(|sh| sh.iter().map(|[x, y]| [x * c + y * s, -x * s + y * c]).collect()).collect();
    let mut vmin = f64::INFINITY;
    let mut vmax = f64::NEG_INFINITY;
    for sh in &uv { for p in sh { vmin = vmin.min(p[1]); vmax = vmax.max(p[1]); } }
    let mut rows: Vec<Streak> = Vec::new();
    let mut k = 0;
    let mut v = vmin + gap * 0.45;
    while v < vmax + gap * 0.5 {
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for vv in [v.min(vmax - 0.5), (vmin + 0.5).max(v - gap * 0.45), (vmax - 0.5).min(v + gap * 0.45)] {
            for sh in &uv {
                for i in 0..sh.len() {
                    let a = sh[i];
                    let b = sh[(i + 1) % sh.len()];
                    if (a[1] - vv) * (b[1] - vv) > 0.0 || a[1] == b[1] { continue; }
                    let u = a[0] + ((b[0] - a[0]) * (vv - a[1])) / (b[1] - a[1]);
                    lo = lo.min(u);
                    hi = hi.max(u);
                }
            }
        }
        if lo > hi { v += gap; continue; }
        let tilt = (r.next() - 0.5) * gap * 0.22;
        let over = width * 0.35;
        rows.push(Streak { v0: v - tilt, v1: v + tilt, u0: lo - over * (0.6 + r.next() * 0.6), u1: hi + over * (0.6 + r.next() * 0.6), dir: if k % 2 == 1 { -1.0 } else { 1.0 } });
        k += 1;
        v += gap;
    }
    let mut list = rows.clone();
    if reach < 1e9 {
        let mut u0 = f64::INFINITY;
        let mut u1 = f64::NEG_INFINITY;
        for t in &rows { u0 = u0.min(t.u0); u1 = u1.max(t.u1); }
        let nb = (((u1 - u0) / reach).ceil() as usize).max(1);
        let bw = (u1 - u0) / nb as f64;
        let cuts: Vec<Vec<f64>> = rows.iter().map(|_| (0..=nb).map(|b| if b == 0 { -1e9 } else if b == nb { 1e9 } else { u0 + b as f64 * bw + (r.next() - 0.5) * bw * 0.35 }).collect()).collect();
        list = Vec::new();
        for b in 0..nb {
            for (i, t) in rows.iter().enumerate() {
                let a = t.u0.max(cuts[i][b] - width * 0.3);
                let e = t.u1.min(cuts[i][b + 1] + width * 0.3);
                if e - a > width * 0.3 { list.push(Streak { u0: a, u1: e, dir: if (i + b) % 2 == 1 { -1.0 } else { 1.0 }, ..*t }); }
            }
        }
    }
    let len: Vec<f64> = list.iter().map(|t| (t.u1 - t.u0) + width * 1.6).collect();
    let total = len.iter().sum();
    Streaks { c, s, w: width, list, len, total }
}

pub fn streak_clip(c: &mut Canvas, st: &Streaks, p: f64) {
    let (cc, ss, w) = (st.c, st.s, st.w);
    let xy = |u: f64, v: f64| -> P { [u * cc - v * ss, u * ss + v * cc] };
    let mut t = clamp(p, 0.0, 1.0) * st.total;
    let mut path = Path::new();
    for i in 0..st.list.len() {
        if t <= 0.0 { break; }
        let k = st.list[i];
        let l = st.len[i];
        let f = clamp(t / (l - w * 1.6), 0.0, 1.0);
        t -= l;
        let a = if k.dir > 0.0 { k.u0 } else { k.u1 };
        let b = a + (if k.dir > 0.0 { 1.0 } else { -1.0 }) * (k.u1 - k.u0) * f;
        let (lo, hi) = (a.min(b), a.max(b));
        let den = k.u1 - k.u0;
        let v_at = |u: f64| k.v0 + ((k.v1 - k.v0) * (u - k.u0)) / if den == 0.0 { 1.0 } else { den };
        let sk = w * 0.28;
        let n = 6;
        let (mut top, mut bot): (Vec<P>, Vec<P>) = (Vec::new(), Vec::new());
        for j in 0..=n {
            let u = lo + ((hi - lo) * j as f64) / n as f64;
            let v = v_at(u);
            top.push(xy(u + sk * 0.5, v - w / 2.0));
            bot.push(xy(u - sk * 0.5, v + w / 2.0));
        }
        bot.reverse();
        top.extend(bot);
        path.move_to(top[0][0] as f32, top[0][1] as f32);
        for q in &top[1..] { path.line_to(q[0] as f32, q[1] as f32); }
        path.close();
    }
    c.clip_path(&path);
}

pub fn streak_tip(st: &Streaks, p: f64) -> P {
    let (c, s, w) = (st.c, st.s, st.w);
    let mut t = clamp(p, 0.0, 1.0) * st.total;
    for i in 0..st.list.len() {
        let k = st.list[i];
        let l = st.len[i];
        let f = clamp(t / (l - w * 1.6), 0.0, 1.0);
        if t <= l || i == st.list.len() - 1 {
            let u = if k.dir > 0.0 { k.u0 + (k.u1 - k.u0) * f } else { k.u1 - (k.u1 - k.u0) * f };
            let den = k.u1 - k.u0;
            let v = k.v0 + (k.v1 - k.v0) * ((u - k.u0) / if den == 0.0 { 1.0 } else { den });
            return [u * c - v * s, u * s + v * c];
        }
        t -= l;
    }
    [0.0, 0.0]
}

#[derive(Clone)]
pub struct Cue { pub el: String, pub pass: String, pub a: f64, pub b: f64 }

pub struct Clock<'a> { pub cues: &'a [Cue], pub frame: f64 }
impl<'a> Clock<'a> {
    pub fn at(&self, el: &str, pass: &str) -> f64 {
        for c in self.cues {
            if c.el == el && c.pass == pass {
                if self.frame >= c.b { return 1.0; }
                if self.frame <= c.a { return 0.0; }
                let t = (self.frame - c.a) / (c.b - c.a);
                return if t < 1.0 { t * t * (3.0 - 2.0 * t) * 0.35 + t * 0.65 } else { 1.0 };
            }
        }
        0.0
    }
}

pub fn sequence(from: f64, steps: &[(&str, &str, f64)]) -> (Vec<Cue>, f64) {
    let mut t = from;
    let mut cues = Vec::new();
    for (el, pass, n) in steps {
        if *el == "|" { t += *n; continue; }
        cues.push(Cue { el: el.to_string(), pass: pass.to_string(), a: t, b: t + n });
        t += n;
    }
    (cues, t)
}

fn rgba(c: &str, a: f64) -> Rgba { let v = hex(c); [v[0] as f32 / 255.0, v[1] as f32 / 255.0, v[2] as f32 / 255.0, a as f32] }

/// THE DRIVER PLATE: what harness/koidraw/plate.ts draws. 720x1280.
pub fn plate(w: usize, h: usize, t: f32, probe: bool) -> Vec<u8> {
    let s = w as f64 / 720.0;
    let mut c = Canvas::new(w, h);
    c.scale(s as f32, s as f32);
    let bg = Path::rect(0.0, 0.0, 720.0, 1280.0);
    c.fill(&bg, &Paint::solid(rgba("#f6f2e9", 1.0)));
    let shapes = [
        (vec![[60.0, 120.0], [300.0, 90.0], [330.0, 300.0], [80.0, 330.0]], 1.0),
        (vec![[390.0, 120.0], [640.0, 150.0], [610.0, 340.0], [380.0, 310.0]], 0.6),
        (vec![[60.0, 420.0], [330.0, 450.0], [300.0, 640.0], [90.0, 610.0]], 0.25),
    ];
    for (pts, p) in shapes {
        let st = streaks(&[pts.clone()], 26.0, 0.55, 7, 260.0);
        c.save();
        streak_clip(&mut c, &st, p);
        let path = crate::gallery::trace(&pts, true);
        c.fill(&path, &Paint::solid(rgba("#d8564a", 0.9)));
        c.restore();
        let outline = crate::gallery::trace(&pts, true);
        c.stroke(&outline, 1.2, &Paint::solid(rgba("#8c3b34", 0.55)));
        if p < 1.0 {
            let tip = streak_tip(&st, p);
            let dot = Path::circle(tip[0] as f32, tip[1] as f32, 5.0);
            c.fill(&dot, &Paint::solid(rgba("#2b2b2b", 0.9)));
        }
    }
    for (i, q) in [1.0f64, 0.6, 0.25].iter().enumerate() {
        let centre = vec![[80.0, 760.0 + i as f64 * 90.0], [320.0, 720.0 + i as f64 * 90.0], [560.0, 790.0 + i as f64 * 90.0], [660.0, 730.0 + i as f64 * 90.0]];
        let grown = cut(&centre, *q);
        let path = crate::gallery::trace(&grown, false);
        c.stroke(&path, 9.0, &Paint::solid(rgba("#1f2a33", 0.92)));
    }
    let (cues, end) = sequence(4.0, &[("body", "flat", 40.0), ("|", "", 6.0), ("hi", "flat", 24.0), ("|", "", 4.0), ("line", "ink", 30.0)]);
    for i in 0..12 {
        let f = 4.0 + (end - 4.0) * i as f64 / 11.0;
        let clk = Clock { cues: &cues, frame: f };
        let q = clk.at("body", "flat");
        let x = 60.0 + i as f64 * 50.0;
        let bar = Path::rect(x as f32, 1160.0, 34.0, 20.0);
        c.fill(&bar, &Paint::solid(rgba("#cfd3d6", 1.0)));
        if q > 0.0 {
            let fillq = Path::rect(x as f32, 1160.0, (34.0 * q) as f32, 20.0);
            c.fill(&fillq, &Paint::solid(rgba("#3d6f8e", 0.95)));
        }
    }
    let _ = (t, probe);
    let mut rgb = vec![255u8; w * h * 3];
    c.compose_into(&mut rgb);
    rgb
}
