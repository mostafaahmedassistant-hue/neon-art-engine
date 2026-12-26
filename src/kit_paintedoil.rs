// kit_paintedoil: the oil-paint kit, ported from the engine's `paintedOilKit.ts` (132 lines). What oil
// paint needs that the core does not have: a canvas-weave tile, a loaded flat bristle stroke with
// ridged edges and relief, and a region filler that lays strokes along a form's direction field with
// the colour the light model asks for at each end. The numbers are the engine's, copied.
use crate::canvas::{Blend, Canvas, Paint};
use crate::gallery::{self, mix, resample, smooth, P};
use crate::texpass::{Noise, Rng};

pub const KIT: &str = "paintedoil";

const WEAVE: f64 = 34.0;
const THREADS: f64 = 10.0;

/// Plain-weave linen: warp and weft threads ~3.4 px apart, each crossing a small rounded bump, the
/// thread over on top alternating. A multiply tile (1 = thread top, darker in the valleys).
pub fn weave_tile(scale: f64) -> (Vec<u8>, usize, usize) {
    let n = (WEAVE * scale).round() as usize;
    let mut noise = Noise::new();
    let cell = WEAVE / THREADS;
    let mut out = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let (lx, ly) = (x as f64 / scale, y as f64 / scale);
            let i = (lx / cell).floor();
            let j = (ly / cell).floor();
            let (fx, fy) = (lx / cell - i, ly / cell - j);
            let warp_over = ((i + j) as i64) % 2 == 0;
            let slub = noise.fractal(71, lx, ly, 0.06, 0.02, 2, WEAVE) * 0.5
                + noise.fractal(72, lx, ly, 0.02, 0.06, 2, WEAVE) * 0.5;
            let across = if warp_over { fx } else { fy };
            let along = if warp_over { fy } else { fx };
            let round = (std::f64::consts::PI * (across * 1.08 - 0.04).max(0.0).min(1.0)).sin();
            let bump = 0.72 + 0.28 * (std::f64::consts::PI * along).sin();
            let mut v = 0.62 + 0.38 * round.max(0.0).powf(0.6) * bump;
            v += (if warp_over { -0.06 } else { 0.06 }) * (fx - 0.5);
            v *= 0.92 + 0.12 * slub;
            let g = (255.0 * v.max(0.0).min(1.0)).round() as u8;
            let k = (y * n + x) * 4;
            out[k] = g;
            out[k + 1] = (g as f64 * 0.985).round() as u8;
            out[k + 2] = (g as f64 * 0.95).round() as u8;
            out[k + 3] = 255;
        }
    }
    (out, n, n)
}

/// the canvas weave, multiplied over the whole surface
pub fn weave(c: &mut Canvas, alpha: f32, scale: f64) {
    let (tile, tw, th) = weave_tile(scale);
    c.pattern_tiled(&tile, tw, th, alpha, Blend::Multiply);
}

// ---------------------------------------------------------------- the bristle stroke
/// window light, from the left and a little above
pub const LIGHT: P = [-0.9, -0.44];
const LIFT: &str = "#fff3dc";
const SINK: &str = "#1b0f08";

pub fn lighten(c: &str, k: f64) -> String { mix(c, LIFT, k.max(0.0).min(1.0)) }
pub fn darken(c: &str, k: f64) -> String { mix(c, SINK, k.max(0.0).min(1.0)) }

pub struct OStroke {
    pub ctrl: Vec<P>,
    pub w: f64,
    pub c0: String,
    pub c1: Option<String>,
    pub load: f64,
    pub dry: f64,
    pub impasto: f64,
    pub alpha: f64,
    pub jit: f64,
    pub soft: f64,
    pub seed: u32,
}

impl OStroke {
    pub fn new(ctrl: Vec<P>, w: f64, c0: &str, seed: u32) -> OStroke {
        OStroke { ctrl, w, c0: c0.into(), c1: None, load: 1.0, dry: 0.35, impasto: 0.3, alpha: 1.0, jit: 0.14, soft: 0.1, seed }
    }
}

/// progress < 1 lays the first part of the stroke only: the brush is still travelling
pub fn oil_stroke(c: &mut Canvas, s: &OStroke, travel: f64) {
    if travel <= 0.0 { return; }
    let c1 = s.c1.clone().unwrap_or_else(|| s.c0.clone());
    let mut r = Rng::new(s.seed.wrapping_mul(13).wrapping_add(5));
    let sm = smooth(&s.ctrl, false, 8);
    let len = gallery::poly_len(&sm);
    let n = ((len / 2.2).round() as usize).max(5);
    let pts = resample(&sm, n);
    let last = ((n - 1) as f64 * travel).round().max(1.0).min((n - 1) as f64) as usize;
    let mut nr: Vec<P> = Vec::with_capacity(n);
    for i in 0..n {
        let a = pts[i.saturating_sub(1)];
        let b = pts[(i + 1).min(n - 1)];
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx.hypot(dy);
        let l = if l == 0.0 { 1.0 } else { l };
        nr.push([-dy / l, dx / l]);
    }
    let nb = ((s.w / 2.3).round() as usize).max(5).min(26);
    let prof = |t: f64| -> f64 {
        let base = if t < 0.08 { 0.9 + 1.4 * t } else if t > 0.8 { 1.0 - (t - 0.8) * 1.4 } else { 1.0 };
        base * (1.0 + 0.05 * (t * 9.0 + s.seed as f64).sin())
    };
    let at = |i: usize, u: f64| -> P {
        let w = s.w * prof(i as f64 / (n - 1) as f64);
        [pts[i][0] + nr[i][0] * (u * w) / 2.0, pts[i][1] + nr[i][1] * (u * w) / 2.0]
    };
    struct Hair { u: f64, tone: f64, load: f64, end: f64, start: f64 }
    let mut hairs: Vec<Hair> = Vec::with_capacity(nb);
    for b in 0..nb {
        let u = -1.0 + (2.0 * (b as f64 + 0.5)) / nb as f64 + (r.next() - 0.5) * (0.8 / nb as f64);
        hairs.push(Hair {
            u,
            tone: (r.next() - 0.5) * s.jit,
            load: s.load * (0.85 + 0.3 * r.next()),
            end: 1.0 - r.next() * 0.1,
            start: s.soft * r.next() * (0.35 + 0.65 * u.abs()),
        });
    }
    let has = |h: &Hair, hi: usize, i: usize, noise: &mut Noise| -> bool {
        let t = i as f64 / (n - 1) as f64;
        if t > h.end || t < h.start { return false; }
        let rem = h.load - s.dry * t * (1.0 + 0.5 * h.u.abs());
        rem * 1.6 > noise.fractal((s.seed as i64) * 7 + hi as i64, t * len * 0.05, hi as f64 * 0.9, 1.0, 1.0, 2, 0.0) + 0.1
    };
    let mut noise = Noise::new();
    let thin = s.alpha < 1.0;
    if thin { c.push_group(s.alpha as f32); }
    let body = |c: &mut Canvas, flat: Option<String>, noise: &mut Noise| {
        for hi in 0..nb {
            let h = &hairs[hi];
            let mut run: Vec<usize> = Vec::new();
            let mut flush = |c: &mut Canvas, run: &mut Vec<usize>| {
                let mut a = 0;
                while a + 1 < run.len() {
                    let seg = &run[a..(run.len()).min(a + 6)];
                    let mid = seg[seg.len() / 2];
                    let t = mid as f64 / (n - 1) as f64;
                    let base = mix(&s.c0, &c1, (t * 1.15).max(0.0).min(1.0));
                    let col = match &flat {
                        Some(f) => f.clone(),
                        None => if h.tone > 0.0 { lighten(&base, h.tone) } else { darken(&base, -h.tone) },
                    };
                    let lw = (0.8f64).max((s.w * prof(t)) / nb as f64 * 1.9);
                    let mut path = crate::canvas::Path::new();
                    for (k, i) in seg.iter().enumerate() {
                        let p = at(*i, h.u);
                        if k == 0 { path.move_to(p[0] as f32, p[1] as f32); } else { path.line_to(p[0] as f32, p[1] as f32); }
                    }
                    c.stroke(&path, lw as f32, &Paint::solid(gallery::rgba(&col, 1.0)));
                    a += 5;
                }
                run.clear();
            };
            for i in 0..=last {
                if has(h, hi, i, noise) { run.push(i); } else { flush(c, &mut run); }
            }
            flush(c, &mut run);
        }
    };
    if thin {
        body(c, None, &mut noise);
        c.pop_group();
    } else {
        if s.impasto > 0.5 {
            c.save();
            c.translate((0.9 * s.impasto) as f32, (0.8 * s.impasto) as f32);
            c.push_group((0.16 * s.impasto) as f32);
            body(c, Some(darken(&s.c0, 0.7)), &mut noise);
            c.pop_group();
            c.restore();
        }
        body(c, None, &mut noise);
    }
    if s.impasto <= 0.05 { return; }
    // the ridges: paint shoved to both edges of the brush; the edge turned to the window catches light
    for side in [-1.0f64, 1.0] {
        let hi = if side < 0.0 { 0 } else { nb - 1 };
        let h = &hairs[hi];
        let mut run: Vec<usize> = Vec::new();
        let mut flush = |c: &mut Canvas, run: &mut Vec<usize>| {
            let mut a = 0;
            while a + 1 < run.len() {
                let seg = &run[a..(run.len()).min(a + 6)];
                let i0 = seg[seg.len() / 2];
                let t = i0 as f64 / (n - 1) as f64;
                let base = mix(&s.c0, &c1, (t * 1.15).max(0.0).min(1.0));
                let lit = nr[i0][0] * side * LIGHT[0] + nr[i0][1] * side * LIGHT[1] > 0.0;
                let col = if lit { lighten(&base, 0.22 + 0.35 * s.impasto) } else { darken(&base, 0.25 + 0.3 * s.impasto) };
                let al = (0.35 + 0.6 * s.impasto).max(0.0).min(1.0);
                let lw = 0.9 + 1.1 * s.impasto;
                let mut path = crate::canvas::Path::new();
                for (k, i) in seg.iter().enumerate() {
                    let p = at(*i, side * 0.94);
                    if k == 0 { path.move_to(p[0] as f32, p[1] as f32); } else { path.line_to(p[0] as f32, p[1] as f32); }
                }
                c.stroke(&path, lw as f32, &Paint::solid(gallery::rgba(&col, al)));
                a += 5;
            }
            run.clear();
        };
        for i in 0..=last {
            if has(h, hi, i, &mut noise) { run.push(i); } else { flush(c, &mut run); }
        }
        flush(c, &mut run);
    }
    // bristle grooves down the middle
    let grooves = 2 + (s.impasto * 3.0).round() as usize;
    for _ in 0..grooves {
        let u = -0.7 + r.next() * 1.4;
        let i0 = (r.next() * 0.3 * last as f64) as usize;
        let i1 = (i0 + (last as f64 * (0.3 + r.next() * 0.6)).round() as usize).min(last);
        let al = (0.18 + 0.3 * s.impasto).max(0.0).min(1.0);
        for (col, uu) in [(darken(&s.c0, 0.35), u), (lighten(&s.c0, 0.3), u - 0.09)] {
            let mut path = crate::canvas::Path::new();
            for (k, i) in (i0..=i1).enumerate() {
                let p = at(i, uu);
                if k == 0 { path.move_to(p[0] as f32, p[1] as f32); } else { path.line_to(p[0] as f32, p[1] as f32); }
            }
            c.stroke(&path, 0.7, &Paint::solid(gallery::rgba(&col, al)));
        }
    }
    // where the brush lifted the paint piles up across the stroke end
    if travel >= 1.0 && s.impasto > 0.25 {
        let i = (last as f64 * 0.97).round() as usize;
        let a = at(i, -0.85);
        let b = at(i, 0.85);
        let m = [
            (a[0] + b[0]) / 2.0 + (pts[i][0] - pts[i.saturating_sub(3)][0]) * 0.6,
            (a[1] + b[1]) / 2.0 + (pts[i][1] - pts[i.saturating_sub(3)][1]) * 0.6,
        ];
        let al = (0.45 * s.impasto).max(0.0).min(1.0);
        let mut path = crate::canvas::Path::new();
        path.move_to(a[0] as f32, a[1] as f32);
        path.quad_to(m[0] as f32, m[1] as f32, b[0] as f32, b[1] as f32);
        c.stroke(&path, (1.2 + s.impasto) as f32, &Paint::solid(gallery::rgba(&lighten(&c1, 0.35), al)));
    }
}

// ---------------------------------------------------------------- filling a region with strokes
pub struct Pass<'a> {
    pub region: Vec<P>,
    pub step: f64,
    pub len: f64,
    pub w: f64,
    pub dir: &'a dyn Fn(f64, f64) -> f64,
    pub color: &'a dyn Fn(f64, f64) -> Option<String>,
    pub seed: u32,
    pub load: Option<f64>,
    pub dry: Option<f64>,
    pub impasto: Option<f64>,
    pub bend: Option<f64>,
    pub sweep: Option<f64>,
    pub jit: Option<f64>,
    pub soft: Option<f64>,
}

/// the staggered grid of strokes that fills a region, sorted by the sweep key so the painter's
/// order reads across the area rather than down it
pub fn fill(p: &Pass) -> Vec<OStroke> {
    let b = gallery::bounds(&p.region);
    let mut r = Rng::new(p.seed);
    let sw = p.sweep.unwrap_or(0.35);
    let mut out: Vec<(OStroke, f64)> = Vec::new();
    let mut y = b[1];
    while y <= b[3] {
        let mut x = b[0] - ((y / p.step).round() as i64 % 2) as f64 * p.step / 2.0;
        while x <= b[2] {
            let px = x + (r.next() - 0.5) * p.step * 0.9;
            let py = y + (r.next() - 0.5) * p.step * 0.9;
            let jl = r.next();
            let jb = r.next();
            let ja = r.next();
            if !gallery::inside(&p.region, px, py) { x += p.step; continue; }
            let a = (p.dir)(px, py) + (ja - 0.5) * 0.25;
            let l = p.len * (0.75 + 0.5 * jl);
            let (dx, dy) = (a.cos(), a.sin());
            let bend = (jb - 0.5) * p.bend.unwrap_or(0.18) * l;
            let ctrl = vec![
                [px - (dx * l) / 2.0, py - (dy * l) / 2.0],
                [px - dy * bend, py + dx * bend],
                [px + (dx * l) / 2.0, py + (dy * l) / 2.0],
            ];
            let p0 = ctrl[0];
            let p2 = ctrl[ctrl.len() - 1];
            let c0 = (p.color)(p0[0], p0[1]).or_else(|| (p.color)(px, py));
            let c1 = (p.color)(p2[0], p2[1]).or_else(|| c0.clone());
            let here = (p.color)(px, py);
            if c0.is_none() || here.is_none() { x += p.step; continue; }
            let mut s = OStroke::new(ctrl, p.w * (0.85 + 0.3 * r.next()), &c0.unwrap(), p.seed.wrapping_mul(1000).wrapping_add(out.len() as u32));
            s.c1 = c1;
            s.load = p.load.unwrap_or(1.0);
            s.dry = p.dry.unwrap_or(0.35);
            s.impasto = p.impasto.unwrap_or(0.3);
            s.jit = p.jit.unwrap_or(0.14);
            s.soft = p.soft.unwrap_or(0.1);
            let k = px * sw.cos() + py * sw.sin() + (r.next() - 0.5) * p.step * 3.0;
            out.push((s, k));
            x += p.step;
        }
        y += p.step * 0.86;
    }
    out.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    out.into_iter().map(|(s, _)| s).collect()
}

// ---------------------------------------------------------------- the plate
/// One RGB frame of this kit at time `t`, for `--kit paintedoil`.
///
/// This draws the kit itself - the weave, a toned ground, and three shapes filled with bristle
/// strokes - not the engine's paintedOil film scene, which lives in `paintedOil.ts` and is a film
/// rather than a kit. Until that scene is ported, a plate here is the kit's own demonstration and is
/// not comparable pixel for pixel with a frame of the film.
pub fn plate(w: usize, h: usize, t: f32, _probe: bool) -> Vec<u8> {
    let mut c = Canvas::new(w, h);
    let s = w as f64 / 1080.0;
    c.clear([0.16, 0.11, 0.07, 1.0]);
    // the toned ground: one pass of big bristle strokes, dark umber into the top
    let ground = OStroke {
        ctrl: vec![[-60.0 * s, h as f64 * 0.30], [w as f64 * 0.5, h as f64 * 0.22], [w as f64 + 60.0 * s, h as f64 * 0.34]],
        w: 210.0 * s, c0: "#4a3222".into(), c1: Some("#2b1c12".into()), load: 1.0, dry: 0.25,
        impasto: 0.35, alpha: 1.0, jit: 0.16, soft: 0.12, seed: 11,
    };
    oil_stroke(&mut c, &ground, 1.0);
    // a table plane, warmer and lighter
    let table = OStroke {
        ctrl: vec![[-40.0 * s, h as f64 * 0.78], [w as f64 * 0.55, h as f64 * 0.74], [w as f64 + 40.0 * s, h as f64 * 0.80]],
        w: 190.0 * s, c0: "#a97a45".into(), c1: Some("#8a5f34".into()), load: 1.0, dry: 0.3,
        impasto: 0.3, alpha: 1.0, jit: 0.15, soft: 0.1, seed: 12,
    };
    oil_stroke(&mut c, &table, 1.0);
    // three filled shapes, each a patch of strokes laid along its own direction field
    let shapes: [([f64; 4], &str, &str); 3] = [
        ([0.30, 0.42, 0.52, 0.72], "#b8471f", "#8d2f14"),
        ([0.16, 0.62, 0.34, 0.86], "#7f9b3e", "#5d7329"),
        ([0.46, 0.74, 0.62, 0.92], "#93b04a", "#6d8531"),
    ];
    for (i, (bx, c_lo, c_hi)) in shapes.iter().enumerate() {
        let x0 = bx[0] * w as f64;
        let y0 = bx[1] * h as f64;
        let x1 = bx[2] * w as f64;
        let y1 = bx[3] * h as f64;
        let region = gallery::blob((x0 + x1) / 2.0, (y0 + y1) / 2.0, (x1 - x0) / 2.0, (y1 - y0) / 2.0, 30 + i as u32, 0.06, 18, 0.0);
        let lo = c_lo.to_string();
        let hi = c_hi.to_string();
        let dirf = move |_x: f64, _y: f64| 0.06;
        let colf = move |x: f64, y: f64| {
            let k = ((x / w as f64) * 0.6 + (y / h as f64) * 0.4).max(0.0).min(1.0);
            Some(mix(&lo, &hi, k))
        };
        let pass = Pass {
            region, step: 13.0 * s, len: 62.0 * s, w: 15.0 * s, dir: &dirf, color: &colf,
            seed: 40 + i as u32, load: Some(1.0), dry: Some(0.3), impasto: Some(0.45),
            bend: Some(0.2), sweep: Some(0.35), jit: Some(0.16), soft: Some(0.12),
        };
        let strokes = fill(&pass);
        // the film's own plan drives each stroke's travel; a plate has no plan, so the whole region is
        // laid once t passes the fill's beat rather than inventing a per-stroke schedule
        let travel = ((t as f64) * 2.0).max(0.0).min(1.0);
        for st in strokes.iter() { oil_stroke(&mut c, st, travel); }
    }
    weave(&mut c, 0.35, s);
    // the state-balance check reads this: a plate that leaves a clip, a blend mode or a group open
    // would leak into whatever the next draw is, so every plate reports its own final state
    crate::canvas::snap_plate(&c);
    let mut rgb = vec![255u8; w * h * 3];
    c.compose_into(&mut rgb);
    rgb
}

pub fn plates() -> usize { 1 }
pub fn manifest() -> &'static [(&'static str, &'static str)] {
    &[
        ("weave", "plain-weave linen tile, multiplied over the surface"),
        ("oil_stroke", "a loaded bristle stroke with relief, edge ridges and grooves"),
        ("fill", "a region filled with strokes along its direction field"),
    ]
}
