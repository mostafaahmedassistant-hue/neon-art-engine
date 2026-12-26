// gallery.rs: the shared drawing helpers the style-gallery subjects are built from, ported from the
// engine's `gallery.ts` (111 lines). Everything here is geometry or a draw on the surface it is given,
// so it composes with the canvas's groups, clips and blends. Copied, not refitted: the kits' pixels
// depend on these numbers.
use crate::canvas::{Canvas, FillRule, Paint, Path, Rgba};

pub type P = [f64; 2];

pub fn clamp(v: f64, a: f64, b: f64) -> f64 { v.max(a).min(b) }
pub fn lerp(a: f64, b: f64, t: f64) -> f64 { a + (b - a) * t }
pub fn lerp_p(a: P, b: P, t: f64) -> P { [lerp(a[0], b[0], t), lerp(a[1], b[1], t)] }

/// sample(): the engine's uniform Catmull-Rom-ish resample along a polyline, `per` points per span.
pub fn sample(pts: &[P], closed: bool, per: usize) -> Vec<P> {
    if pts.len() < 2 { return pts.to_vec(); }
    let n = pts.len();
    let get = |i: isize| -> P {
        if closed { pts[(((i % n as isize) + n as isize) % n as isize) as usize] }
        else { pts[i.clamp(0, n as isize - 1) as usize] }
    };
    let mut out: Vec<P> = Vec::new();
    let spans = if closed { n } else { n - 1 };
    for i in 0..spans {
        let p0 = get(i as isize - 1);
        let p1 = get(i as isize);
        let p2 = get(i as isize + 1);
        let p3 = get(i as isize + 2);
        for k in 0..per {
            let t = k as f64 / per as f64;
            let t2 = t * t;
            let t3 = t2 * t;
            let f = |a: f64, b: f64, c: f64, d: f64| 0.5 * ((2.0 * b) + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (-a + 3.0 * b - 3.0 * c + d) * t3);
            out.push([f(p0[0], p1[0], p2[0], p3[0]), f(p0[1], p1[1], p2[1], p3[1])]);
        }
    }
    if !closed { out.push(pts[n - 1]); }
    out
}

pub fn smooth(pts: &[P], closed: bool, per: usize) -> Vec<P> { sample(pts, closed, per) }

// ---------------------------------------------------------------- colour
pub fn hex(h: &str) -> [f64; 3] {
    let s = h.trim_start_matches('#');
    let v = |i: usize| u8::from_str_radix(s.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0) as f64;
    [v(0), v(2), v(4)]
}

/// mix(): sRGB component lerp, rounded, as the engine's `#rrggbb` string.
pub fn mix(a: &str, b: &str, t: f64) -> String {
    let (x, y) = (hex(a), hex(b));
    let mut s = String::from("#");
    for i in 0..3 {
        let v = lerp(x[i], y[i], t).round().clamp(0.0, 255.0) as u8;
        s.push_str(&format!("{:02x}", v));
    }
    s
}

// ---------------------------------------------------------------- polylines
pub fn poly_len(s: &[P]) -> f64 {
    let mut a = 0.0;
    for i in 1..s.len() { a += (s[i][0] - s[i - 1][0]).hypot(s[i][1] - s[i - 1][1]); }
    a
}

/// n points evenly spaced by arc length: the only honest way to hang a width profile on a curve
pub fn resample(s: &[P], n: usize) -> Vec<P> {
    if s.len() < 2 || n < 2 { return s.to_vec(); }
    let mut cum = vec![0.0f64; s.len()];
    for i in 1..s.len() { cum[i] = cum[i - 1] + (s[i][0] - s[i - 1][0]).hypot(s[i][1] - s[i - 1][1]); }
    let l = cum[cum.len() - 1];
    let mut out = Vec::with_capacity(n);
    let mut j = 1usize;
    for k in 0..n {
        let d = l * k as f64 / (n - 1) as f64;
        while j < s.len() - 1 && cum[j] < d { j += 1; }
        let den = cum[j] - cum[j - 1];
        let f = if den != 0.0 { (d - cum[j - 1]) / den } else { 0.0 };
        out.push(lerp_p(s[j - 1], s[j], clamp(f, 0.0, 1.0)));
    }
    out
}

pub fn normals(s: &[P], closed: bool) -> Vec<P> {
    let n = s.len();
    (0..n).map(|i| {
        let a = if closed { s[(i + n - 1) % n] } else { s[i.saturating_sub(1)] };
        let b = if closed { s[(i + 1) % n] } else { s[(i + 1).min(n - 1)] };
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx.hypot(dy);
        let l = if l == 0.0 { 1.0 } else { l };
        [-dy / l, dx / l]
    }).collect()
}

pub fn area(s: &[P]) -> f64 {
    let mut a = 0.0;
    for i in 0..s.len() {
        let q = s[(i + 1) % s.len()];
        a += s[i][0] * q[1] - q[0] * s[i][1];
    }
    a / 2.0
}

/// piecewise-linear profile through [t, value] knots, smoothed with a cosine ease between knots
pub fn profile(knots: &[(f64, f64)]) -> impl Fn(f64) -> f64 + '_ {
    move |t: f64| {
        if t <= knots[0].0 { return knots[0].1; }
        for i in 1..knots.len() {
            if t <= knots[i].0 {
                let (t0, v0) = knots[i - 1];
                let (t1, v1) = knots[i];
                let f = (t - t0) / (t1 - t0);
                return lerp(v0, v1, (1.0 - (f * std::f64::consts::PI).cos()) / 2.0);
            }
        }
        knots[knots.len() - 1].1
    }
}

// ---------------------------------------------------------------- a body hung on a spine
/// A creature seen from above is a spine plus a half-width at every point along it. `at(t, s)` is the
/// body's own frame: t runs nose (0) to tail (1), s runs -1 (left edge) to +1 (right edge).
pub struct Body { pub spine: Vec<P>, pub nrm: Vec<P>, pub hw: Vec<f64>, pub outline: Vec<P> }

impl Body {
    pub fn at(&self, t: f64, s: f64) -> P {
        let n = self.spine.len();
        let f = clamp(t, 0.0, 1.0) * (n - 1) as f64;
        let i = f.floor() as usize;
        let k = (i + 1).min(n - 1);
        let fr = f - i as f64;
        let p = lerp_p(self.spine[i], self.spine[k], fr);
        let q = lerp_p(self.nrm[i], self.nrm[k], fr);
        let w = lerp(self.hw[i], self.hw[k], fr);
        [p[0] + q[0] * w * s, p[1] + q[1] * w * s]
    }
    pub fn tan(&self, t: f64) -> P {
        let n = self.spine.len();
        let f = clamp(t, 0.0, 1.0) * (n - 1) as f64;
        let i = f.floor() as usize;
        let k = (i + 1).min(n - 1);
        let q = lerp_p(self.nrm[i], self.nrm[k], f - i as f64);
        [q[1], -q[0]]
    }
}

pub fn body(ctrl: &[P], hw: impl Fn(f64) -> f64, n: usize) -> Body {
    let spine = resample(&smooth(ctrl, false, 16), n);
    let nrm = normals(&spine, false);
    let hwv: Vec<f64> = (0..n).map(|i| hw(i as f64 / (n - 1) as f64)).collect();
    let mut l: Vec<P> = Vec::new();
    let mut r: Vec<P> = Vec::new();
    let b = Body { spine, nrm, hw: hwv, outline: Vec::new() };
    for i in 0..n {
        let t = i as f64 / (n - 1) as f64;
        l.push(b.at(t, -1.0));
        r.push(b.at(t, 1.0));
    }
    r.reverse();
    l.extend(r);
    Body { outline: l, ..b }
}

// ---------------------------------------------------------------- drawing on the surface it is given
pub fn trace(pts: &[P], closed: bool) -> Path {
    let mut p = Path::new();
    if pts.is_empty() { return p; }
    p.move_to(pts[0][0] as f32, pts[0][1] as f32);
    for q in &pts[1..] { p.line_to(q[0] as f32, q[1] as f32); }
    if closed { p.close(); }
    p
}

pub fn bounds(pts: &[P]) -> [f64; 4] {
    let mut b: [f64; 4] = [1e9, 1e9, -1e9, -1e9];
    for p in pts {
        b[0] = b[0].min(p[0]); b[1] = b[1].min(p[1]);
        b[2] = b[2].max(p[0]); b[3] = b[3].max(p[1]);
    }
    b
}

pub fn rgba(c: &str, alpha: f64) -> Rgba {
    let v = hex(c);
    [v[0] as f32 / 255.0, v[1] as f32 / 255.0, v[2] as f32 / 255.0, alpha as f32]
}

pub fn fill_shape(c: &mut Canvas, pts: &[P], color: &str, alpha: f64) {
    let p = trace(pts, true);
    c.fill(&p, &Paint::solid(rgba(color, alpha)));
}

/// draw `fn` only inside `pts`
pub fn clipped(c: &mut Canvas, pts: &[P], f: impl FnOnce(&mut Canvas)) {
    let p = trace(pts, true);
    c.save();
    c.clip_path(&p);
    f(c);
    c.restore();
}

// ---------------------------------------------------------------- the inker's line
pub struct InkOpts {
    pub w: f64, pub light: P, pub shadow: f64, pub taper: (f64, f64), pub seed: u32,
    pub rough: f64, pub closed: bool, pub side: f64, pub min: f64, pub swell: f64,
}
impl Default for InkOpts {
    fn default() -> Self {
        InkOpts { w: 4.0, light: [-0.6, -0.8], shadow: 0.8, taper: (0.12, 0.18), seed: 1, rough: 0.25, closed: false, side: 1.0, min: 0.18, swell: 0.12 }
    }
}

/// A brush-marker contour: tapered ends, heavier on the side turned away from the light.
pub fn ink_ribbon(center: &[P], o: &InkOpts) -> Vec<P> {
    let n = center.len();
    let nr = normals(center, o.closed);
    let out = if o.closed { if area(center) > 0.0 { -1.0 } else { 1.0 } } else { o.side };
    let ph = (o.seed % 13) as f64 * 0.7;
    let mut r = crate::texpass::Rng::new(o.seed);
    let mut l: Vec<P> = Vec::new();
    let mut rr: Vec<P> = Vec::new();
    for i in 0..n {
        let t = i as f64 / (n - 1) as f64;
        let q = nr[i];
        let (ox, oy) = (q[0] * out, q[1] * out);
        let away = clamp(-(ox * o.light[0] + oy * o.light[1]), 0.0, 1.0);
        let ends = if o.closed { 1.0 } else { (t / o.taper.0).min((1.0 - t) / o.taper.1).min(1.0) };
        let tp = o.min + (1.0 - o.min) * clamp(ends, 0.0, 1.0).powf(0.8);
        let wv = o.w * tp * (1.0 + o.shadow * away * 1.1 - o.shadow * 0.35) * (1.0 + o.swell * (t * 9.0 + ph).sin()) / 2.0;
        let j1 = (r.next() - 0.5) * o.rough;
        let j2 = (r.next() - 0.5) * o.rough;
        l.push([center[i][0] - q[0] * (wv + j1), center[i][1] - q[1] * (wv + j1)]);
        rr.push([center[i][0] + q[0] * (wv + j2), center[i][1] + q[1] * (wv + j2)]);
    }
    if o.closed {
        let mut v = l.clone();
        v.push(l[0]);
        let mut t = rr.clone();
        t.push(rr[0]);
        t.reverse();
        v.extend(t);
        v
    } else {
        rr.reverse();
        l.extend(rr);
        l
    }
}

/// fill a ribbon; a closed ribbon is two loops, filled even-odd so the middle stays open
pub fn ink(c: &mut Canvas, center: &[P], color: &str, o: &InkOpts, alpha: f64) {
    let pts = ink_ribbon(center, o);
    if o.closed {
        let n = center.len() + 1;
        let mut p = Path::new();
        p.move_to(pts[0][0] as f32, pts[0][1] as f32);
        for q in &pts[1..n] { p.line_to(q[0] as f32, q[1] as f32); }
        p.close();
        p.move_to(pts[n][0] as f32, pts[n][1] as f32);
        for q in &pts[n + 1..] { p.line_to(q[0] as f32, q[1] as f32); }
        p.close();
        c.fill_rule(&p, &Paint::solid(rgba(color, alpha)), FillRule::EvenOdd);
    } else {
        fill_shape(c, &pts, color, alpha);
    }
}

// ---------------------------------------------------------------- organic blobs
pub fn blob(cx: f64, cy: f64, rx: f64, ry: f64, seed: u32, k: f64, n: usize, rot: f64) -> Vec<P> {
    let mut r = crate::texpass::Rng::new(seed);
    let ph = r.next() * 6.28;
    let mut out: Vec<P> = Vec::new();
    for i in 0..n {
        let a = (i as f64 / n as f64) * std::f64::consts::PI * 2.0;
        let f = 1.0 + (fractal(seed as i64, (a.cos() * 3.0 + 10.0), (a.sin() * 3.0 + 10.0), 0.6, 0.6, 2) - 0.5) * 2.0 * k + (a * 3.0 + ph).sin() * k * 0.3;
        let x = a.cos() * rx * f;
        let y = a.sin() * ry * f;
        out.push([cx + x * rot.cos() - y * rot.sin(), cy + x * rot.sin() + y * rot.cos()]);
    }
    smooth(&out, true, 6)
}

/// gallery.ts's `fractal` defaults to tile 0, i.e. a NON-periodic field. Passing 512 here made
/// `blob` and `displace` draw a different noise field from the engine's.
fn fractal(seed: i64, x: f64, y: f64, fx: f64, fy: f64, oct: u32) -> f64 {
    let mut n = crate::texpass::Noise::new();
    n.fractal(seed, x, y, fx, fy, oct, 0.0)
}

// ---------------------------------------------------------------- hatching
/// parallel strokes across a region at `angle`, spaced `gap`, kept only where `keep` says so.
pub fn hatch_runs(b: [f64; 4], angle: f64, gap: f64, keep: impl Fn(f64, f64) -> bool, step: f64, seed: u32) -> Vec<Vec<P>> {
    let (c, s) = (angle.cos(), angle.sin());
    let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let r = (b[2] - b[0]).hypot(b[3] - b[1]) / 2.0 + gap;
    let mut rng = crate::texpass::Rng::new(seed);
    let mut runs: Vec<Vec<P>> = Vec::new();
    let mut v = -r;
    while v <= r {
        let off = (rng.next() - 0.5) * gap * 0.35;
        let mut cur: Vec<P> = Vec::new();
        let mut u = -r;
        while u <= r {
            let x = cx + u * c - (v + off) * s;
            let y = cy + u * s + (v + off) * c;
            if keep(x, y) { cur.push([x, y]); } else if !cur.is_empty() {
                if cur.len() > 1 { runs.push(std::mem::take(&mut cur)); } else { cur.clear(); }
            }
            u += step;
        }
        if cur.len() > 1 { runs.push(cur); }
        v += gap;
    }
    runs
}

pub fn inside(pts: &[P], x: f64, y: f64) -> bool {
    let mut k = false;
    let n = pts.len();
    let mut j = n - 1;
    for i in 0..n {
        let a = pts[i];
        let b = pts[j];
        if (a[1] > y) != (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0] { k = !k; }
        j = i;
    }
    k
}

// ---------------------------------------------------------------- the core's geometry helpers
// These live in `core.ts`, not `gallery.ts`, but the kits call them the same way, so they sit here
// with the rest of the shared geometry. Each is copied from the engine's own one-liner.
pub const GRAPHITE: &str = "#3d3437";

pub fn arc(cx: f64, cy: f64, rx: f64, ry: f64, a0: f64, a1: f64, n: usize) -> Vec<P> {
    (0..n).map(|i| {
        let a = a0 + (i as f64 / (n - 1) as f64) * (a1 - a0);
        [cx + a.cos() * rx, cy + a.sin() * ry]
    }).collect()
}

/// a two-point line with an optional bow: the draftsman's slightly curved rule
pub fn line(a: P, b: P, bow: f64) -> Vec<P> {
    let (nx, ny) = (-(b[1] - a[1]), b[0] - a[0]);
    let l = nx.hypot(ny);
    let l = if l == 0.0 { 1.0 } else { l };
    vec![a, [(a[0] + b[0]) / 2.0 + (nx / l) * bow, (a[1] + b[1]) / 2.0 + (ny / l) * bow], b]
}

pub fn turn(pts: &[P], cx: f64, cy: f64, deg: f64) -> Vec<P> {
    let a = deg * std::f64::consts::PI / 180.0;
    let (c, s) = (a.cos(), a.sin());
    pts.iter().map(|[x, y]| [cx + (x - cx) * c - (y - cy) * s, cy + (x - cx) * s + (y - cy) * c]).collect()
}

/// corners subdivided `per` times, so a polygon can be bent or smoothed later
pub fn poly(corners: &[P], per: usize) -> Vec<P> {
    let mut out = Vec::new();
    for i in 0..corners.len() {
        let a = corners[i];
        let b = corners[(i + 1) % corners.len()];
        for k in 0..per {
            out.push([a[0] + (b[0] - a[0]) * k as f64 / per as f64, a[1] + (b[1] - a[1]) * k as f64 / per as f64]);
        }
    }
    out
}

pub fn heart(cx: f64, cy: f64, s: f64) -> Vec<P> {
    (0..14).map(|i| {
        let t = (i as f64 / 14.0) * std::f64::consts::PI * 2.0;
        [cx + s * t.sin().powi(3), cy - (s * (13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos())) / 16.0]
    }).collect()
}

/// a stroke given a width: the outline of a tube along `centre`, optionally capped with a tip
pub fn tube(centre: &[P], r0: f64, r1: f64, cap: bool) -> Vec<P> {
    let c = sample(centre, false, 5);
    let mut l: Vec<P> = Vec::new();
    let mut r: Vec<P> = Vec::new();
    for i in 0..c.len() {
        let p = c[i];
        let q = c[(i + 1).min(c.len() - 1)];
        let o = c[i.saturating_sub(1)];
        let (dx, dy) = (q[0] - o[0], q[1] - o[1]);
        let len = dx.hypot(dy);
        let len = if len == 0.0 { 1.0 } else { len };
        let rr = r0 + (r1 - r0) * i as f64 / (c.len() - 1) as f64;
        l.push([p[0] - (dy / len) * rr, p[1] + (dx / len) * rr]);
        r.push([p[0] + (dy / len) * rr, p[1] - (dx / len) * rr]);
    }
    let e = c[c.len() - 1];
    let e0 = c[c.len() - 2];
    let (ex, ey) = (e[0] - e0[0], e[1] - e0[1]);
    let el = ex.hypot(ey);
    let el = if el == 0.0 { 1.0 } else { el };
    let tip: Vec<P> = if cap { vec![[e[0] + (ex / el) * r1, e[1] + (ey / el) * r1]] } else { Vec::new() };
    let thin = |a: &[P]| -> Vec<P> { a.iter().enumerate().filter(|(i, _)| i % 3 == 0 || *i == a.len() - 1).map(|(_, p)| *p).collect() };
    let mut out = thin(&l);
    out.extend(tip);
    let mut rv = thin(&r);
    rv.reverse();
    out.extend(rv);
    out
}

/// Displace geometry by a smooth vector field: the portable stand-in for feDisplacementMap.
pub fn displace(pts: &[P], amp: f64, freq: f64, oct: u32, seed: u32) -> Vec<P> {
    pts.iter().map(|[x, y]| [
        x + (fractal(seed as i64, *x, *y, freq, freq, oct) - 0.5) * amp,
        y + (fractal(seed as i64 + 50, *x, *y, freq, freq, oct) - 0.5) * amp,
    ]).collect()
}


// ================= the inclined-gothic lettering, appended =================
// ------------------------------------------------ drafting.ts: the draftsman's lettering
// Extracted MECHANICALLY from the 0.18.0 TypeScript (src/canvas-core/drafting.ts) by parsing the
// G table, never retyped: 56 glyphs, 59 straight strokes, 29 curve strokes, and the O const
// shared by O, Q and @. `w` is the glyph advance width in the 6-unit cap grid; a missing w is 4.
// Append to gallery.rs (shared file); blueprint and mechanism both call it, and every other kit
// that draws a plate label gets lettering for free.

pub struct DraftGlyph { pub l: &'static [&'static [P]], pub c: &'static [&'static [P]], pub w: f64 }

const GL_A: DraftGlyph = DraftGlyph { l: &[&[[0.0, 6.0], [2.0, 0.0], [4.0, 6.0]], &[[0.9, 3.9], [3.1, 3.9]]], c: &[], w: 4.0 };
const GL_B: DraftGlyph = DraftGlyph { l: &[&[[0.0, 0.0], [0.0, 6.0]]], c: &[&[[0.0, 0.0], [2.6, 0.0], [3.5, 0.8], [3.5, 2.2], [2.6, 3.0], [0.0, 3.0]], &[[2.6, 3.0], [3.8, 3.8], [3.8, 5.1], [2.8, 6.0], [0.0, 6.0]]], w: 4.0 };
const GL_C: DraftGlyph = DraftGlyph { l: &[], c: &[&[[3.8, 1.2], [2.8, 0.1], [1.3, 0.1], [0.2, 1.3], [0.2, 4.7], [1.3, 5.9], [2.8, 5.9], [3.8, 4.8]]], w: 4.0 };
const GL_D: DraftGlyph = DraftGlyph { l: &[&[[0.0, 0.0], [0.0, 6.0]]], c: &[&[[0.0, 0.0], [2.3, 0.0], [3.8, 1.5], [3.8, 4.5], [2.3, 6.0], [0.0, 6.0]]], w: 4.0 };
const GL_E: DraftGlyph = DraftGlyph { l: &[&[[3.6, 0.0], [0.0, 0.0], [0.0, 6.0], [3.7, 6.0]], &[[0.0, 3.0], [2.8, 3.0]]], c: &[], w: 4.0 };
const GL_F: DraftGlyph = DraftGlyph { l: &[&[[3.6, 0.0], [0.0, 0.0], [0.0, 6.0]], &[[0.0, 3.0], [2.8, 3.0]]], c: &[], w: 4.0 };
const GL_G: DraftGlyph = DraftGlyph { l: &[&[[3.8, 4.9], [3.8, 3.2], [2.2, 3.2]]], c: &[&[[3.8, 1.2], [2.8, 0.1], [1.3, 0.1], [0.2, 1.3], [0.2, 4.7], [1.3, 5.9], [2.8, 5.9], [3.8, 4.8]]], w: 4.0 };
const GL_H: DraftGlyph = DraftGlyph { l: &[&[[0.0, 0.0], [0.0, 6.0]], &[[4.0, 0.0], [4.0, 6.0]], &[[0.0, 3.0], [4.0, 3.0]]], c: &[], w: 4.0 };
const GL_I: DraftGlyph = DraftGlyph { l: &[&[[1.0, 0.0], [1.0, 6.0]]], c: &[], w: 2.0 };
const GL_J: DraftGlyph = DraftGlyph { l: &[], c: &[&[[3.4, 0.0], [3.4, 4.8], [2.4, 5.9], [1.2, 5.9], [0.2, 4.8]]], w: 4.0 };
const GL_K: DraftGlyph = DraftGlyph { l: &[&[[0.0, 0.0], [0.0, 6.0]], &[[3.8, 0.0], [0.0, 3.7]], &[[1.4, 2.5], [3.9, 6.0]]], c: &[], w: 4.0 };
const GL_L: DraftGlyph = DraftGlyph { l: &[&[[0.0, 0.0], [0.0, 6.0], [3.6, 6.0]]], c: &[], w: 4.0 };
const GL_M: DraftGlyph = DraftGlyph { l: &[&[[0.0, 6.0], [0.0, 0.0], [2.3, 3.8], [4.6, 0.0], [4.6, 6.0]]], c: &[], w: 4.6 };
const GL_N: DraftGlyph = DraftGlyph { l: &[&[[0.0, 6.0], [0.0, 0.0], [4.0, 6.0], [4.0, 0.0]]], c: &[], w: 4.0 };
const GL_O: DraftGlyph = DraftGlyph { l: &[], c: &[&[[1.3, 0.1], [0.2, 1.3], [0.2, 4.7], [1.3, 5.9], [2.7, 5.9], [3.8, 4.7], [3.8, 1.3], [2.7, 0.1], [1.3, 0.1]]], w: 4.0 };
const GL_P: DraftGlyph = DraftGlyph { l: &[&[[0.0, 0.0], [0.0, 6.0]]], c: &[&[[0.0, 0.0], [2.7, 0.0], [3.7, 0.9], [3.7, 2.4], [2.7, 3.3], [0.0, 3.3]]], w: 4.0 };
const GL_Q: DraftGlyph = DraftGlyph { l: &[&[[2.4, 4.2], [4.1, 6.3]]], c: &[&[[1.3, 0.1], [0.2, 1.3], [0.2, 4.7], [1.3, 5.9], [2.7, 5.9], [3.8, 4.7], [3.8, 1.3], [2.7, 0.1], [1.3, 0.1]]], w: 4.0 };
const GL_R: DraftGlyph = DraftGlyph { l: &[&[[0.0, 0.0], [0.0, 6.0]], &[[2.0, 3.3], [3.9, 6.0]]], c: &[&[[0.0, 0.0], [2.7, 0.0], [3.7, 0.9], [3.7, 2.4], [2.7, 3.3], [0.0, 3.3]]], w: 4.0 };
const GL_S: DraftGlyph = DraftGlyph { l: &[], c: &[&[[3.7, 1.0], [2.7, 0.1], [1.2, 0.1], [0.3, 1.0], [0.3, 2.1], [1.2, 2.9], [2.8, 3.2], [3.7, 4.0], [3.7, 5.0], [2.8, 5.9], [1.2, 5.9], [0.2, 5.0]]], w: 4.0 };
const GL_T: DraftGlyph = DraftGlyph { l: &[&[[0.0, 0.0], [4.0, 0.0]], &[[2.0, 0.0], [2.0, 6.0]]], c: &[], w: 4.0 };
const GL_U: DraftGlyph = DraftGlyph { l: &[], c: &[&[[0.0, 0.0], [0.0, 4.7], [1.2, 5.9], [2.8, 5.9], [4.0, 4.7], [4.0, 0.0]]], w: 4.0 };
const GL_V: DraftGlyph = DraftGlyph { l: &[&[[0.0, 0.0], [2.0, 6.0], [4.0, 0.0]]], c: &[], w: 4.0 };
const GL_W: DraftGlyph = DraftGlyph { l: &[&[[0.0, 0.0], [1.2, 6.0], [2.5, 2.0], [3.8, 6.0], [5.0, 0.0]]], c: &[], w: 5.0 };
const GL_X: DraftGlyph = DraftGlyph { l: &[&[[0.0, 0.0], [4.0, 6.0]], &[[4.0, 0.0], [0.0, 6.0]]], c: &[], w: 4.0 };
const GL_Y: DraftGlyph = DraftGlyph { l: &[&[[0.0, 0.0], [2.0, 3.1], [4.0, 0.0]], &[[2.0, 3.1], [2.0, 6.0]]], c: &[], w: 4.0 };
const GL_Z: DraftGlyph = DraftGlyph { l: &[&[[0.0, 0.0], [4.0, 0.0], [0.0, 6.0], [4.0, 6.0]]], c: &[], w: 4.0 };
const GL_D0: DraftGlyph = DraftGlyph { l: &[], c: &[&[[1.3, 0.1], [0.4, 1.2], [0.4, 4.8], [1.3, 5.9], [2.5, 5.9], [3.4, 4.8], [3.4, 1.2], [2.5, 0.1], [1.3, 0.1]]], w: 3.6 };
const GL_D1: DraftGlyph = DraftGlyph { l: &[&[[0.6, 1.2], [1.8, 0.0], [1.8, 6.0]]], c: &[], w: 2.6 };
const GL_D2: DraftGlyph = DraftGlyph { l: &[&[[0.3, 6.0], [3.7, 6.0]]], c: &[&[[0.3, 1.3], [1.1, 0.2], [2.7, 0.2], [3.5, 1.1], [3.5, 2.2], [0.3, 6.0]]], w: 3.7 };
const GL_D3: DraftGlyph = DraftGlyph { l: &[], c: &[&[[0.4, 0.9], [1.3, 0.1], [2.8, 0.1], [3.5, 1.0], [3.5, 2.1], [2.6, 3.0], [1.7, 3.0]], &[[2.6, 3.0], [3.7, 3.8], [3.7, 5.1], [2.8, 5.9], [1.2, 5.9], [0.3, 5.1]]], w: 3.7 };
const GL_D4: DraftGlyph = DraftGlyph { l: &[&[[2.8, 6.0], [2.8, 0.0], [0.1, 4.3], [3.9, 4.3]]], c: &[], w: 3.9 };
const GL_D5: DraftGlyph = DraftGlyph { l: &[&[[3.5, 0.0], [0.7, 0.0], [0.4, 2.8]]], c: &[&[[0.4, 2.8], [2.5, 2.5], [3.6, 3.6], [3.6, 5.0], [2.7, 5.9], [1.0, 5.9], [0.2, 5.1]]], w: 3.7 };
const GL_D6: DraftGlyph = DraftGlyph { l: &[], c: &[&[[3.2, 0.4], [1.5, 0.2], [0.4, 1.4], [0.3, 4.7], [1.2, 5.9], [2.6, 5.9], [3.5, 5.0], [3.5, 3.8], [2.6, 2.9], [1.2, 2.9], [0.3, 3.8]]], w: 3.7 };
const GL_D7: DraftGlyph = DraftGlyph { l: &[&[[0.3, 0.0], [3.6, 0.0], [1.5, 6.0]]], c: &[], w: 3.6 };
const GL_D8: DraftGlyph = DraftGlyph { l: &[], c: &[&[[1.9, 0.1], [3.0, 0.4], [3.5, 1.3], [3.3, 2.2], [1.9, 3.0], [0.5, 2.2], [0.3, 1.3], [0.8, 0.4], [1.9, 0.1]], &[[1.9, 3.0], [3.4, 3.7], [3.7, 4.6], [3.3, 5.5], [1.9, 5.9], [0.5, 5.5], [0.1, 4.6], [0.4, 3.7], [1.9, 3.0]]], w: 3.8 };
const GL_D9: DraftGlyph = DraftGlyph { l: &[], c: &[&[[3.5, 2.5], [2.6, 3.2], [1.2, 3.2], [0.3, 2.3], [0.3, 1.1], [1.2, 0.1], [2.6, 0.1], [3.5, 1.1], [3.5, 4.6], [2.5, 5.8], [0.7, 5.8]]], w: 3.7 };
const GL_DASH: DraftGlyph = DraftGlyph { l: &[&[[0.6, 3.2], [3.0, 3.2]]], c: &[], w: 3.4 };
const GL_DOT: DraftGlyph = DraftGlyph { l: &[&[[0.7, 5.5], [0.9, 5.9]]], c: &[], w: 1.8 };
const GL_COMMA: DraftGlyph = DraftGlyph { l: &[&[[0.9, 5.4], [0.5, 6.8]]], c: &[], w: 1.8 };
const GL_COLON: DraftGlyph = DraftGlyph { l: &[&[[0.7, 2.0], [0.9, 2.4]], &[[0.7, 5.4], [0.9, 5.8]]], c: &[], w: 1.8 };
const GL_SLASH: DraftGlyph = DraftGlyph { l: &[&[[0.2, 6.4], [3.2, -0.2]]], c: &[], w: 3.4 };
const GL_LPAREN: DraftGlyph = DraftGlyph { l: &[], c: &[&[[2.0, -0.4], [0.8, 1.6], [0.8, 4.6], [2.0, 6.6]]], w: 2.4 };
const GL_RPAREN: DraftGlyph = DraftGlyph { l: &[], c: &[&[[0.4, -0.4], [1.6, 1.6], [1.6, 4.6], [0.4, 6.6]]], w: 2.4 };
const GL_AMP: DraftGlyph = DraftGlyph { l: &[], c: &[&[[3.8, 6.0], [0.9, 1.9], [1.0, 0.7], [2.0, 0.1], [2.9, 0.8], [2.7, 1.9], [0.5, 3.8], [0.4, 5.0], [1.4, 5.9], [2.6, 5.7], [3.9, 3.6]]], w: 4.0 };
const GL_x: DraftGlyph = DraftGlyph { l: &[&[[0.5, 1.8], [3.1, 4.8]], &[[3.1, 1.8], [0.5, 4.8]]], c: &[], w: 3.6 };
const GL_o: DraftGlyph = DraftGlyph { l: &[], c: &[&[[1.2, -0.2], [0.4, 0.5], [0.5, 1.5], [1.3, 2.0], [2.1, 1.4], [2.1, 0.4], [1.2, -0.2]]], w: 2.8 };
const GL_AT: DraftGlyph = DraftGlyph { l: &[&[[0.0, 6.6], [4.0, -0.6]]], c: &[&[[1.3, 0.1], [0.2, 1.3], [0.2, 4.7], [1.3, 5.9], [2.7, 5.9], [3.8, 4.7], [3.8, 1.3], [2.7, 0.1], [1.3, 0.1]]], w: 4.0 };
const GL_SPACE: DraftGlyph = DraftGlyph { l: &[], c: &[], w: 2.6 };
const GL_QUOTE: DraftGlyph = DraftGlyph { l: &[&[[0.9, 0.0], [0.7, 1.7]]], c: &[], w: 1.6 };
const GL_DQUOTE: DraftGlyph = DraftGlyph { l: &[&[[0.6, 0.0], [0.5, 1.7]], &[[1.8, 0.0], [1.7, 1.7]]], c: &[], w: 2.4 };
const GL_QMARK: DraftGlyph = DraftGlyph { l: &[&[[1.7, 5.5], [1.9, 5.9]]], c: &[&[[0.3, 1.2], [1.1, 0.1], [2.6, 0.1], [3.4, 1.0], [3.4, 2.0], [1.9, 3.1], [1.8, 4.3]]], w: 3.6 };
const GL_BANG: DraftGlyph = DraftGlyph { l: &[&[[1.0, 0.0], [0.9, 4.3]], &[[0.8, 5.5], [1.0, 5.9]]], c: &[], w: 1.9 };
const GL_SEMI: DraftGlyph = DraftGlyph { l: &[&[[0.7, 2.0], [0.9, 2.4]], &[[0.9, 5.4], [0.5, 6.8]]], c: &[], w: 1.8 };
const GL_PLUS: DraftGlyph = DraftGlyph { l: &[&[[0.3, 3.2], [3.3, 3.2]], &[[1.8, 1.7], [1.8, 4.7]]], c: &[], w: 3.6 };
const GL_EQ: DraftGlyph = DraftGlyph { l: &[&[[0.4, 2.4], [3.2, 2.4]], &[[0.4, 4.0], [3.2, 4.0]]], c: &[], w: 3.6 };
const GL_PCT: DraftGlyph = DraftGlyph { l: &[&[[3.4, 0.2], [0.2, 5.8]]], c: &[&[[0.9, 0.2], [0.3, 0.8], [0.9, 1.6], [1.5, 0.8], [0.9, 0.2]], &[[2.8, 4.3], [2.2, 5.0], [2.8, 5.8], [3.4, 5.0], [2.8, 4.3]]], w: 3.6 };

pub static GLYPHS: &[(char, &DraftGlyph)] = &[
    ('A', &GL_A),
    ('B', &GL_B),
    ('C', &GL_C),
    ('D', &GL_D),
    ('E', &GL_E),
    ('F', &GL_F),
    ('G', &GL_G),
    ('H', &GL_H),
    ('I', &GL_I),
    ('J', &GL_J),
    ('K', &GL_K),
    ('L', &GL_L),
    ('M', &GL_M),
    ('N', &GL_N),
    ('O', &GL_O),
    ('P', &GL_P),
    ('Q', &GL_Q),
    ('R', &GL_R),
    ('S', &GL_S),
    ('T', &GL_T),
    ('U', &GL_U),
    ('V', &GL_V),
    ('W', &GL_W),
    ('X', &GL_X),
    ('Y', &GL_Y),
    ('Z', &GL_Z),
    ('0', &GL_D0),
    ('1', &GL_D1),
    ('2', &GL_D2),
    ('3', &GL_D3),
    ('4', &GL_D4),
    ('5', &GL_D5),
    ('6', &GL_D6),
    ('7', &GL_D7),
    ('8', &GL_D8),
    ('9', &GL_D9),
    ('-', &GL_DASH),
    ('.', &GL_DOT),
    (',', &GL_COMMA),
    (':', &GL_COLON),
    ('/', &GL_SLASH),
    ('(', &GL_LPAREN),
    (')', &GL_RPAREN),
    ('&', &GL_AMP),
    ('x', &GL_x),
    ('o', &GL_o),
    ('@', &GL_AT),
    (' ', &GL_SPACE),
    ('\'', &GL_QUOTE),
    ('"', &GL_DQUOTE),
    ('?', &GL_QMARK),
    ('!', &GL_BANG),
    (';', &GL_SEMI),
    ('+', &GL_PLUS),
    ('=', &GL_EQ),
    ('%', &GL_PCT),
];

/// the glyph for a character, or its uppercase form, or the dash: drafting.ts `G[ch] ?? G[ch.toUpperCase()] ?? G["-"]`
pub fn glyph(ch: char) -> &'static DraftGlyph {
    let up: Vec<char> = ch.to_uppercase().collect();
    for (k, v) in GLYPHS { if *k == ch { return v; } }
    if let Some(u) = up.first() { for (k, v) in GLYPHS { if k == u { return v; } } }
    for (k, v) in GLYPHS { if *k == '-' { return v; } }
    &GL_DASH
}

/// strokes a glyph costs the hand: straight segments (points-1) plus one per curve stroke
pub fn strokes(ch: char) -> usize { let g = glyph(ch); g.l.iter().map(|s| s.len().saturating_sub(1)).sum::<usize>() + g.c.len() }
pub fn stroke_count(text: &str) -> usize { text.chars().map(strokes).sum() }

/// width of a line of lettering, cap height `cap`, extra tracking `track` (drafting.ts `width`)
pub fn letter_width(text: &str, cap: f64, track: f64) -> f64 {
    let s = cap / 6.0;
    text.chars().map(|ch| glyph(ch).w * s + track * s).sum::<f64>() - track * s
}

// ------------------------------------------------ letter(): the hand that rules the lettering
// drafting.ts `letter`. The glyph frame T is the engine's: (px, py) in the 6-unit cap grid, slanted
// by `slant` (0.2 = the 68-degree incline of inclined gothic), scaled by cap/6, nudged per glyph.
//
// DIVERGENCE (record, do not tune): the TypeScript pen is `g.pen()` - wobble, taper, boil and a
// pressure model on the Gfx surface. The Rust tree has no Gfx, so this pen is spelled against
// Canvas: the centre line is displaced by gallery::displace for the tremor and filled as a tapered
// ribbon (gallery::ink_ribbon, shadow 0 so the lettering is not lit from one side). `boil` has no
// counterpart (it re-jitters per frame; a plate is one frame, so it cannot show), and
// reportText()/the text manifest is not ported - a Rust plate has no manifest row for lettering.

#[derive(Clone, Copy, PartialEq)]
pub enum Align { Left, Center, Right }

#[derive(Clone, Copy)]
pub struct LetterOpts {
    pub cap: f64, pub color: Rgba, pub seed: u32, pub align: Align,
    pub opacity: f64, pub track: f64, pub progress: f64, pub slant: f64,
}
impl Default for LetterOpts {
    fn default() -> Self {
        LetterOpts { cap: 12.0, color: [0.93, 0.96, 0.98, 1.0], seed: 1, align: Align::Left,
                     opacity: 0.95, track: 1.25, progress: 1.0, slant: 0.2 }
    }
}

/// the first `q` of a polyline by arc length (koiDrawKit::cut, which the lettering pen also needs)
pub fn cut_poly(s: &[P], q: f64) -> Vec<P> {
    if q >= 1.0 || s.len() < 2 { return s.to_vec(); }
    let mut cum = vec![0.0f64; s.len()];
    for i in 1..s.len() { cum[i] = cum[i - 1] + (s[i][0] - s[i - 1][0]).hypot(s[i][1] - s[i - 1][1]); }
    let want = cum[cum.len() - 1] * q.max(0.0);
    let mut out = vec![s[0]];
    for i in 1..s.len() {
        if cum[i] <= want { out.push(s[i]); continue; }
        let den = cum[i] - cum[i - 1];
        let f = if den != 0.0 { (want - cum[i - 1]) / den } else { 0.0 };
        out.push([s[i - 1][0] + (s[i][0] - s[i - 1][0]) * f, s[i - 1][1] + (s[i][1] - s[i - 1][1]) * f]);
        break;
    }
    if out.len() > 1 { out } else { vec![s[0], s[0]] }
}

fn pen_ribbon_old(c: &mut Canvas, pts: &[P], written: &mut f64, w: f64, o: &LetterOpts, seed: u32) {
    let p = if *written == f64::INFINITY { 1.0 } else { clamp(*written, 0.0, 1.0) };
    if *written != f64::INFINITY { *written -= 1.0; }
    if p <= 0.0 || pts.len() < 2 { return; }
    let line = cut_poly(pts, p);
    let wob = displace(&line, (w * 0.55).max(0.35), 0.06, 2, seed);
    let io = InkOpts { w, light: [0.0, 0.0], shadow: 0.0, taper: (0.35, 0.35), seed,
                       rough: w * 0.25, closed: false, side: 1.0, min: 0.18, swell: 0.0 };
    let ring = ink_ribbon(&wob, &io);
    if ring.len() < 3 { return; }
    let path = crate::gallery::trace(&ring, true);
    let col = [o.color[0], o.color[1], o.color[2], o.opacity as f32];
    c.fill(&path, &Paint::solid(col));
}

/// draw a line of inclined-gothic capitals; returns the line's width (drafting.ts `letter`)
pub fn letter(c: &mut Canvas, text: &str, x: f64, y: f64, o: &LetterOpts) -> f64 {
    let s = o.cap / 6.0;
    let mut r = crate::texpass::Rng::new(o.seed * 131 + 7);
    let w_total = letter_width(text, o.cap, o.track);
    if o.progress <= 0.0 { return w_total; }
    let mut cx = match o.align { Align::Left => x, Align::Center => x - w_total / 2.0, Align::Right => x - w_total };
    let mut written = if o.progress >= 1.0 { f64::INFINITY } else { o.progress * stroke_count(text) as f64 };
    let w = (1.1f64).max(o.cap * 0.115);
    for (i, ch) in text.chars().enumerate() {
        let g = glyph(ch);
        let dy = (r.next() - 0.5) * o.cap * 0.07;
        let k = 1.0 + (r.next() - 0.5) * 0.06;
        let frame = |px: f64, py: f64| -> P { [cx + (px + (6.0 - py) * o.slant) * s * k, y + dy + py * s * k] };
        let mut j = 0u32;
        for st in g.l {
            for q in 1..st.len() {
                let seg = [frame(st[q - 1][0], st[q - 1][1]), frame(st[q][0], st[q][1])];
                pen_ribbon_old(c, &seg, &mut written, w, o, o.seed + i as u32 * 37 + j * 11);
                j += 1;
            }
        }
        for st in g.c {
            let pts: Vec<P> = st.iter().map(|q| frame(q[0], q[1])).collect();
            pen_ribbon_old(c, &pts, &mut written, w, o, o.seed + i as u32 * 37 + j * 11);
            j += 1;
        }
        cx += (g.w + o.track) * s;
    }
    w_total
}

// ------------------------------------------------ g.pen: the engine's own pen, ported
// core.ts `pen`, `ribbon`, `jitter`, `densify`, `upTo` and the `Medium` table. This is the whole
// pressure model and it is small: a width that tapers at both ends, a width that breathes along the
// stroke (two sines, seeded), a rough edge, and an optional second thinner pass (the retrace) at
// 40% opacity. No state, no filters. Ported rather than approximated because it sets the weight of
// every letter a kit draws.
#[derive(Clone, Copy)]
pub struct Medium { pub nib: f64, pub taper: f64, pub pressure: f64, pub retrace: bool, pub wobble: f64, pub rough: f64 }
/// blueprintKit's DRAFT: a ruling pen in a human hand
pub const DRAFT: Medium = Medium { nib: 1.0, taper: 0.6, pressure: 0.75, retrace: false, wobble: 0.5, rough: 0.55 };

pub fn jitter(pts: &[P], amt: f64, seed: u32) -> Vec<P> {
    if amt <= 0.0 { return pts.to_vec(); }
    let mut r = crate::texpass::Rng::new(seed);
    pts.iter().map(|[x, y]| [x + (r.next() - 0.5) * 2.0 * amt, y + (r.next() - 0.5) * 2.0 * amt]).collect()
}

pub fn densify(s: &[P], step: f64) -> Vec<P> {
    let mut out = vec![s[0]];
    for i in 1..s.len() {
        let a = s[i - 1];
        let b = s[i];
        let n = (((b[0] - a[0]).hypot(b[1] - a[1]) / step).ceil() as usize).max(1);
        for k in 1..=n {
            out.push([a[0] + (b[0] - a[0]) * k as f64 / n as f64, a[1] + (b[1] - a[1]) * k as f64 / n as f64]);
        }
    }
    out
}

/// the first `progress` of a polyline by POINT COUNT (core.ts `upTo`, not by arc length)
pub fn up_to(s: &[P], progress: f64) -> Vec<P> {
    if progress >= 1.0 { return s.to_vec(); }
    let n = (s.len() - 1) as f64 * progress;
    let i = n.floor() as usize;
    let f = n - i as f64;
    let mut head: Vec<P> = s[..=i.min(s.len() - 1)].to_vec();
    if f > 1e-9 && i + 1 < s.len() {
        head.push([s[i][0] + (s[i + 1][0] - s[i][0]) * f, s[i][1] + (s[i + 1][1] - s[i][1]) * f]);
    }
    if head.len() > 1 { head } else { s[..2.min(s.len())].to_vec() }
}

/// centreline -> closed ribbon outline; `rough` is the pen's bite on the edge
pub fn ribbon(s0: &[P], width: f64, seed: u32, taper: f64, pressure: f64, rough: f64) -> Vec<P> {
    let s: Vec<P> = if rough > 0.0 { densify(s0, 1.5) } else { s0.to_vec() };
    let a = (seed % 17) as f64 * 0.37;
    let b = (seed % 11) as f64 * 0.53;
    let mut r = crate::texpass::Rng::new(seed * 31 + 7);
    let (mut l, mut rr): (Vec<P>, Vec<P>) = (Vec::new(), Vec::new());
    let n = s.len();
    for i in 0..n {
        let t = i as f64 / (n - 1).max(1) as f64;
        let p = s[i];
        let q = s[(i + 1).min(n - 1)];
        let o = s[i.saturating_sub(1)];
        let (dx, dy) = (q[0] - o[0], q[1] - o[1]);
        let len = dx.hypot(dy);
        let len = if len == 0.0 { 1.0 } else { len };
        let ends = (t / 0.14).min((1.0 - t) / 0.2).min(1.0);
        let tp = 1.0 - taper + taper * ends.max(0.04).powf(0.7);
        let pr = (1.0 - 0.26 * pressure + pressure * (0.3 * (t * 5.5 + a).sin() + 0.14 * (t * 17.0 + b).sin())).max(0.14);
        let w = width * tp * pr / 2.0;
        let j1 = (r.next() - 0.5) * rough;
        let j2 = (r.next() - 0.5) * rough;
        l.push([p[0] - (dy / len) * (w + j1), p[1] + (dx / len) * (w + j1)]);
        rr.push([p[0] + (dy / len) * (w + j2), p[1] - (dx / len) * (w + j2)]);
    }
    rr.reverse();
    l.extend(rr);
    l
}

#[derive(Clone, Copy)]
pub struct PenOpts { pub w: f64, pub color: Rgba, pub seed: u32, pub closed: bool, pub wobble: f64, pub boil: f64, pub taper: f64, pub opacity: f64, pub retrace: bool, pub progress: f64 }
impl Default for PenOpts {
    fn default() -> Self { PenOpts { w: 3.4, color: [0.24, 0.20, 0.22, 1.0], seed: 1, closed: false, wobble: 1.1, boil: 0.55, taper: 1.0, opacity: 0.96, retrace: true, progress: 1.0 } }
}

/// core.ts `g.pen`: the main ribbon, then the retrace pass at half width and 40% opacity
pub fn pen(c: &mut Canvas, pts: &[P], m: &Medium, o: &PenOpts, frame: u32) {
    if o.progress <= 0.0 || pts.len() < 2 { return; }
    let b = frame / 4;
    let mut ctrl: Vec<P> = pts.to_vec();
    if o.closed { ctrl.push(pts[0]); ctrl.push(pts[1 % pts.len()]); }
    let base = jitter(&ctrl, o.wobble * m.wobble, o.seed);
    let width = o.w * m.nib;
    let main = ribbon(&up_to(&crate::gallery::sample(&jitter(&base, o.boil, o.seed * 911 + b), false, 10), o.progress), width, o.seed, o.taper * m.taper, m.pressure, m.rough);
    let path = crate::gallery::trace(&main, true);
    c.fill(&path, &Paint::solid([o.color[0], o.color[1], o.color[2], o.opacity as f32]));
    if o.retrace && m.retrace {
        let re = ribbon(&up_to(&crate::gallery::sample(&jitter(&base, o.boil + 1.3 * m.wobble, o.seed * 577 + b), false, 10), o.progress), width * 0.5, o.seed + 5, 1.0, m.pressure, m.rough);
        let p2 = crate::gallery::trace(&re, true);
        c.fill(&p2, &Paint::solid([o.color[0], o.color[1], o.color[2], (o.opacity * 0.4) as f32]));
    }
}

/// drafting.ts `letter`, now on the engine's pen: each stroke is a g.pen call with the pen's
/// wobble 0.25 and taper 0.35, drawn in the order a hand makes them, cut by `progress`.
pub fn letter_pen(c: &mut Canvas, text: &str, x: f64, y: f64, o: &LetterOpts) -> f64 {
    let s = o.cap / 6.0;
    let mut r = crate::texpass::Rng::new(o.seed * 131 + 7);
    let w_total = letter_width(text, o.cap, o.track);
    if o.progress <= 0.0 { return w_total; }
    let mut cx = match o.align { Align::Left => x, Align::Center => x - w_total / 2.0, Align::Right => x - w_total };
    let mut written = if o.progress >= 1.0 { f64::INFINITY } else { o.progress * stroke_count(text) as f64 };
    let w = (1.1f64).max(o.cap * 0.115);
    for (i, ch) in text.chars().enumerate() {
        let g = glyph(ch);
        let dy = (r.next() - 0.5) * o.cap * 0.07;
        let k = 1.0 + (r.next() - 0.5) * 0.06;
        let frame = |px: f64, py: f64| -> P { [cx + (px + (6.0 - py) * o.slant) * s * k, y + dy + py * s * k] };
        let mut j = 0u32;
        let mut one = |pts: &[P], c: &mut Canvas, written: &mut f64, j: u32| {
            let p = if *written == f64::INFINITY { 1.0 } else { clamp(*written, 0.0, 1.0) };
            if *written != f64::INFINITY { *written -= 1.0; }
            if p <= 0.0 { return; }
            let po = PenOpts { w, color: o.color, seed: o.seed + i as u32 * 37 + j * 11, closed: false,
                               wobble: 0.25, boil: 0.0, taper: 0.35, opacity: o.opacity, retrace: false, progress: p };
            pen(c, pts, &DRAFT, &po, 0);
        };
        for st in g.l {
            for q in 1..st.len() {
                one(&[frame(st[q - 1][0], st[q - 1][1]), frame(st[q][0], st[q][1])], c, &mut written, j);
                j += 1;
            }
        }
        for st in g.c {
            let pts: Vec<P> = st.iter().map(|q| frame(q[0], q[1])).collect();
            one(&pts, c, &mut written, j);
            j += 1;
        }
        cx += (g.w + o.track) * s;
    }
    w_total
}

