// EMBROIDERY KIT. Thread on linen, as geometry, ported from the engine's `embroideryKit.ts` (159
// lines, 0.18.0). A stitch is a length of twisted floss laid from the hole where the needle came up
// to the hole where it went down: it pinches into both holes, it is rounded in section so it has a
// lit side and a shade side, its strands twist so the sheen breaks into short slanted glints, and it
// stands a hair proud of the cloth so it casts a tiny shadow. A French knot is thread wrapped round
// the needle and pulled down: a bead with wraps showing.
//
// Ported here: the linen ground (a per-pixel plain weave with slubs, over/under crossings and
// pin-hole gaps), the shadow pass and the thread pass for a run of stitches, and the stitch
// generators: stemStitch, splitStitch, runningStitch, satin (across an axis), fishbone (a leaf, from
// the edge to the midrib), longShort (rows shading one thread colour into another) and knots (a
// packed French-knot fill).
//
// Divergences from the TypeScript, both named in STATE.md:
//   - `g.touch` (damage rects) does not exist here; this renderer redraws the whole plate.
//   - the linen is written straight into the plate's pixels instead of into a cached offscreen
//     layer, because a plate is drawn once. Same per-pixel arithmetic, same seed.
use crate::canvas::{Canvas, Paint, Path};
use crate::gallery::{self, P};
use crate::texpass::Rng;

pub const KIT: &str = "embroidery";

/// toward the window, upper left
pub const LIGHT: P = [-0.6, -0.8];

#[derive(Clone, Copy, PartialEq)]
pub enum Kind { Flat, Knot }

#[derive(Clone)]
pub struct St { pub k: Kind, pub a: P, pub b: P, pub w: f64, pub c: String, pub t: f64 }

fn flat(a: P, b: P, w: f64, c: &str, t: f64) -> St { St { k: Kind::Flat, a, b, w, c: c.to_string(), t } }

// ---------------------------------------------------------------- linen
/// Plain weave: warp and weft alternate over/under at every crossing. Each thread is a rounded cord
/// (bright on its crown, dark at its flanks), rising where it passes over and dipping where it goes
/// under; thread thickness wanders (slubs) and every so often a thread is a shade darker. Between
/// the cords, the pin-holes of the weave. Computed per device pixel once.
pub fn linen(cv: &mut Canvas, pitch: f64, base: [f64; 3]) {
    let (w, h) = cv.size();
    let n_t = ((w.max(h) as f64 / pitch).ceil() as usize) + 2;
    let mut r = Rng::new(4411);
    let mut thick = vec![0.0f64; n_t * 2];
    for v in thick.iter_mut() { *v = 0.8 + r.next() * 0.22; }
    let mut tint = vec![0.0f64; n_t * 2];
    for v in tint.iter_mut() { *v = (if r.next() < 0.08 { 0.95 } else { 1.0 }) * (0.975 + r.next() * 0.05); }
    const SEG: f64 = 9.0;
    let rows = ((w.max(h) as f64) / SEG).ceil() as usize + 2;
    let mut slub = vec![vec![0.0f64; rows]; n_t * 2];
    for t in 0..n_t * 2 {
        for k in 0..rows { slub[t][k] = (if r.next() < 0.04 { 0.28 } else { 0.0 }) + (r.next() - 0.5) * 0.12; }
    }
    let sl = |th: usize, along: f64| -> f64 {
        let s = along / SEG;
        let i = s.floor() as usize;
        let f = s - i as f64;
        let row = &slub[th];
        let (a, b) = (row[i], row[(i + 1).min(rows - 1)]);
        a + (b - a) * f
    };
    let px = cv.pixels_mut();
    for j in 0..h {
        let y = j as f64;
        let v = y / pitch;
        let iv = v.floor() as usize;
        let fv = v - iv as f64;
        for i in 0..w {
            let x = i as f64;
            let u = x / pitch;
            let iu = u.floor() as usize;
            let fu = u - iu as f64;
            let warphw = 0.5 * gallery::clamp(thick[iu] + sl(iu, y), 0.5, 1.15) * 0.94;
            let wefthw = 0.5 * gallery::clamp(thick[n_t + iv] + sl(n_t + iv, x), 0.5, 1.15) * 0.9;
            let dw = (fu - 0.5).abs();
            let df = (fv - 0.5).abs();
            let in_warp = dw < warphw;
            let in_weft = df < wefthw;
            let warp_top = ((iu + iv) & 1) == 0;
            let (b, t) = if in_warp && (warp_top || !in_weft) {
                let cr = ((dw / warphw) * std::f64::consts::PI * 0.5).cos();
                let rise = if warp_top { 0.82 + 0.18 * (std::f64::consts::PI * fv).sin() } else { 0.74 };
                ((0.62 + 0.42 * cr.powf(0.7)) * rise + 0.06 * ((fv * 7.0 + iu as f64 * 0.37) % 1.0), tint[iu])
            } else if in_weft {
                let cr = ((df / wefthw) * std::f64::consts::PI * 0.5).cos();
                let rise = if !warp_top { 0.84 + 0.16 * (std::f64::consts::PI * fu).sin() } else { 0.74 };
                ((0.6 + 0.42 * cr.powf(0.7)) * rise + 0.05 * ((fu * 6.0 + iv as f64 * 0.53) % 1.0), tint[n_t + iv])
            } else {
                (0.5, 1.0) // a pin-hole: the dark behind the cloth
            };
            let m = b * t;
            let o = (j * w + i) * 4;
            px[o] = (base[0] * m).clamp(0.0, 255.0).round() as f32 / 255.0;
            px[o + 1] = (base[1] * m).clamp(0.0, 255.0).round() as f32 / 255.0;
            px[o + 2] = (base[2] * m).clamp(0.0, 255.0).round() as f32 / 255.0;
            px[o + 3] = 1.0;
        }
    }
}

// ---------------------------------------------------------------- drawing a run of stitches
struct Tone { base: String, hi: String, lo: String }
/// a colour's lit and shade threads
fn tone(c: &str) -> Tone { Tone { base: c.to_string(), hi: gallery::mix(c, "#ffffff", 0.5), lo: gallery::mix(c, "#1a120c", 0.38) } }

pub fn head_of(s: &St, p: f64) -> P {
    match s.k { Kind::Knot => s.a, Kind::Flat => if p >= 1.0 { s.b } else { gallery::lerp_p(s.a, s.b, p) } }
}

fn circle(x: f64, y: f64, r: f64) -> Path { Path::circle(x as f32, y as f32, r as f32) }

/// an arc as a polyline: the canvas has no arc primitive, and Skia's own flattening is a polyline too
fn arc(x: f64, y: f64, r: f64, a0: f64, a1: f64) -> Path {
    let n = (((a1 - a0).abs() * r) / 1.2).ceil().max(10.0) as usize;
    let mut p = Path::new();
    for i in 0..=n {
        let a = a0 + (a1 - a0) * i as f64 / n as f64;
        let (px, py) = (x + r * a.cos(), y + r * a.sin());
        if i == 0 { p.move_to(px as f32, py as f32); } else { p.line_to(px as f32, py as f32); }
    }
    p
}

/// the shadow each stitch casts on the cloth: down and right, away from the window
pub fn draw_shadows(c: &mut Canvas, sts: &[St], last_p: f64) {
    let shadow = gallery::rgba("#3b2c1c", 1.0);
    for (i, s) in sts.iter().enumerate() {
        let p = if i == sts.len() - 1 { last_p } else { 1.0 };
        if p <= 0.0 { continue; }
        match s.k {
            Kind::Knot => {
                if p < 0.5 { continue; }
                let col = [shadow[0], shadow[1], shadow[2], 0.42];
                c.fill(&circle(s.a[0] + s.w * 0.4, s.a[1] + s.w * 0.55, s.w * 1.05), &Paint::solid(col));
            }
            Kind::Flat => {
                let b = head_of(s, p);
                let mut path = Path::new();
                path.move_to((s.a[0] + 0.9) as f32, (s.a[1] + 1.3) as f32);
                path.line_to((b[0] + 0.9) as f32, (b[1] + 1.3) as f32);
                let col = [shadow[0], shadow[1], shadow[2], 0.34];
                c.stroke(&path, (s.w * 1.1) as f32, &Paint::solid(col));
            }
        }
    }
}

pub fn draw_threads(c: &mut Canvas, sts: &[St], last_p: f64) {
    for (i, s) in sts.iter().enumerate() {
        let p = if i == sts.len() - 1 { last_p } else { 1.0 };
        if p <= 0.0 { continue; }
        let t = tone(&s.c);
        if s.k == Kind::Knot {
            // a French knot: the bead, its shaded side, the wraps, one glint
            if p < 0.5 {
                let path = arc(s.a[0], s.a[1], s.w * 0.55, 0.0, std::f64::consts::PI * 2.0 * (p * 2.0));
                c.stroke(&path, (s.w * 0.7) as f32, &Paint::solid(gallery::rgba(&t.base, 1.0)));
                continue;
            }
            let (x, y, r) = (s.a[0], s.a[1], s.w);
            c.fill(&circle(x + r * 0.12, y + r * 0.16, r), &Paint::solid(gallery::rgba(&t.lo, 1.0)));
            c.fill(&circle(x - r * 0.1, y - r * 0.12, r * 0.8), &Paint::solid(gallery::rgba(&t.base, 1.0)));
            let ph = (x * 0.37 + y * 0.61) % std::f64::consts::PI;
            let lw = (r * 0.22).max(0.5) as f32;
            let lo = gallery::rgba(&t.lo, 0.55);
            c.stroke(&arc(x, y, r * 0.5, ph, ph + 2.2), lw, &Paint::solid(lo));
            c.stroke(&arc(x, y, r * 0.78, ph + 3.0, ph + 4.8), lw, &Paint::solid(lo));
            c.fill(&circle(x - r * 0.38, y - r * 0.42, r * 0.26), &Paint::solid(gallery::rgba(&t.hi, 0.8)));
            continue;
        }
        let a = s.a;
        let b = head_of(s, p);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx.hypot(dy).max(1e-9);
        let (ux, uy) = (dx / l, dy / l);
        let (mut nx, mut ny) = (-uy, ux);
        if nx * LIGHT[0] + ny * LIGHT[1] < 0.0 { nx = -nx; ny = -ny; } // n points to the lit side
        let w = s.w;
        let sheen = 0.35 + 0.65 * (ux * LIGHT[1] - uy * LIGHT[0]).abs(); // stitches lying across the light catch it most
        let inset = (l * 0.3).min(w * 0.25);
        let a1 = [a[0] + ux * inset, a[1] + uy * inset];
        let b1 = [b[0] - ux * inset, b[1] - uy * inset];
        let seg = |p0: P, p1: P| { let mut q = Path::new(); q.move_to(p0[0] as f32, p0[1] as f32); q.line_to(p1[0] as f32, p1[1] as f32); q };
        c.stroke(&seg(a1, b1), w as f32, &Paint::solid(gallery::rgba(&t.base, 1.0)));
        // pinched where it dives into the holes
        c.stroke(&seg(a, b), (w * 0.55) as f32, &Paint::solid(gallery::rgba(&t.base, 1.0)));
        let shade = [a1[0] - nx * w * 0.32, a1[1] - ny * w * 0.32];
        let shade2 = [b1[0] - nx * w * 0.32, b1[1] - ny * w * 0.32];
        c.stroke(&seg(shade, shade2), (w * 0.32) as f32, &Paint::solid(gallery::rgba(&t.lo, 0.6)));
        // the twist: slanted grooves between the strands, and a glint on the crown of each twist
        let step = (w * 1.05).max(1.6);
        let n = (l / step).floor();
        if n > 0.0 {
            let mut path = Path::new();
            let mut k = 1.0;
            while k <= n {
                let m = k * step - step * 0.3;
                let (cx, cy) = (a[0] + ux * m, a[1] + uy * m);
                let (sx, sy) = ((nx - ux * 0.7) * w * 0.42, (ny - uy * 0.7) * w * 0.42);
                path.move_to((cx - sx) as f32, (cy - sy) as f32);
                path.line_to((cx + sx) as f32, (cy + sy) as f32);
                k += 1.0;
            }
            c.stroke(&path, (w * 0.16).max(0.45) as f32, &Paint::solid(gallery::rgba(&t.lo, 0.42)));
            let mut path = Path::new();
            let mut k = 0.0;
            while k < n {
                let m = k * step + step * 0.25;
                let (cx, cy) = (a[0] + ux * m + nx * w * 0.16, a[1] + uy * m + ny * w * 0.16);
                path.move_to((cx - ux * step * 0.22) as f32, (cy - uy * step * 0.22) as f32);
                path.line_to((cx + ux * step * 0.22) as f32, (cy + uy * step * 0.22) as f32);
                k += 1.0;
            }
            c.stroke(&path, (w * 0.22).max(0.45) as f32, &Paint::solid(gallery::rgba(&t.hi, 0.28 + 0.5 * sheen)));
        } else {
            let p0 = [a1[0] + nx * w * 0.16, a1[1] + ny * w * 0.16];
            let p1 = [b1[0] + nx * w * 0.16, b1[1] + ny * w * 0.16];
            c.stroke(&seg(p0, p1), (w * 0.25) as f32, &Paint::solid(gallery::rgba(&t.hi, 0.3 + 0.5 * sheen)));
        }
    }
}

// ---------------------------------------------------------------- stitch generators
pub fn knot(a: P, r: f64, c: &str) -> St { St { k: Kind::Knot, a, b: a, w: r, c: c.to_string(), t: 2.2 } }

/// STEM STITCH: each stitch goes forward a length and comes back up half a length behind, beside
/// the last, so the line twists like a rope. The slant is the tell.
pub fn stem_stitch(path: &[P], len: f64, w: f64, c: &str, seed: u32) -> Vec<St> {
    let l = gallery::poly_len(path);
    let n = ((l / (len * 0.5)).round() as usize).max(2);
    let s = gallery::resample(path, n + 2);
    let mut r = Rng::new(seed);
    let mut out = Vec::new();
    for i in 0..s.len().saturating_sub(2) {
        let a = s[i];
        let b = s[i + 2];
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx.hypot(dy).max(1e-9);
        let o = w * 0.28;
        out.push(flat(
            [a[0] - (dy / l) * o, a[1] + (dx / l) * o],
            [b[0] + (dy / l) * o * 0.6 + (r.next() - 0.5) * 0.4, b[1] - (dx / l) * o * 0.6 + (r.next() - 0.5) * 0.4],
            w, c, 0.9,
        ));
    }
    out
}

/// SPLIT STITCH: each stitch comes up through the middle of the last one, splitting its strands.
pub fn split_stitch(path: &[P], len: f64, w: f64, c: &str, closed: bool) -> Vec<St> {
    let mut pts = path.to_vec();
    if closed { pts.push(path[0]); }
    let l = gallery::poly_len(&pts);
    let n = ((l / (len * 0.7)).round() as usize).max(2);
    let s = gallery::resample(&pts, n + 1);
    let mut out = Vec::new();
    for i in 0..s.len().saturating_sub(1) {
        let a = if i > 0 { gallery::lerp_p(s[i - 1], s[i], 0.62) } else { s[0] };
        out.push(flat(a, s[i + 1], w, c, 0.9));
    }
    out
}

pub fn running_stitch(path: &[P], dash: f64, gap: f64, w: f64, c: &str) -> Vec<St> {
    let l = gallery::poly_len(path);
    let n = ((l / 1.5).round() as usize).max(2);
    let s = gallery::resample(path, n);
    let mut out = Vec::new();
    let (mut acc, mut on, mut start) = (0.0, true, s[0]);
    for i in 1..s.len() {
        acc += (s[i][0] - s[i - 1][0]).hypot(s[i][1] - s[i - 1][1]);
        if on && acc >= dash { out.push(flat(start, s[i], w, c, 0.8)); on = false; acc = 0.0; }
        else if !on && acc >= gap { start = s[i]; on = true; acc = 0.0; }
    }
    out
}

pub fn straight(a: P, b: P, w: f64, c: &str) -> St { flat(a, b, w, c, 1.0) }

/// SATIN along an axis: stitches laid ACROSS the axis, side by side, each from edge to edge.
/// `half(t)` is the half-width at t; `colour(t, side)` picks the thread. Long spans are split at the
/// axis the way an embroiderer would (a stitch longer than ~9 mm snags).
pub fn satin(axis: &[P], half: impl Fn(f64) -> f64, gap: f64, w: f64, colour: impl Fn(f64, i32) -> String, skew: f64, split: f64) -> Vec<St> {
    let l = gallery::poly_len(axis);
    let n = ((l / gap).round() as usize).max(2);
    let s = gallery::resample(axis, n);
    let mut out = Vec::new();
    for i in 0..n {
        let t = i as f64 / (n - 1) as f64;
        let p = s[i];
        let q = s[(i + 1).min(n - 1)];
        let pr = s[i.saturating_sub(1)];
        let (dx, dy) = (q[0] - pr[0], q[1] - pr[1]);
        let l = dx.hypot(dy).max(1e-9);
        let (ux, uy) = (dx / l, dy / l);
        let h = half(t);
        if h < 0.6 { continue; }
        let e1: P = [p[0] - uy * h + ux * skew * h, p[1] + ux * h + uy * skew * h];
        let e2: P = [p[0] + uy * h - ux * skew * h, p[1] - ux * h - uy * skew * h];
        if 2.0 * h > split {
            let mid = gallery::lerp_p(e1, e2, 0.5 + if i % 2 == 1 { 0.04 } else { -0.04 });
            out.push(flat(e1, mid, w, &colour(t, -1), 1.0));
            out.push(flat(mid, e2, w, &colour(t, 1), 1.0));
        } else {
            out.push(flat(e1, e2, w, &colour(t, 0), 1.0));
        }
    }
    out
}

/// FISHBONE / angled satin for a leaf: from the edge down to the midrib, slanting toward the tip,
/// alternating sides, so the leaf's two halves catch the light differently.
pub fn fishbone(mid: &[P], half: impl Fn(f64) -> f64, gap: f64, w: f64, colour: impl Fn(i32, f64) -> String) -> Vec<St> {
    let l = gallery::poly_len(mid);
    let n = ((l / gap).round() as usize).max(4);
    let s = gallery::resample(mid, n + 1);
    let mut out = Vec::new();
    let edge = |i: usize, side: i32| -> P {
        let j = i.min(n);
        let p = s[j];
        let q = s[(j + 1).min(n)];
        let pr = s[j.saturating_sub(1)];
        let (dx, dy) = (q[0] - pr[0], q[1] - pr[1]);
        let l = dx.hypot(dy).max(1e-9);
        let h = half(j as f64 / n as f64);
        [p[0] - (dy / l) * h * side as f64, p[1] + (dx / l) * h * side as f64]
    };
    for i in 0..n {
        for side in [-1i32, 1] {
            let t = i as f64 / n as f64;
            let a = edge(i + ((n as f64 * 0.14).round() as usize).max(1), side);
            if half((t + 0.14).min(1.0)) < 0.8 { continue; }
            out.push(flat(a, s[i], w, &colour(side, t), 1.0));
        }
    }
    out
}

/// LONG AND SHORT: rows from an edge toward a target, the first row alternating long and short,
/// later rows filling in between; each row's thread steps from colour A toward colour B.
pub fn long_short(edge: &[P], target: impl Fn(P) -> P, rows: usize, gap: f64, w: f64, ramp: &[&str], seed: u32) -> Vec<St> {
    let l = gallery::poly_len(edge);
    let n = ((l / gap).round() as usize).max(3);
    let s = gallery::resample(edge, n);
    let mut r = Rng::new(seed);
    let mut out = Vec::new();
    for row in 0..rows {
        for i in 0..n {
            let e = s[i];
            let tgt = target(e);
            let jitter = (r.next() - 0.5) * 0.12;
            let long_one = (i + row) % 2 == 0;
            let f0 = if row == 0 { 0.0 } else { (row as f64 - if long_one { 0.35 } else { 0.1 }) / rows as f64 + jitter * 0.3 };
            let f1 = if row == rows - 1 { 1.0 } else { (row as f64 + 1.0 + if long_one { 0.2 } else { -0.15 }) / rows as f64 + jitter };
            let pick = gallery::clamp((row as f64 + (r.next() - 0.5) * 1.1) / (rows.max(2) - 1) as f64, 0.0, 1.0);
            let c = ramp[(pick * (ramp.len() - 1) as f64).round() as usize];
            out.push(flat(gallery::lerp_p(e, tgt, gallery::clamp(f0, 0.0, 1.0)), gallery::lerp_p(e, tgt, gallery::clamp(f1, 0.0, 1.0)), w, c, 1.0));
        }
    }
    out
}

/// a packed French-knot fill of a disc (or ellipse), colour by position
pub fn knots(cx: f64, cy: f64, rx: f64, ry: f64, r0: f64, colour: impl Fn(f64, f64) -> String, seed: u32) -> Vec<St> {
    let mut r = Rng::new(seed);
    let mut out = Vec::new();
    let step = r0 * 1.7;
    let mut y = -ry;
    while y <= ry {
        let mut x = -rx;
        while x <= rx {
            let row = ((y + ry) / (step * 0.87)).round();
            let px = x + ((row as i64 % 2) as f64) * step / 2.0 + (r.next() - 0.5) * r0 * 0.5;
            let py = y + (r.next() - 0.5) * r0 * 0.5;
            if (px / rx).powi(2) + (py / ry).powi(2) > 1.0 { x += step; continue; }
            let rad = r0 * (0.9 + r.next() * 0.2);
            out.push(knot([cx + px, cy + py], rad, &colour(px / rx, py / ry)));
            x += step;
        }
        y += step * 0.87;
    }
    out
}

// ---------------------------------------------------------------- the plate
/// The driver plate: a linen ground and one subject that exercises every generator, then the shadow
/// pass and the thread pass over the whole run. Same calls, same order as
/// `harness/kits/embroidery.ts`, which is the 0.18.0 reference this is measured against.
fn draw(c: &mut Canvas) {
    let w = c.size().0 as f64;
    let h = c.size().1 as f64;
    linen(c, 3.2, [244.0, 239.0, 226.0]);
    let sine = |t: f64| (std::f64::consts::PI * t.clamp(0.0, 1.0)).sin();
    let mut sts: Vec<St> = Vec::new();
    // border: running stitch round the plate
    let inset = 60.0 * w / 1080.0;
    sts.extend(running_stitch(&[[inset, inset], [w - inset, inset], [w - inset, h - inset], [inset, h - inset], [inset, inset]], 18.0, 12.0, 5.0, "#8a93a8"));
    // stem: a wavy line up the middle
    let stem = gallery::smooth(&[[540.0, 900.0], [566.0, 780.0], [512.0, 660.0], [548.0, 560.0], [540.0, 500.0]], false, 16);
    sts.extend(stem_stitch(&stem, 24.0, 10.0, "#4e6b3c", 71));
    // two fishbone leaves off the stem
    sts.extend(fishbone(&[[540.0, 800.0], [455.0, 740.0], [408.0, 676.0]], |t| 32.0 * sine(t), 6.5, 9.0, |side, _t| if side < 0 { "#5f7f47".to_string() } else { "#3d5730".to_string() }));
    sts.extend(fishbone(&[[546.0, 700.0], [632.0, 640.0], [676.0, 578.0]], |t| 32.0 * sine(t), 6.5, 9.0, |side, _t| if side < 0 { "#5f7f47".to_string() } else { "#3d5730".to_string() }));
    // a satin petal, stitches laid across the axis
    sts.extend(satin(&[[540.0, 500.0], [540.0, 430.0]], |t| 62.0 * sine(t).powf(0.7), 5.0, 10.0, |_t, side| if side < 0 { "#c0503a".to_string() } else { "#a03a28".to_string() }, 0.35, 26.0));
    // a long-and-short shaded band, one thread colour stepping into the next
    sts.extend(long_short(&[[640.0, 880.0], [700.0, 880.0], [760.0, 880.0], [820.0, 880.0]], |p| [p[0], 780.0], 6, 12.0, 8.0, &["#7d9440", "#9aa83c", "#c2b13a", "#d9b544"], 91));
    // a split-stitch curve
    sts.extend(split_stitch(&gallery::smooth(&[[760.0, 300.0], [860.0, 380.0], [820.0, 470.0], [900.0, 540.0]], false, 12), 22.0, 9.0, "#6b4a7a", false));
    // a French-knot berry
    sts.extend(knots(300.0, 300.0, 92.0, 92.0, 11.0, |_u, v| if v < 0.0 { "#c9662a".to_string() } else { "#a84a1e".to_string() }, 33));
    draw_shadows(c, &sts, 1.0);
    draw_threads(c, &sts, 1.0);
}

pub fn plates() -> usize { 1 }

pub fn manifest() -> &'static [(&'static str, &'static str)] {
    &[("embroidery", "thread on linen: stem, split, running, satin, fishbone, long-and-short and French-knot stitches, with the shadow and thread passes")]
}

/// One RGB frame. The design is 1080x1080 (the size its reference still was rendered at); any other
/// size is the same picture resampled, so a check at 1080x1080 compares pixel for pixel.
pub fn plate(w: usize, h: usize, _t: f32, _probe: bool) -> Vec<u8> {
    const S: usize = 1080;
    let mut c = Canvas::new(S, S);
    draw(&mut c);
    let mut rgb = vec![0u8; S * S * 3];
    crate::canvas::snap_plate(&c);
    c.compose_into(&mut rgb);
    if (w, h) == (S, S) { return rgb; }
    let mut out = vec![0u8; w * h * 3];
    for y in 0..h {
        let sy = (y as f64 + 0.5) * S as f64 / h as f64 - 0.5;
        let y0 = sy.floor().max(0.0) as usize;
        let y1 = (y0 + 1).min(S - 1);
        let fy = (sy - y0 as f64).clamp(0.0, 1.0);
        for x in 0..w {
            let sx = (x as f64 + 0.5) * S as f64 / w as f64 - 0.5;
            let x0 = sx.floor().max(0.0) as usize;
            let x1 = (x0 + 1).min(S - 1);
            let fx = (sx - x0 as f64).clamp(0.0, 1.0);
            for ch in 0..3 {
                let p = |xx: usize, yy: usize| rgb[(yy * S + xx) * 3 + ch] as f64;
                let top = p(x0, y0) + (p(x1, y0) - p(x0, y0)) * fx;
                let bot = p(x0, y1) + (p(x1, y1) - p(x0, y1)) * fx;
                out[(y * w + x) * 3 + ch] = (top + (bot - top) * fy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}
