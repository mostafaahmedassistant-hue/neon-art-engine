//! kit_dreamglaze.rs: the dream-glaze kit, ported from the engine's `dreamGlazeKit.ts` (0.18.0,
//! 174 lines). Resin-thinned oil glazes laid with a very small brush: no visible stroke, every edge
//! hard, one low sun. The kit is ONLY the technique: noise and colour, the sun, height-field forms
//! and the two passes that turn them into paint, cast shadows walked across the heights, the linen
//! surface. It holds no subject.
//!
//! Ported whole: the noise (hash2/vnoise/fbm), linear-light colour and ramps, `curve`/`near`,
//! `tube`/`ball` forms, `raise` (heights, coverage, hollows), `sunlight` (sunAt's shadow walk and
//! light's diffuse+sky+bounce+spec), `paintForms`, and `surface`. The film gestures (`rows`, `laid`,
//! `workPlan`, `workUp`) are the recorder's clock, not a still's, so the plate does not use them;
//! `wav`/`rows` are ported for the scenes that need them.
//!
//! NAMED DUPLICATE: the engine's dreamGlazeKit imports `weave` from `paintedOilKit.ts`, and a
//! cross-kit import is a merge hazard (if paintedOil's file changes shape this kit breaks silently).
//! `weave()` below is a deliberate local duplicate of `src/kit_paintedoil.rs`'s. Collapse at merge
//! time - and COMPARE THE TWO BEFORE DELETING EITHER, because a weave off by one unit of phase
//! looks identical and is not.
use crate::canvas::{Blend, Canvas, Paint, Path};
use crate::gallery::{self as gl, P};
use crate::texpass;

pub const KIT: &str = "dreamglaze";

pub fn plates() -> usize { 1 }

pub fn manifest() -> &'static [(&'static str, &'static str)] {
    &[
        ("plate", "a glaze study: a clay column and a stone ball standing on a ground under one low sun, laid in shadow and worked up to the light, on linen"),
        ("raise", "raise(): every form's edge distance, height, surface coordinates and material, the highest height per pixel, and the hollows round each form"),
        ("sun", "sunlight(): one sun - sunAt walks toward it across the heights for the cast shadow, light() adds diffuse, sky, bounce and the wet highlight"),
        ("surface", "surface(): the linen weave and a paper pass over everything, and the corners a little sunk as old varnish does"),
    ]
}

pub type C3 = [f64; 3];

pub fn cl(v: f64, a: f64, b: f64) -> f64 { if v < a { a } else if v > b { b } else { v } }
pub fn sm(a: f64, b: f64, x: f64) -> f64 { let t = cl((x - a) / (b - a), 0.0, 1.0); t * t * (3.0 - 2.0 * t) }
pub fn gauss2(du: f64, dv: f64, su: f64, sv: f64) -> f64 { (-(du * du) / (su * su) - (dv * dv) / (sv * sv)).exp() }

// ---------------------------------------------------------------- noise (pure arithmetic)
pub fn hash2(ix: i32, iy: i32, seed: i32) -> f64 {
    let mut h = (ix.wrapping_mul(374761393)) ^ (iy.wrapping_mul(668265263)) ^ (seed.wrapping_add(1).wrapping_mul(1442695041));
    h = (h ^ ((h as u32 >> 13) as i32)).wrapping_mul(1274126177);
    (((h ^ ((h as u32 >> 16) as i32)) as u32) as f64) / 4294967296.0
}

pub fn vnoise(x: f64, y: f64, seed: i32) -> f64 {
    let x0 = x.floor();
    let y0 = y.floor();
    let (fx, fy) = (x - x0, y - y0);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let (xi, yi) = (x0 as i32, y0 as i32);
    let a = hash2(xi, yi, seed);
    let b = hash2(xi + 1, yi, seed);
    let c = hash2(xi, yi + 1, seed);
    let d = hash2(xi + 1, yi + 1, seed);
    a + (b - a) * sx + (c - a + (a - b - c + d) * sx) * sy
}

pub fn fbm(x: f64, y: f64, oct: u32, seed: i32) -> f64 {
    let (mut s, mut a, mut n) = (0.0, 0.5, 0.0);
    let (mut x, mut y) = (x, y);
    for o in 0..oct {
        s += vnoise(x, y, seed + o as i32 * 17) * a;
        n += a;
        a *= 0.5;
        x *= 2.03;
        y *= 2.03;
    }
    s / n
}

// ---------------------------------------------------------------- colour
pub fn hex(h: &str) -> C3 {
    let v = |i: usize| u8::from_str_radix(h.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0) as f64;
    [v(1), v(3), v(5)]
}
pub fn lin(h: &str) -> C3 { let c = hex(h); [(c[0] / 255.0).powf(2.2), (c[1] / 255.0).powf(2.2), (c[2] / 255.0).powf(2.2)] }
pub fn ramp(stops: &[(f64, C3)], t: f64) -> C3 {
    if t <= stops[0].0 { return stops[0].1; }
    for w in stops.windows(2) {
        let (t0, a) = w[0];
        let (t1, b) = w[1];
        if t <= t1 {
            let f = (t - t0) / (t1 - t0);
            return [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f];
        }
    }
    stops[stops.len() - 1].1
}

// ---------------------------------------------------------------- heights, and the one sun
pub struct Bufs { pub dw: usize, pub dh: usize, pub s: f64, pub hg: Vec<f32>, pub ag: Vec<f32>, pub hb: Vec<f32> }

pub fn h_at(b: &Bufs, x: f64, y: f64) -> f64 {
    let ix = (x * b.s) as i64;
    let iy = (y * b.s) as i64;
    if ix < 0 || iy < 0 || ix >= b.dw as i64 || iy >= b.dh as i64 { return -1e9; }
    b.hg[iy as usize * b.dw + ix as usize] as f64
}

pub struct Sun { pub lw: [f64; 3], pub ls: [f64; 3], ldx: f64, ldy: f64, rise: f64, hv: [f64; 3], sun: C3, sky: C3, bounce: C3 }

impl Sun {
    /// `to_sun` points at it in world space (x right, y up, z into the picture).
    pub fn new(to_sun: [f64; 3]) -> Sun {
        let n3 = |v: [f64; 3]| { let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt(); [v[0] / l, v[1] / l, v[2] / l] };
        let lw = n3(to_sun);
        let ls = [lw[0], -lw[1], -lw[2]];
        let lxy = (ls[0] * ls[0] + ls[1] * ls[1]).sqrt();
        let hv = n3([ls[0], ls[1], ls[2] + 1.0]);
        Sun { lw, ls, ldx: ls[0] / lxy, ldy: ls[1] / lxy, rise: ls[2] / lxy, hv, sun: [1.3, 1.1, 0.8], sky: [0.3, 0.44, 0.8], bounce: [0.85, 0.46, 0.18] }
    }
    /// Is the sun hidden from this point by anything nearer the eye? Walk toward it across the heights.
    pub fn sun_at(&self, b: &Bufs, x: f64, y: f64, h: f64) -> f64 {
        let mut occ = 0.0f64;
        for k in 1..=70 {
            let d = k as f64 * 2.6;
            let hs = h_at(b, x + self.ldx * d, y + self.ldy * d);
            if hs > -1e8 {
                let o = (hs - (h + self.rise * d + 2.0)) / (d * 0.5 + 7.0);
                if o > occ {
                    occ = o;
                    if occ >= 1.0 { break; }
                }
            }
        }
        1.0 - cl(occ, 0.0, 1.0)
    }
    pub fn light(&self, al: C3, nx: f64, ny: f64, nz: f64, sh: f64, ao: f64, spec: f64, gloss: f64) -> C3 {
        let dif = (nx * self.ls[0] + ny * self.ls[1] + nz * self.ls[2]).max(0.0) * sh;
        let skyk = (0.5 - 0.5 * ny) * ao;
        let bnc = (0.5 + 0.5 * ny) * ao;
        let sp = spec * (nx * self.hv[0] + ny * self.hv[1] + nz * self.hv[2]).max(0.0).powf(gloss) * sh;
        let mut out = [0.0; 3];
        for i in 0..3 {
            out[i] = al[i] * (self.sun[i] * dif + self.sky[i] * 0.36 * skyk + self.bounce[i] * 0.34 * bnc) + sp * self.sun[i];
        }
        out
    }
}

// ---------------------------------------------------------------- curves: a centre line with a radius
pub struct Curve { pub x: Vec<f64>, pub y: Vec<f64>, pub r: Vec<f64>, pub s: Vec<f64>, pub k: Vec<f64>, pub n: usize }

pub fn curve(cp: &[[f64; 3]], per: usize) -> Curve {
    let mut xs: Vec<f64> = Vec::new();
    let mut ys: Vec<f64> = Vec::new();
    let mut rs: Vec<f64> = Vec::new();
    let g = |i: i64| cp[(i.max(0).min(cp.len() as i64 - 1)) as usize];
    for i in 0..cp.len().saturating_sub(1) {
        for j in 0..per {
            let t = j as f64 / per as f64;
            let (p0, p1, p2, p3) = (g(i as i64 - 1), g(i as i64), g(i as i64 + 1), g(i as i64 + 2));
            let cr = |k: usize| 0.5 * (2.0 * p1[k] + (-p0[k] + p2[k]) * t + (2.0 * p0[k] - 5.0 * p1[k] + 4.0 * p2[k] - p3[k]) * t * t + (-p0[k] + 3.0 * p1[k] - 3.0 * p2[k] + p3[k]) * t * t * t);
            xs.push(cr(0));
            ys.push(cr(1));
            rs.push(cr(2));
        }
    }
    let e = cp[cp.len() - 1];
    xs.push(e[0]);
    ys.push(e[1]);
    rs.push(e[2]);
    let n = xs.len();
    let mut s = vec![0.0; n];
    let mut k = vec![0.0; n];
    for i in 1..n { s[i] = s[i - 1] + (xs[i] - xs[i - 1]).hypot(ys[i] - ys[i - 1]); }
    for i in 1..n.saturating_sub(1) {
        let a1 = (ys[i] - ys[i - 1]).atan2(xs[i] - xs[i - 1]);
        let a2 = (ys[i + 1] - ys[i]).atan2(xs[i + 1] - xs[i]);
        let mut d = a2 - a1;
        while d > std::f64::consts::PI { d -= 2.0 * std::f64::consts::PI; }
        while d < -std::f64::consts::PI { d += 2.0 * std::f64::consts::PI; }
        k[i] = d / ((s[i + 1] - s[i - 1]) / 2.0).max(1e-3);
    }
    Curve { x: xs, y: ys, r: rs, s, k, n }
}

/// Nearest point on a curve: distance, arc length, radius there, side (+ is right of travel), curvature.
pub struct Near { pub d: f64, pub s: f64, pub r: f64, pub side: f64, pub k: f64 }

pub fn near(c: &Curve, px: f64, py: f64) -> Near {
    let mut best = 1e18f64;
    let mut bi = 0usize;
    let mut bt = 0.0f64;
    for i in 0..c.n - 1 {
        let (ax, ay) = (c.x[i], c.y[i]);
        let (dx, dy) = (c.x[i + 1] - ax, c.y[i + 1] - ay);
        let l2 = dx * dx + dy * dy;
        let mut t = if l2 > 0.0 { ((px - ax) * dx + (py - ay) * dy) / l2 } else { 0.0 };
        t = t.max(0.0).min(1.0);
        let (ex, ey) = (px - ax - dx * t, py - ay - dy * t);
        let d2 = ex * ex + ey * ey;
        if d2 < best { best = d2; bi = i; bt = t; }
    }
    let (dx, dy) = (c.x[bi + 1] - c.x[bi], c.y[bi + 1] - c.y[bi]);
    Near {
        d: best.sqrt(),
        s: c.s[bi] + (c.s[bi + 1] - c.s[bi]) * bt,
        r: c.r[bi] + (c.r[bi + 1] - c.r[bi]) * bt,
        k: c.k[bi] + (c.k[bi + 1] - c.k[bi]) * bt,
        side: if dx * (py - c.y[bi]) - dy * (px - c.x[bi]) >= 0.0 { 1.0 } else { -1.0 },
    }
}

// ---------------------------------------------------------------- forms
/// A standing thing: `at` fills o = [edge distance px (+ inside), height toward the eye px,
/// coordinate, coordinate, material].
pub struct Obj { pub b: [f64; 4], pub at: Box<dyn Fn(f64, f64, &mut [f64; 5])> }

pub fn tube(c: Curve, pad: f64, mat: f64) -> Obj {
    let mut x0 = 1e9f64;
    let mut y0 = 1e9f64;
    let mut x1 = -1e9f64;
    let mut y1 = -1e9f64;
    for i in 0..c.n {
        x0 = x0.min(c.x[i] - c.r[i]);
        x1 = x1.max(c.x[i] + c.r[i]);
        y0 = y0.min(c.y[i] - c.r[i]);
        y1 = y1.max(c.y[i] + c.r[i]);
    }
    Obj { b: [x0 - pad, y0 - pad, x1 + pad, y1 + pad], at: Box::new(move |x, y, o| {
        let nr = near(&c, x, y);
        let r = nr.r;
        let d = nr.d;
        o[0] = r - d;
        o[1] = if d < r { (r * r - d * d).sqrt() } else { 0.0 };
        o[2] = nr.s;
        o[3] = d * nr.side;
        o[4] = mat;
    }) }
}

pub fn ball(b: [f64; 3], mat: f64) -> Obj {
    Obj { b: [b[0] - b[2] - 3.0, b[1] - b[2] - 3.0, b[0] + b[2] + 3.0, b[1] + b[2] + 3.0], at: Box::new(move |x, y, o| {
        let d = (x - b[0]).hypot(y - b[1]);
        let r = b[2];
        o[0] = r - d;
        o[1] = if d < r { (r * r - d * d).sqrt() } else { 0.0 };
        o[2] = x * 0.6;
        o[3] = y - b[1];
        o[4] = mat;
    }) }
}

pub struct Local { pub x0: usize, pub y0: usize, pub w: usize, pub h: usize, pub e: Vec<f32>, pub hh: Vec<f32>, pub a1: Vec<f32>, pub a2: Vec<f32>, pub mt: Vec<u8> }

pub struct Raised { pub s: f64, pub dw: usize, pub dh: usize, pub b: Bufs, pub local: Vec<Local> }

/// 1. every form's height and edge, kept per form, the highest height at every pixel, and the hollows.
pub fn raise(w: usize, h: usize, s: f64, objs: Vec<Obj>) -> Raised {
    let dw = (w as f64 * s).round() as usize;
    let dh = (h as f64 * s).round() as usize;
    let mut b = Bufs { dw, dh, s, hg: vec![-1e9f32; dw * dh], ag: vec![0.0; dw * dh], hb: vec![0.0; dw * dh] };
    let mut local: Vec<Local> = Vec::new();
    for ob in &objs {
        let x0 = (ob.b[0] * s).floor().max(0.0) as usize;
        let y0 = (ob.b[1] * s).floor().max(0.0) as usize;
        let x1 = ((ob.b[2] * s).ceil() as i64).min(dw as i64) as usize;
        let y1 = ((ob.b[3] * s).ceil() as i64).min(dh as i64) as usize;
        let (lw, lh) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
        let mut l = Local { x0, y0, w: lw, h: lh, e: vec![0.0; lw * lh], hh: vec![0.0; lw * lh], a1: vec![0.0; lw * lh], a2: vec![0.0; lw * lh], mt: vec![0; lw * lh] };
        let mut o = [0.0f64; 5];
        for j in 0..lh {
            for i in 0..lw {
                (ob.at)(((x0 + i) as f64 + 0.5) / s, ((y0 + j) as f64 + 0.5) / s, &mut o);
                let k = j * lw + i;
                l.e[k] = o[0] as f32;
                l.hh[k] = o[1] as f32;
                l.a1[k] = o[2] as f32;
                l.a2[k] = o[3] as f32;
                l.mt[k] = o[4] as u8;
                if o[0] > 0.0 {
                    let g = (y0 + j) * dw + x0 + i;
                    if o[1] > b.hg[g] as f64 { b.hg[g] = o[1] as f32; }
                    let a = cl(o[0] * s + 0.5, 0.0, 1.0);
                    if a > b.ag[g] as f64 { b.ag[g] = a as f32; }
                }
            }
        }
        local.push(l);
    }
    // the hollows: where a point sits below the average height round it, less sky reaches it
    {
        let r = (11.0 * s).round() as i64;
        let n = (2 * r + 1) as f32;
        let mut tmp = vec![0f32; dw * dh];
        for j in 0..dh {
            let mut acc = 0f32;
            let row = j * dw;
            let mut i = -r;
            while i < dw as i64 {
                let a = if i + r < dw as i64 { b.hg[row + (i + r) as usize].max(0.0) } else { 0.0 };
                let d = if i - r - 1 >= 0 { b.hg[row + (i - r - 1) as usize].max(0.0) } else { 0.0 };
                acc += a - d;
                if i >= 0 { tmp[row + i as usize] = acc / n; }
                i += 1;
            }
        }
        for i in 0..dw {
            let mut acc = 0f32;
            let mut j = -r;
            while j < dh as i64 {
                let a = if j + r < dh as i64 { tmp[(j + r) as usize * dw + i] } else { 0.0 };
                let d = if j - r - 1 >= 0 { tmp[(j - r - 1) as usize * dw + i] } else { 0.0 };
                acc += a - d;
                if j >= 0 { b.hb[j as usize * dw + i] = acc / n; }
                j += 1;
            }
        }
    }
    Raised { s, dw, dh, b, local }
}

// ---------------------------------------------------------------- paint each form into one layer
pub type Painter = Box<dyn Fn(&Bufs, f64, f64, f64, f64, f64, f64, f64, f64, f64, f64) -> C3>;

/// `paint` is the picture's own: it reads the material and returns a linear colour.
pub fn paint_forms(r: &Raised, paint: &Painter) -> (Vec<u8>, Vec<u8>) {
    let (dw, dh, s) = (r.dw, r.dh, r.s);
    let mut gam = vec![0u8; 4097];
    for i in 0..=4096 { gam[i] = (255.0 * (i as f64 / 4096.0).powf(1.0 / 2.2)).round() as u8; }
    let tone = |v: f64| -> u8 { gam[(4096.0 * (1.0 - (-1.35 * v.max(0.0)).exp())).round().max(0.0).min(4096.0) as usize] };
    let mut px = vec![0u8; dw * dh * 4];
    let mut oid = vec![0u8; dw * dh];
    for (li, l) in r.local.iter().enumerate() {
        if l.w < 3 || l.h < 3 { continue; }
        for j in 1..l.h - 1 {
            for i in 1..l.w - 1 {
                let k = j * l.w + i;
                let e = l.e[k] as f64;
                if e * s < -0.5 { continue; }
                let a = cl(e * s + 0.5, 0.0, 1.0);
                let h = l.hh[k] as f64;
                let m = l.mt[k];
                let ml = l.mt[k - 1] == m;
                let mr = l.mt[k + 1] == m;
                let mu = l.mt[k - l.w] == m;
                let md = l.mt[k + l.w] == m;
                let hx = if ml && mr { (l.hh[k + 1] - l.hh[k - 1]) as f64 / 2.0 } else if mr { l.hh[k + 1] as f64 - h } else if ml { h - l.hh[k - 1] as f64 } else { 0.0 };
                let hy = if mu && md { (l.hh[k + l.w] - l.hh[k - l.w]) as f64 / 2.0 } else if md { l.hh[k + l.w] as f64 - h } else if mu { h - l.hh[k - l.w] as f64 } else { 0.0 };
                let (mut nx, mut ny, mut nz) = (-s * hx, -s * hy, 1.0);
                let nl = (nx * nx + ny * ny + nz * nz).sqrt();
                nx /= nl; ny /= nl; nz /= nl;
                let x = ((l.x0 + i) as f64 + 0.5) / s;
                let y = ((l.y0 + j) as f64 + 0.5) / s;
                let col = paint(&r.b, m as f64, x, y, h, nx, ny, nz, l.a1[k] as f64, l.a2[k] as f64, e);
                let g = ((l.y0 + j) * dw + l.x0 + i) * 4;
                let (rr, gg, bb) = (tone(col[0]) as f64, tone(col[1]) as f64, tone(col[2]) as f64);
                let a0 = px[g + 3] as f64 / 255.0;
                let ao = a + a0 * (1.0 - a);
                if a > 0.02 { oid[g >> 2] = li as u8 + 1; }
                let mixc = |src: f64, dst: f64| -> u8 { (((src * a + dst * a0 * (1.0 - a)) / ao).max(0.0).min(255.0)).round() as u8 };
                px[g] = mixc(rr, px[g] as f64);
                px[g + 1] = mixc(gg, px[g + 1] as f64);
                px[g + 2] = mixc(bb, px[g + 2] as f64);
                px[g + 3] = (ao * 255.0).round() as u8;
            }
        }
    }
    (px, oid)
}

// ---------------------------------------------------------------- the linen (a named duplicate)
const WEAVE: f64 = 34.0;
const THREADS: f64 = 10.0;

/// Plain-weave linen: warp and weft threads ~3.4 px apart, each crossing a small rounded bump, the
/// thread over on top alternating. A multiply tile, periodic so it repeats without a seam.
pub fn weave(c: &mut Canvas, alpha: f64) {
    let n = WEAVE.round() as usize;
    let cell = WEAVE / THREADS;
    let mut tile = vec![0f32; n * n];
    let mut nz = texpass::Noise::new();
    for y in 0..n {
        for x in 0..n {
            let (lx, ly) = (x as f64, y as f64);
            let i = (lx / cell).floor();
            let j = (ly / cell).floor();
            let (fx, fy) = (lx / cell - i, ly / cell - j);
            let warp_over = ((i + j) as i64) % 2 == 0;
            let slub = nz.fractal(71, lx, ly, 0.06, 0.02, 2, WEAVE) * 0.5 + nz.fractal(72, lx, ly, 0.02, 0.06, 2, WEAVE) * 0.5;
            let across = if warp_over { fx } else { fy };
            let along = if warp_over { fy } else { fx };
            let round = (std::f64::consts::PI * cl(across * 1.08 - 0.04, 0.0, 1.0)).sin();
            let bump = 0.72 + 0.28 * (std::f64::consts::PI * along).sin();
            let mut v = 0.62 + 0.38 * round.max(0.0).powf(0.6) * bump;
            v += (if warp_over { -0.06 } else { 0.06 }) * (fx - 0.5);
            v *= 0.92 + 0.12 * slub;
            tile[y * n + x] = cl(v, 0.0, 1.0) as f32;
        }
    }
    let (w, h) = c.size();
    let px = c.pixels_mut();
    for y in 0..h {
        for x in 0..w {
            let t = tile[(y % n) * n + (x % n)];
            let a = px[(y * w + x) * 4 + 3];
            if a <= 0.0 { continue; }
            for k in 0..3 {
                let tint = if k == 0 { 1.0 } else if k == 1 { 0.985 } else { 0.95 };
                let m = 1.0 - alpha * (1.0 - t as f64 * tint);
                px[(y * w + x) * 4 + k] *= m as f32;
            }
        }
    }
}

/// The surface: a fine linen under thin paint, the corners a little sunk as old varnish does.
pub fn surface(c: &mut Canvas, w: usize, h: usize) {
    weave(c, 0.04);
    texpass::paper(c.pixels_mut(), w, h, "paper", 0.05);
    // the varnish vignette, multiplied
    let (cx, cy) = (w as f64 * 0.46, h as f64 * 0.44);
    let (cx2, cy2) = (w as f64 * 0.5, h as f64 * 0.5);
    let r0 = h as f64 * 0.34;
    let r1 = h as f64 * 0.76;
    let px = c.pixels_mut();
    for y in 0..h {
        for x in 0..w {
            let d = ((x as f64 - cx).powi(2) + (y as f64 - cy).powi(2)).sqrt();
            let t = cl((d - r0) / (r1 - r0), 0.0, 1.0);
            // rgba(255,255,255) -> rgba(150,128,112)
            let col = [1.0 - 0.412 * t, 1.0 - 0.498 * t, 1.0 - 0.561 * t];
            let _ = (cx2, cy2);
            let i = (y * w + x) * 4;
            let a = px[i + 3];
            if a <= 0.0 { continue; }
            for k in 0..3 { px[i + k] *= col[k] as f32; }
        }
    }
}

// ---------------------------------------------------------------- the driver plate
pub fn plate(w: usize, h: usize, _t: f32, _probe: bool) -> Vec<u8> {
    let s = 1.0;
    let mut c = Canvas::new(w, h);
    // the sky and the ground, painted per pixel by the picture itself (the kit's step 4)
    {
        let px = c.pixels_mut();
        for y in 0..h {
            for x in 0..w {
                let fy = y as f64 / h as f64;
                let col: C3 = if fy < 0.62 {
                    let t = cl(fy / 0.62, 0.0, 1.0);
                    ramp(&[(0.0, lin("#243247")), (0.55, lin("#6d6a63")), (1.0, lin("#c9a184"))], t)
                } else {
                    let t = cl((fy - 0.62) / 0.38, 0.0, 1.0);
                    ramp(&[(0.0, lin("#6a5a48")), (1.0, lin("#2b2119"))], t)
                };
                let g = |v: f64| ((255.0 * (1.0 - (-1.35 * (7.0 * v).max(0.0)).exp()).powf(1.0 / 2.2)).round() / 255.0) as f32;
                let i = (y * w + x) * 4;
                px[i] = g(col[0]);
                px[i + 1] = g(col[1]);
                px[i + 2] = g(col[2]);
                px[i + 3] = 1.0;
            }
        }
    }
    // two standing forms: a clay column and a stone ball
    let col = curve(&[[300.0, 1180.0, 46.0], [292.0, 900.0, 52.0], [312.0, 700.0, 44.0]], 14);
    let objs = vec![tube(col, 4.0, 1.0), ball([470.0, 980.0, 96.0], 2.0)];
    let r = raise(w, h, s, objs);
    let sun = Sun::new([0.62, 0.55, 0.56]);
    let paint: Painter = Box::new(move |b: &Bufs, mat, x, y, hh, nx, ny, nz, a1, a2, e| {
        let _ = (a1, a2);
        let albedo: C3 = if mat > 1.5 { lin("#b9a184") } else { lin("#7a3a2c") };
        let sh = sun.sun_at(b, x, y, hh);
        let ao = cl(e * 0.02 + 0.55, 0.0, 1.0);
        let mut out = sun.light(albedo, nx, ny, nz, sh, ao, 0.35, 24.0);
        // a little of the linen's own tone in the hollows
        let hb = b.hb[(y as usize).min(b.dh - 1) * b.dw + (x as usize).min(b.dw - 1)] as f64;
        for k in 0..3 { out[k] *= 1.0 - 0.25 * cl(hb / 40.0, 0.0, 1.0); }
        out
    });
    let (fpx, _oid) = paint_forms(&r, &paint);
    // composite the forms over the sky
    {
        let px = c.pixels_mut();
        for i in 0..w * h {
            let a = fpx[i * 4 + 3] as f32 / 255.0;
            if a <= 0.0 { continue; }
            for k in 0..3 {
                let src = fpx[i * 4 + k] as f32 / 255.0;
                px[i * 4 + k] = src * a + px[i * 4 + k] * (1.0 - a);
            }
            px[i * 4 + 3] = 1.0;
        }
    }
    surface(&mut c, w, h);
    let mut rgb = vec![0u8; w * h * 3];
    c.compose_into(&mut rgb);
    rgb
}
