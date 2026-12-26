//! kit_sumie.rs: the sumi-e kit, ported from the engine's `sumiEKit.ts` (0.18.0, 141 lines).
//!
//! Two things the core does not have:
//! 1. `runProcess` - a still that draws itself as a list of timed ops, finished ops painted once
//!    onto a cached surface. A plate is the still at its last frame, so the plate draws every op at
//!    p = 1 in order; `prog`, `timeline` and `fit` are ported for the scenes that need the clock.
//! 2. `brush` - one loaded brush of real hairs. Each hair carries its own ink load, spends it with
//!    travel (edge hairs faster) and skips where the paper's tooth wins once it runs low, so a
//!    stroke shifts from wet-dark to dry-brush ("flying white") along its length. Slow points bleed
//!    into the paper fibres.
use crate::canvas::{Blend, Canvas, Paint};
use crate::gallery::{self as gl, P};
use crate::texpass::Noise;

pub const KIT: &str = "sumiE";

pub fn plates() -> usize { 1 }

pub fn manifest() -> &'static [(&'static str, &'static str)] {
    &[
        ("plate", "a sumi-e still: a loaded brush laid down wet, the same brush run dry so it splits into flying white, and a pale wash under both"),
        ("brush", "brush(): hairs with their own load, the cone's tip in and out, dry-brush skipping, and the bleed at the slow points"),
        ("tone", "tone(): one stick of ink at five dilutions, going cool as the carbon thins, never brown"),
    ]
}

pub const INK_BLACK: &str = "#0f0d0c";
pub const INK_COOL: &str = "#39414a";
pub const JIAO: f64 = 1.0;
pub const NONG: f64 = 0.82;
pub const ZHONG: f64 = 0.6;
pub const DAN: f64 = 0.38;
pub const QING: f64 = 0.2;

pub fn clamp(v: f64, a: f64, b: f64) -> f64 { v.max(a).min(b) }

/// One stick of ink at five dilutions: diluted sumi goes a little cool and blue, never brown.
pub fn tone(v: f64) -> (String, f64) {
    (gl::mix(INK_BLACK, INK_COOL, clamp(1.0 - v, 0.0, 1.0) * 0.85), clamp(0.08 + 0.92 * clamp(v, 0.0, 1.0).powf(0.95), 0.0, 1.0))
}

fn fractal(seed: i64, x: f64, y: f64, fx: f64, fy: f64, oct: u32) -> f64 {
    let mut n = Noise::new();
    n.fractal(seed, x, y, fx, fy, oct, 0.0)
}

pub struct Brush {
    pub ctrl: Vec<P>,
    pub w: f64,
    pub press: Vec<(f64, f64)>,
    pub ink: f64,
    pub load: f64,
    pub dry: f64,
    pub edge: f64,
    pub split: f64,
    pub bleed: f64,
    pub wet: f64,
    pub streak: bool,
    pub slow: Vec<(f64, f64)>,
    pub hairs: usize,
    pub seed: u32,
}

impl Brush {
    pub fn new(ctrl: Vec<P>, w: f64, press: Vec<(f64, f64)>, ink: f64, seed: u32) -> Brush {
        Brush {
            ctrl, w, press, ink, load: 1.0, dry: 0.25, edge: 0.0, split: 0.5, bleed: 0.6, wet: 0.0,
            streak: false, slow: Vec::new(), hairs: (w * 1.25).round().max(10.0).min(46.0) as usize, seed,
        }
    }
}

struct Hair { u: f64, load: f64 }

fn hairs_of(b: &Brush) -> Vec<Hair> {
    let mut r = crate::texpass::Rng::new(b.seed * 7 + 3);
    let v = if b.streak { 0.75 } else { 0.28 };
    (0..b.hairs).map(|i| {
        let u = -1.0 + 2.0 * (i as f64 + 0.5) / b.hairs as f64 + (r.next() - 0.5) * (1.6 / b.hairs as f64);
        Hair { u, load: b.load * (1.0 + b.edge * (u * u - 0.33)) * (1.0 - v / 2.0 + v * r.next()) }
    }).collect()
}

/// The stroke's centreline, resampled to about 1.6 px, with its length.
pub fn brush_path(b: &Brush) -> (Vec<P>, f64, usize) {
    let s = gl::smooth(&b.ctrl, false, 10);
    let mut len = 0.0;
    for i in 1..s.len() { len += (s[i][0] - s[i - 1][0]).hypot(s[i][1] - s[i - 1][1]); }
    let n = (len / 1.6).round().max(8.0) as usize;
    (gl::resample(&s, n), len, n)
}

fn group_multiply(c: &mut Canvas, blur: f64, alpha: f64, f: impl FnOnce(&mut Canvas)) {
    c.push_group(1.0);
    f(c);
    c.pop_group_with(alpha as f32, &[], blur as f32, Blend::Multiply);
}

/// Draw the stroke up to `travel` (0..1 of its length). `soak` grows the bleed at slow points: a
/// point the brush has passed keeps drinking ink into the fibres for a moment after it leaves.
pub fn brush(c: &mut Canvas, b: &Brush, travel: f64, soak: f64) {
    if travel <= 0.0 { return; }
    let (pts, len, n) = brush_path(b);
    let pr = gl::profile(&b.press);
    let hs = hairs_of(b);
    let (colour, alpha) = tone(b.ink);
    let dry = b.dry / 100.0;
    let last = (1).max((n - 1).min(((n - 1) as f64 * travel).round() as usize));
    let nr: Vec<P> = (0..n).map(|i| {
        let a = pts[i.saturating_sub(1)];
        let q = pts[(i + 1).min(n - 1)];
        let (dx, dy) = (q[0] - a[0], q[1] - a[1]);
        let mut l = dx.hypot(dy);
        if l == 0.0 { l = 1.0; }
        [-dy / l, dx / l]
    }).collect();
    let wid = |i: usize| b.w * pr(i as f64 / (n - 1) as f64);

    // 1. the bleed: slow points and the wet body feather into the paper, under the crisp hairs
    if b.bleed > 0.0 {
        let blur = 1.4 + 1.6 * b.bleed.min(1.5) + 3.0 * b.wet;
        let slow = b.slow.clone();
        let (pts2, nr2, colour2) = (pts.clone(), nr.clone(), colour.clone());
        group_multiply(c, blur, 1.0, |k| {
            for (j, (t, s)) in slow.iter().enumerate() {
                let i = (t * (n - 1) as f64).round() as usize;
                if i > last { continue; }
                let grow = clamp(soak * if i == last { 0.6 } else { 1.0 }, 0.0, 1.0);
                let r0 = wid(i) * (0.5 + 0.35 * s) * (0.55 + 0.45 * grow.sqrt()) + 2.5 * s;
                let (x, y) = (pts2[i][0], pts2[i][1]);
                let mut rr = crate::texpass::Rng::new(b.seed * 31 + j as u32);
                let mut p = crate::canvas::Path::new();
                for a in 0..18 {
                    let th = a as f64 / 18.0 * std::f64::consts::TAU;
                    let f = 1.0 + (fractal(b.seed as i64 + j as i64 * 5, th.cos() * 2.0 + 9.0, th.sin() * 2.0 + 9.0, 0.9, 0.9, 2) - 0.5) * 0.7;
                    let (px, py) = (x + th.cos() * r0 * f, y + th.sin() * r0 * f);
                    if a == 0 { p.move_to(px as f32, py as f32); } else { p.line_to(px as f32, py as f32); }
                }
                p.close();
                k.fill(&p, &Paint::solid(gl::rgba(&colour2, alpha * 0.34 * s * b.bleed)));
                // the feathers: ink wicking out along single fibres
                let count = (10.0 + 14.0 * s).round() as usize;
                for _ in 0..count {
                    let th = rr.next() * std::f64::consts::TAU;
                    let d0 = r0 * (0.75 + rr.next() * 0.3);
                    let d1 = d0 + (2.0 + rr.next() * 7.0 * s) * grow.sqrt();
                    let bend = (rr.next() - 0.5) * 0.6;
                    let a2 = alpha * (0.25 + rr.next() * 0.3) * b.bleed;
                    let mut fp = crate::canvas::Path::new();
                    fp.move_to((x + th.cos() * d0) as f32, (y + th.sin() * d0) as f32);
                    fp.line_to((x + (th + bend * 0.2).cos() * d1) as f32, (y + (th + bend * 0.2).sin() * d1) as f32);
                    k.stroke(&fp, 0.55, &Paint::solid(gl::rgba(&colour2, a2)));
                }
            }
            // the wet body: a halo a hair wider than the stroke wherever the brush was still wet
            let mut l: Vec<P> = Vec::new();
            let mut r: Vec<P> = Vec::new();
            for i in 0..=last {
                let wet = clamp(b.load - dry * (i as f64 / (n - 1) as f64) * len * 1.2, 0.0, 1.0);
                let h = wid(i) / 2.0 * (0.9 + 0.25 * wet) + 1.6 * wet;
                l.push([pts2[i][0] + nr2[i][0] * h, pts2[i][1] + nr2[i][1] * h]);
                r.push([pts2[i][0] - nr2[i][0] * h, pts2[i][1] - nr2[i][1] * h]);
            }
            r.reverse();
            l.extend(r);
            gl::fill_shape(k, &l, &colour2, alpha * 0.16 * b.bleed);
        });
    }

    // 2. the hairs: each lays its own line while it has ink, skipping where it runs dry
    let alpha_h = alpha * (1.0 - 0.35 * b.wet);
    let blur_h = if b.wet > 0.0 { 0.6 + 2.6 * b.wet } else { 0.0 };
    let (colour3, split) = (colour.clone(), b.split);
    let streak = b.streak;
    group_multiply(c, blur_h, alpha_h, |k| {
        let tip_len = (len * 0.2).min(b.w * 0.45);
        for (hi, h) in hs.iter().enumerate() {
            let mut run: Vec<(P, f64, f64)> = Vec::new();
            let mut flush = |run: &mut Vec<(P, f64, f64)>, k: &mut Canvas| {
                let mut a = 0;
                while a + 1 < run.len() {
                    let seg = &run[a..(run.len()).min(a + 5)];
                    let mut w = 0.0;
                    for s in seg { w += s.1; }
                    w /= seg.len() as f64;
                    let mut p = crate::canvas::Path::new();
                    p.move_to(seg[0].0[0] as f32, seg[0].0[1] as f32);
                    for s in &seg[1..] { p.line_to(s.0[0] as f32, s.0[1] as f32); }
                    k.stroke(&p, w as f32, &Paint::solid(gl::rgba(&colour3, 1.0)));
                    a += 4;
                }
                run.clear();
            };
            for i in 0..=last {
                let s = (i as f64 / (n - 1) as f64) * len;
                let rem = h.load - dry * s * (1.0 + 0.7 * h.u.abs());
                let q = clamp(rem * if streak { 1.25 } else { 2.1 }, 0.0, 1.0);
                let tip_in = tip_len * h.u.abs().powf(1.6) * (0.8 + 0.4 * h.load);
                let tip_out = tip_len * 0.7 * h.u.abs().powf(1.6);
                if s < tip_in || s > len - tip_out { flush(&mut run, k); continue; }
                let nz = fractal(b.seed as i64 * 13 + hi as i64, s * 0.045, hi as f64 * 0.83, 1.0, 1.0, 2);
                if !(q * 1.3 > nz + 0.06) { flush(&mut run, k); continue; }
                let w = wid(i);
                let spl = (fractal(b.seed as i64 * 17 + hi as i64, s * 0.02, hi as f64 * 0.5, 1.0, 1.0, 2) - 0.5) * split * (1.0 - q) * b.w * 0.7;
                let off = h.u * (w / 2.0) * (1.0 + 0.12 * (1.0 - q)) + spl;
                let p = [pts[i][0] + nr[i][0] * off, pts[i][1] + nr[i][1] * off];
                run.push((p, ((w / hs.len() as f64) * 2.3 * (0.75 + 0.25 * q)).max(0.45), q));
            }
            flush(&mut run, k);
        }
    });
}

// ---------------------------------------------------------------- the driver plate
/// A sumi-e still: a loaded brush laid wet, the same brush run dry so it splits into flying white,
/// and a pale wash under both. The composition is the one `harness/sumieE/plate.ts` draws.
pub fn plate(w: usize, h: usize, _t: f32, _probe: bool) -> Vec<u8> {
    let s = (w as f64 / 720.0).max(0.1);
    let mut c = Canvas::new(w, h);
    c.clear(gl::rgba("#f3ecdd", 1.0));
    c.save();
    c.scale(s as f32, s as f32);

    let mut wet = Brush::new(
        vec![[110.0, 300.0], [280.0, 250.0], [470.0, 330.0], [620.0, 300.0]],
        54.0, vec![(0.0, 0.25), (0.15, 1.0), (0.8, 0.95), (1.0, 0.15)], NONG, 3,
    );
    wet.slow = vec![(0.0, 1.0), (1.0, 0.8)];
    wet.bleed = 0.7;
    brush(&mut c, &wet, 1.0, 1.0);

    let mut dry = Brush::new(
        vec![[120.0, 520.0], [300.0, 470.0], [500.0, 560.0], [610.0, 500.0]],
        46.0, vec![(0.0, 0.4), (0.2, 1.0), (1.0, 0.2)], ZHONG, 7,
    );
    dry.dry = 0.75;
    dry.streak = true;
    dry.split = 0.8;
    brush(&mut c, &dry, 1.0, 1.0);

    let mut pale = Brush::new(
        vec![[140.0, 760.0], [340.0, 720.0], [520.0, 790.0]],
        96.0, vec![(0.0, 0.5), (0.5, 1.0), (1.0, 0.4)], DAN, 11,
    );
    pale.bleed = 1.0;
    pale.wet = 0.8;
    brush(&mut c, &pale, 1.0, 1.0);

    c.restore();
    let mut rgb = vec![0u8; w * h * 3];
    c.compose_into(&mut rgb);
    rgb
}
