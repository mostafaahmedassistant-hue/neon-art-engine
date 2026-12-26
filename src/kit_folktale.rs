// FOLK-TALE KIT. The marks of a Russian folk-tale storybook painting, where DEPTH IS THE MEDIUM,
// ported from the engine's `folkTaleKit.ts` (435 lines, 0.18.0): the same object is painted opaque
// and rich in the foreground, thin and pale in the middle distance, and left as a bare graphite
// drawing on the cream sheet at the back. Every mark takes a depth `d` (0 at the viewer's feet, 1 at
// the horizon) and a progress `p` (0..1, exactly the finished mark at 1).
//
// Ported here: pencil / sketch (graphite with pressure breaks and a faint retrace), gouache (body
// colour with dry-brush drags, sponge mottle and a settled rim), reveal (the wet brush front), faded
// (paint dissolved through a gradient mask), ramp (the mask helper), stroke (a tapered painted
// ribbon), leaf / lineLeaf, and petal. NOT ported yet, because the plate does not call them:
// sunflower, daisy, bell, dogRose, umbel, blade/grass, limb, pumpkin, gourdLeaf, tendril, glowBand.
//
// Named divergences from the TypeScript, both recorded in STATE.md:
//   - `faded` composites a scratch canvas through a mask by multiplying alpha per pixel, which is
//     what the engine's `destination-in` with a gradient does; there is no composite-op API here.
//   - `fractal` is called with tile 0 (the engine's default). `gallery.rs` currently calls the
//     noise with tile 512, which is a different field; kits that use gallery::blob/displace need
//     that fixed once, in gallery.rs, not per kit.
use crate::canvas::{Canvas, Paint, Path};
use crate::gallery::{self, P};
use crate::texpass::{Noise, Rng};

pub const KIT: &str = "folkTale";
pub const PAPER: &str = "#f4edda";
pub const HAZE: &str = "#f2e9c9";
pub const GRAPH: &str = "#6f665a";
/// toward the sun: low, upper left
pub const LIGHT: P = [-0.6, -0.8];

/// the engine's `fractal(seed, x, y, fx, fy, oct)` with its default tile of 0 (non-periodic)
pub fn fractal(seed: i64, x: f64, y: f64, fx: f64, fy: f64, oct: u32) -> f64 {
    let mut n = Noise::new();
    n.fractal(seed, x, y, fx, fy, oct, 0.0)
}

pub fn lighten(c: &str, k: f64) -> String { gallery::mix(c, "#fffbe8", gallery::clamp(k, 0.0, 1.0)) }
pub fn darken(c: &str, k: f64) -> String { gallery::mix(c, "#17170d", gallery::clamp(k, 0.0, 1.0)) }
pub fn far(c: &str, d: f64) -> String { gallery::mix(c, HAZE, gallery::clamp(d, 0.0, 1.0) * 0.85) }

pub type Box4 = [f64; 4];

// ---------------------------------------------------------------- geometry
pub fn bbox(pts: &[P]) -> Box4 {
    let (mut x0, mut y0, mut x1, mut y1) = (1e9f64, 1e9f64, -1e9f64, -1e9f64);
    for p in pts { x0 = x0.min(p[0]); y0 = y0.min(p[1]); x1 = x1.max(p[0]); y1 = y1.max(p[1]); }
    [x0, y0, x1, y1]
}

pub fn len(s: &[P]) -> f64 {
    let mut l = 0.0;
    for i in 1..s.len() { l += (s[i][0] - s[i - 1][0]).hypot(s[i][1] - s[i - 1][1]); }
    l
}

pub fn cut_at(s: &[P], p: f64) -> Vec<P> {
    if p >= 1.0 { return s.to_vec(); }
    if p <= 0.0 { return vec![s[0]]; }
    let n = (s.len() - 1) as f64 * p;
    let i = n.floor() as usize;
    let f = n - i as f64;
    let mut out = s[..=i].to_vec();
    if f > 1e-9 && i + 1 < s.len() {
        out.push([s[i][0] + (s[i + 1][0] - s[i][0]) * f, s[i][1] + (s[i + 1][1] - s[i][1]) * f]);
    }
    out
}

fn tan(s: &[P], i: usize) -> P {
    let a = s[i.saturating_sub(1)];
    let b = s[(i + 1).min(s.len() - 1)];
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = dx.hypot(dy);
    let l = if l == 0.0 { 1.0 } else { l };
    [dx / l, dy / l]
}

/// centreline + half-width -> closed outline (left side out, right side back)
pub fn ribbon_of(s: &[P], hw: impl Fn(f64) -> f64) -> Vec<P> {
    let n = s.len();
    let (mut l, mut r) = (Vec::with_capacity(n), Vec::with_capacity(n));
    for i in 0..n {
        let t = i as f64 / (n.max(2) - 1) as f64;
        let [dx, dy] = tan(s, i);
        let w = hw(t);
        l.push([s[i][0] - dy * w, s[i][1] + dx * w]);
        r.push([s[i][0] + dy * w, s[i][1] - dx * w]);
    }
    r.reverse();
    l.extend(r);
    l
}

pub fn smooth(pts: &[P], per: usize, closed: bool) -> Vec<P> { gallery::sample(pts, closed, per) }

// ---------------------------------------------------------------- pencil
#[derive(Clone)]
pub struct Line { pub pts: Vec<P>, pub seed: u32, pub w: f64, pub a: f64, pub closed: bool, pub per: usize, pub col: String, pub retrace: bool }

impl Line {
    pub fn new(pts: &[P], seed: u32) -> Line {
        Line { pts: pts.to_vec(), seed, w: 1.1, a: 0.72, closed: false, per: 6, col: GRAPH.to_string(), retrace: true }
    }
}

/// Graphite on a cream cartridge sheet: a soft HB line whose weight and darkness breathe with the
/// pressure of the hand, lighter where it starts and lifts, with a faint second pass.
pub fn pencil(c: &mut Canvas, l: &Line, p: f64) {
    if p <= 0.0 || l.pts.len() < 2 { return; }
    let mut r = Rng::new(l.seed * 13 + 1);
    let mut ctrl = l.pts.clone();
    if l.closed { ctrl.push(l.pts[0]); }
    let mut pass = |jit: f64, alpha: f64, wk: f64, sd: u32, r: &mut Rng, c: &mut Canvas| {
        let j: Vec<P> = ctrl.iter().map(|q| [q[0] + (r.next() - 0.5) * jit, q[1] + (r.next() - 0.5) * jit]).collect();
        let s = gallery::sample(&j, false, l.per);
        let n = s.len();
        let m = if p >= 1.0 { n } else { ((n as f64 * p).ceil() as usize).max(2).min(n) };
        let mut i = 0;
        while i + 1 < m {
            let t = i as f64 / (n.max(2) - 1) as f64;
            let nz = fractal(sd as i64, i as f64 * 0.19, 3.7, 1.0, 1.0, 2);
            let end = (t / 0.07 + 0.4).min((1.0 - t) / 0.09 + 0.35).min(1.0);
            let al = alpha * gallery::clamp(0.4 + 0.85 * nz, 0.0, 1.0) * end;
            let lw = l.w * wk * (0.7 + 0.6 * nz);
            let mut path = Path::new();
            path.move_to(s[i][0] as f32, s[i][1] as f32);
            for k in (i + 1)..=((i + 3).min(m - 1)) { path.line_to(s[k][0] as f32, s[k][1] as f32); }
            c.stroke(&path, lw as f32, &Paint::solid(gallery::rgba(&l.col, al)));
            i += 3;
        }
    };
    pass(0.9, l.a, 1.0, l.seed, &mut r, c);
    if l.retrace { pass(1.8, l.a * 0.3, 0.6, l.seed + 77, &mut r, c); }
}

/// a sketch is lines drawn one after another; each gets time in proportion to its length
pub fn sketch(c: &mut Canvas, lines: &[Line], p: f64) {
    if p <= 0.0 { return; }
    if p >= 1.0 { for l in lines { pencil(c, l, 1.0); } return; }
    let ls: Vec<f64> = lines.iter().map(|l| len(&l.pts) + 12.0).collect();
    let tot: f64 = ls.iter().sum();
    let mut acc = 0.0;
    let at = p * tot;
    for (i, l) in lines.iter().enumerate() {
        if acc >= at { break; }
        pencil(c, l, gallery::clamp((at - acc) / ls[i], 0.0, 1.0));
        acc += ls[i];
    }
}

// ---------------------------------------------------------------- paint
pub struct Tex { pub cols: Vec<String>, pub n: usize, pub len: f64, pub w: f64, pub ang: f64, pub jit: f64, pub a: f64 }
pub struct Mottle { pub cols: Vec<String>, pub n: usize, pub r: f64, pub a: f64, pub freq: f64 }

pub struct Gouache {
    pub seed: u32, pub a: f64,
    pub tex: Option<Tex>, pub mottle: Option<Mottle>,
    pub rim: Option<String>, pub rim_w: f64, pub rim_a: f64, pub wob: f64,
}

impl Gouache {
    pub fn flat(seed: u32) -> Gouache {
        Gouache { seed, a: 1.0, tex: None, mottle: None, rim: None, rim_w: 2.0, rim_a: 0.4, wob: 0.0 }
    }
}

fn trace_path(pts: &[P], closed: bool) -> Path { gallery::trace(pts, closed) }

fn ellipse(cx: f64, cy: f64, rx: f64, ry: f64, rot: f64) -> Path {
    let n = 48;
    let mut p = Path::new();
    for i in 0..n {
        let a = i as f64 / n as f64 * std::f64::consts::PI * 2.0;
        let (x, y) = (rx * a.cos(), ry * a.sin());
        let px = cx + x * rot.cos() - y * rot.sin();
        let py = cy + x * rot.sin() + y * rot.cos();
        if i == 0 { p.move_to(px as f32, py as f32); } else { p.line_to(px as f32, py as f32); }
    }
    p.close();
    p
}

/// Opaque body colour. The shape's edge wobbles as a brush-cut edge does, the paint is dragged dry
/// over itself inside the shape, and it settles slightly darker along its rim.
pub fn gouache(c: &mut Canvas, poly: &[P], col: &str, o: &Gouache) {
    let mut r = Rng::new(o.seed * 7 + 5);
    let s: Vec<P> = if o.wob > 0.0 {
        poly.iter().map(|q| [
            q[0] + (fractal(o.seed as i64, q[0] * 0.05, q[1] * 0.05, 1.0, 1.0, 2) - 0.5) * o.wob,
            q[1] + (fractal(o.seed as i64 + 3, q[0] * 0.05, q[1] * 0.05, 1.0, 1.0, 2) - 0.5) * o.wob,
        ]).collect()
    } else { poly.to_vec() };
    c.fill(&trace_path(&s, true), &Paint::solid(gallery::rgba(col, o.a)));
    if o.tex.is_none() && o.mottle.is_none() && o.rim.is_none() { return; }
    let [x0, y0, x1, y1] = bbox(&s);
    let (bw, bh) = (x1 - x0, y1 - y0);
    c.save();
    c.clip_path(&trace_path(&s, true));
    // (the mask stack is separate from save/restore: pop it explicitly)
    if let Some(t) = &o.tex {
        for i in 0..t.n {
            let col = &t.cols[i % t.cols.len()];
            let (x, y) = (x0 + r.next() * bw, y0 + r.next() * bh);
            let ang = t.ang + (r.next() - 0.5) * t.jit;
            let l = t.len * (0.5 + r.next() * 0.7);
            // a drag: three or four bristle lines, each its own length, opacity and weight
            let (dx, dy) = (ang.cos(), ang.sin());
            let (nx, ny) = (-dy, dx);
            let k = 3.0 + (r.next() * 2.0).floor();
            let bow = (r.next() - 0.5) * l * 0.18;
            for b in 0..(k as i32) {
                let off = (b as f64 - (k - 1.0) / 2.0) * t.w * 0.5 + (r.next() - 0.5) * t.w * 0.3;
                let l0 = l * r.next() * 0.3;
                let l1 = l * (0.6 + r.next() * 0.4);
                let al = t.a * o.a * (0.3 + 0.7 * r.next());
                let lw = t.w * (0.22 + 0.3 * r.next());
                let (ax, ay) = (x + dx * l0 + nx * off, y + dy * l0 + ny * off);
                let (bx, by) = (x + dx * l1 + nx * off, y + dy * l1 + ny * off);
                let mut path = Path::new();
                path.move_to(ax as f32, ay as f32);
                path.quad_to(((ax + bx) / 2.0 + nx * bow) as f32, ((ay + by) / 2.0 + ny * bow) as f32, bx as f32, by as f32);
                c.stroke(&path, lw as f32, &Paint::solid(gallery::rgba(col, al)));
            }
        }
    }
    if let Some(m) = &o.mottle {
        let fq = m.freq;
        let mut i = 0;
        let mut tries = 0;
        while i < m.n && tries < m.n * 4 {
            tries += 1;
            let (x, y) = (x0 + r.next() * bw, y0 + r.next() * bh);
            if fractal(o.seed as i64 + 11, x * fq, y * fq, 1.0, 1.0, 2) < 0.47 + r.next() * 0.12 { continue; }
            i += 1;
            let rr = m.r * (0.35 + r.next() * 0.8);
            let al = m.a * (0.4 + 0.6 * r.next()) * o.a;
            let col = &m.cols[i % m.cols.len()];
            let e = ellipse(x, y, rr, rr * (0.55 + r.next() * 0.4), r.next() * 3.0);
            c.fill(&e, &Paint::solid(gallery::rgba(col, al)));
        }
    }
    if let Some(rim) = &o.rim {
        c.stroke(&trace_path(&s, true), (o.rim_w * 2.0) as f32, &Paint::solid(gallery::rgba(rim, o.rim_a * o.a)));
    }
    c.pop_mask();
    c.restore();
}

/// the brush front: clip to the part of the plane a sweep along `ang` has reached at progress p
pub fn reveal(c: &mut Canvas, b: Box4, ang: f64, p: f64, seed: u32, f: impl FnOnce(&mut Canvas)) {
    if p >= 1.0 { f(c); return; }
    if p <= 0.0 { return; }
    let (dx, dy) = (ang.cos(), ang.sin());
    let cs: [P; 4] = [[b[0], b[1]], [b[2], b[1]], [b[0], b[3]], [b[2], b[3]]];
    let (mut u0, mut u1, mut v0, mut v1) = (1e9f64, -1e9f64, 1e9f64, -1e9f64);
    for [x, y] in cs {
        let u = x * dx + y * dy;
        let v = -x * dy + y * dx;
        u0 = u0.min(u); u1 = u1.max(u); v0 = v0.min(v); v1 = v1.max(v);
    }
    let amp = ((u1 - u0) * 0.12 + 6.0).min(60.0);
    let thr = u0 - amp + (u1 - u0 + 2.0 * amp) * p;
    let to_xy = |u: f64, v: f64| -> P { [u * dx - v * dy, u * dy + v * dx] };
    let mut pts: Vec<P> = vec![to_xy(u0 - 50.0, v0 - 50.0)];
    let mut v = v0 - 50.0;
    while v <= v1 + 50.0 {
        pts.push(to_xy(thr + (fractal(seed as i64, v * 0.018, p * 2.0, 1.0, 1.0, 2) - 0.5) * amp * 2.0, v));
        v += 8.0;
    }
    pts.push(to_xy(thr, v1 + 50.0));
    pts.push(to_xy(u0 - 50.0, v1 + 50.0));
    c.save();
    c.clip_path(&trace_path(&pts, true));
    f(c);
    c.pop_mask();
    c.restore();
}

/// a linear ramp of opacity across a box (stops as [t, alpha]) - the mask `faded` dissolves through
pub fn ramp_mask(b: Box4, a: P, bb: P, stops: &[(f64, f64)]) -> impl Fn(f64, f64) -> f64 {
    let (dx, dy) = (bb[0] - a[0], bb[1] - a[1]);
    let l2 = (dx * dx + dy * dy).max(1e-9);
    let st: Vec<(f64, f64)> = stops.to_vec();
    let _ = b;
    move |x: f64, y: f64| {
        let t = (((x - a[0]) * dx + (y - a[1]) * dy) / l2).clamp(0.0, 1.0);
        if t <= st[0].0 { return gallery::clamp(st[0].1, 0.0, 1.0); }
        for i in 1..st.len() {
            if t <= st[i].0 {
                let f = (t - st[i - 1].0) / (st[i].0 - st[i - 1].0);
                return gallery::clamp(st[i - 1].1 + (st[i].1 - st[i - 1].1) * f, 0.0, 1.0);
            }
        }
        gallery::clamp(st[st.len() - 1].1, 0.0, 1.0)
    }
}

/// paint that thins out into bare drawing: draw on a scratch sheet, keep it through a gradient mask
pub fn faded(c: &mut Canvas, b: Box4, mask: impl Fn(f64, f64) -> f64, draw: impl FnOnce(&mut Canvas)) {
    let (w, h) = c.size();
    let (x0, y0, x1, y1) = ((b[0].floor().max(0.0) as usize).saturating_sub(2), (b[1].floor().max(0.0) as usize).saturating_sub(2), (b[2].ceil() as usize + 2).min(w), (b[3].ceil() as usize + 2).min(h));
    if x1 <= x0 || y1 <= y0 { return; }
    let mut s = Canvas::new(w, h);
    s.clip_rect(x0 as f32, y0 as f32, (x1 - x0) as f32, (y1 - y0) as f32);
    draw(&mut s);
    {
        let px = s.pixels_mut();
        for y in y0..y1 {
            for x in x0..x1 {
                let i = (y * w + x) * 4;
                let m = mask(x as f64, y as f64) as f32;
                for k in 0..4 { px[i + k] *= m; }
            }
        }
    }
    s.compose_at(c, 0.0, 0.0);
}

/// a tapered painted stroke (stems, twigs, blades, veins): a ribbon, grown from its base
pub fn stroke(c: &mut Canvas, ctrl: &[P], w0: f64, w1: f64, col: &str, a: f64, p: f64, per: usize) {
    if p <= 0.0 { return; }
    let s = cut_at(&smooth(ctrl, per, false), p);
    let full = p >= 1.0;
    let poly = ribbon_of(&s, |t| { let tt = if full { t } else { t * p }; ((w0 + (w1 - w0) * tt) / 2.0).max(0.15) });
    c.fill(&trace_path(&poly, true), &Paint::solid(gallery::rgba(col, a)));
}

// ---------------------------------------------------------------- leaves
#[derive(Clone)]
pub struct Leaf { pub x: f64, pub y: f64, pub a: f64, pub len: f64, pub wid: f64, pub col: String, pub seed: u32, pub bend: f64, pub d: f64, pub serr: f64, pub vein: Option<String>, pub stalk: f64, pub round: f64, pub cord: f64, pub tri: bool }

pub struct Geom { pub c: Vec<P>, pub left: Vec<P>, pub right: Vec<P>, pub outline: Vec<P>, pub n: usize, pub ia: usize }

pub fn leaf_geom(l: &Leaf) -> Geom {
    let n = if l.serr != 0.0 { 30 } else { 16 };
    let (ux, uy) = (l.a.cos(), l.a.sin());
    let (vx, vy) = (-uy, ux);
    let st = l.stalk;
    let bend = l.bend;
    let round = l.round;
    let cord = l.cord;
    let mut c: Vec<P> = Vec::new();
    let mut ts: Vec<f64> = Vec::new();
    for i in 0..n {
        let t = -cord + ((1.0 + cord) * i as f64) / (n - 1) as f64;
        let u = st + l.len * t;
        let v = bend * l.len * t.max(0.0).powi(2);
        c.push([l.x + ux * u + vx * v, l.y + uy * u + vy * v]);
        ts.push(t);
    }
    let hw = |i: usize| -> f64 {
        let uu = (ts[i] + cord) / (1.0 + cord);
        let b = (l.wid / 2.0) * (std::f64::consts::PI * uu.min(1.0).powf(round)).sin().powf(if cord != 0.0 { 0.5 } else { 0.85 });
        if l.serr != 0.0 { b * (1.0 + if i % 2 == 1 { l.serr } else { -l.serr * 0.4 }) } else { b }
    };
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for i in 0..n {
        let [dx, dy] = tan(&c, i);
        let w = hw(i);
        left.push([c[i][0] - dy * w, c[i][1] + dx * w]);
        right.push([c[i][0] + dy * w, c[i][1] - dx * w]);
    }
    let ia = (((cord / (1.0 + cord)) * (n - 1) as f64).round() as usize).min(n - 1);
    let mut rr = right.clone();
    rr.reverse();
    let mut outline = left.clone();
    outline.extend(rr);
    Geom { c, left, right, outline, n, ia }
}

fn idx_of(g: &Geom, t: f64, cord: f64) -> usize {
    ((((t + cord) / (1.0 + cord)) * (g.n - 1) as f64).round() as i64).clamp(0, g.n as i64 - 1) as usize
}

/// the sun side of a leaf: whichever half's normal faces the light
fn lit_left(l: &Leaf) -> bool {
    let (vx, vy) = (-l.a.sin(), l.a.cos());
    vx * LIGHT[0] + vy * LIGHT[1] > 0.0
}

pub fn leaf(c: &mut Canvas, l: &Leaf, p: f64) {
    if p <= 0.0 { return; }
    if l.d >= 0.93 { line_leaf(c, l, p, None); return; }
    let g = leaf_geom(l);
    let grow = gallery::clamp(p / 0.6, 0.0, 1.0);
    let det = gallery::clamp((p - 0.6) / 0.4, 0.0, 1.0);
    let mut r = Rng::new(l.seed);
    let a = 1.0 - 0.5 * l.d;
    let lit = far(&lighten(&l.col, 0.16), l.d);
    let shd = far(&darken(&l.col, 0.2), l.d);
    let k = ((g.n as f64 * grow).ceil() as usize).max(2).min(g.n);
    let half_l: Vec<P> = { let mut v = g.c[..k].to_vec(); let mut q = g.left[..k].to_vec(); q.reverse(); v.extend(q); v };
    let half_r: Vec<P> = { let mut v = g.c[..k].to_vec(); let mut q = g.right[..k].to_vec(); q.reverse(); v.extend(q); v };
    let ll = lit_left(l);
    if l.stalk != 0.0 {
        stroke(c, &[[l.x, l.y], g.c[g.ia]], (l.wid * 0.05).max(1.6), (l.wid * 0.04).max(1.2), &far(&darken(&l.col, 0.2), l.d), a, 1.0, 6);
    }
    let mid = far(&l.col, l.d);
    let mut o = Gouache::flat(l.seed);
    o.a = a;
    gouache(c, &half_l, &if ll { gallery::mix(&mid, &lit, 0.55) } else { gallery::mix(&mid, &shd, 0.55) }, &o);
    let mut o2 = Gouache::flat(l.seed + 1);
    o2.a = a;
    gouache(c, &half_r, &if ll { gallery::mix(&mid, &shd, 0.55) } else { gallery::mix(&mid, &lit, 0.55) }, &o2);
    // the brush lay-in: strokes pulled from the midrib out along the side veins
    if grow >= 1.0 && l.d < 0.85 {
        for (half, side, is_lit) in [(&half_l, &g.left, ll), (&half_r, &g.right, !ll)] {
            c.save();
            c.clip_path(&trace_path(half, true));
            let ns = ((l.len / 4.5).max(5.0) * (1.0 - l.d * 0.5)).round();
            for _ in 0..(ns as usize) {
                let t = 0.02 + r.next() * 0.95;
                let bi = idx_of(&g, t, l.cord);
                let base = g.c[bi];
                let e = side[idx_of(&g, (t + 0.1).min(1.0), l.cord)];
                let from = gallery::lerp_p(base, e, r.next() * 0.25);
                let to = gallery::lerp_p(base, e, 0.65 + r.next() * 0.45);
                let col = if is_lit { gallery::mix(&lit, &lighten(&l.col, 0.35), r.next() * 0.6) } else { gallery::mix(&shd, &darken(&l.col, 0.4), r.next() * 0.6) };
                stroke(c, &[from, gallery::lerp_p(from, to, 0.5), to], (l.wid * (0.07 + r.next() * 0.08)).max(1.4), (l.wid * 0.03).max(0.6), &far(&col, l.d), (0.3 + r.next() * 0.35) * a, 1.0, 3);
            }
            c.pop_mask();
            c.restore();
        }
    }
    if det <= 0.0 { return; }
    let o_pts = &g.outline;
    let area = l.len * l.wid * 0.6;
    let tex = 1.0 - l.d;
    let [bx0, by0, bx1, by1] = bbox(o_pts);
    c.save();
    c.clip_path(&trace_path(o_pts, true));
    // dry-brush texture: short drags along the leaf, then light flecks where the brush skipped
    let nd = ((area / 90.0) * det * tex).round() as usize;
    for _ in 0..nd {
        let col = if r.next() < 0.5 { darken(&l.col, 0.3) } else { lighten(&l.col, 0.08) };
        let (x, y) = (bx0 + r.next() * (bx1 - bx0), by0 + r.next() * (by1 - by0));
        let al = (0.1 + r.next() * 0.16) * a;
        let lw = 1.0 + r.next() * (l.wid * 0.04).max(1.0);
        let an = l.a + if r.next() < 0.5 { 0.7 } else { -0.7 } + (r.next() - 0.5) * 0.5;
        let ll2 = l.wid * (0.08 + r.next() * 0.18);
        let mut path = Path::new();
        path.move_to(x as f32, y as f32);
        path.line_to((x + an.cos() * ll2) as f32, (y + an.sin() * ll2) as f32);
        c.stroke(&path, lw as f32, &Paint::solid(gallery::rgba(&col, al)));
    }
    let nm = ((area / 22.0) * det * tex).round() as usize;
    let mut i = 0;
    let mut t = 0;
    while i < nm && t < nm * 4 {
        t += 1;
        let (x, y) = (bx0 + r.next() * (bx1 - bx0), by0 + r.next() * (by1 - by0));
        if fractal(l.seed as i64, x * 0.08, y * 0.08, 1.0, 1.0, 2) < 0.52 { continue; }
        i += 1;
        let ll2 = 0.8 + r.next() * (l.wid * 0.05).max(1.2);
        let an = r.next() * 3.14;
        let al = (0.14 + r.next() * 0.24) * a;
        let col = if r.next() < 0.7 { lighten(&l.col, 0.45) } else { darken(&l.col, 0.4) };
        let lw = 0.6 + r.next() * (l.wid * 0.022).max(0.6);
        let mut path = Path::new();
        path.move_to(x as f32, y as f32);
        path.line_to((x + an.cos() * ll2) as f32, (y + an.sin() * ll2) as f32);
        c.stroke(&path, lw as f32, &Paint::solid(gallery::rgba(&col, al)));
    }
    // veins: the midrib, side veins leaving it outward and curving toward the tip
    let vcol = far(&l.vein.clone().unwrap_or_else(|| lighten(&l.col, 0.42)), l.d);
    let nv = (l.len / 20.0).round().clamp(3.0, 8.0);
    let shown = (nv * det).round() as usize;
    let vw = (l.wid * 0.022).max(0.55);
    let mid_end = (g.ia + 2).max(idx_of(&g, 0.94, l.cord)).min(g.n);
    stroke(c, &g.c[g.ia..mid_end.min(g.n)], (l.wid * 0.045).max(0.9), 0.3, &vcol, 0.75 * a, det, 6);
    if l.tri {
        for side in [&g.left, &g.right] {
            stroke(c, &[g.c[g.ia], gallery::lerp_p(g.c[idx_of(&g, 0.1, l.cord)], side[idx_of(&g, 0.12, l.cord)], 0.6), gallery::lerp_p(g.c[idx_of(&g, 0.45, l.cord)], side[idx_of(&g, 0.5, l.cord)], 0.72)], vw * 1.4, 0.3, &vcol, 0.6 * a, det, 6);
        }
    }
    for i in 0..shown {
        let t = 0.1 + (0.72 * (i as f64 + 0.5)) / nv;
        let bi = idx_of(&g, t, l.cord);
        let base = g.c[bi];
        let fwd = idx_of(&g, (t + 0.16).min(1.0), l.cord);
        for side in [&g.left, &g.right] {
            stroke(c, &[base, gallery::lerp_p(base, side[bi], 0.5), gallery::lerp_p(base, side[fwd], 0.8)], vw, 0.2, &vcol, (0.28 + r.next() * 0.18) * a, det, 6);
        }
    }
    // the settled rim
    c.stroke(&trace_path(o_pts, true), (l.wid * 0.03).max(1.2) as f32, &Paint::solid(gallery::rgba(&far(&darken(&l.col, 0.5), l.d), 0.3 * a * det)));
    c.pop_mask();
    c.restore();
}

pub fn line_leaf(c: &mut Canvas, l: &Leaf, p: f64, wash: Option<&str>) {
    let g = leaf_geom(l);
    if let Some(w) = wash {
        if p >= 0.5 { c.fill(&trace_path(&g.outline, true), &Paint::solid(gallery::rgba(w, 0.35))); }
    }
    let outline: Vec<P> = g.outline.iter().step_by(2).copied().collect();
    let mut ln = Line::new(&outline, l.seed);
    ln.w = 0.8; ln.a = 0.55; ln.closed = true; ln.per = 4; ln.retrace = false;
    pencil(c, &ln, gallery::clamp(p / 0.8, 0.0, 1.0));
    if p > 0.8 {
        let mid: Vec<P> = g.c.iter().step_by(3).copied().collect();
        let mid = &mid[..mid.len().saturating_sub(1)];
        let mut ln = Line::new(mid, l.seed + 3);
        ln.w = 0.6; ln.a = 0.4; ln.per = 4; ln.retrace = false;
        pencil(c, &ln, gallery::clamp((p - 0.8) / 0.2, 0.0, 1.0));
    }
}

// ---------------------------------------------------------------- flowers
/// One sunflower petal: a lanceolate ray, creased down the middle, the sun half lighter, painted in
/// streaks along its length, darker where it tucks under the disc.
#[allow(clippy::too_many_arguments)]
pub fn petal(c: &mut Canvas, cx: f64, cy: f64, ang: f64, r0: f64, l: f64, w: f64, lit: &str, shd: &str, seed: u32, grow: f64, a: f64) {
    let mut r = Rng::new(seed);
    let bend = (r.next() - 0.5) * 0.35;
    let ll = l * grow;
    let n = 9;
    let mut s: Vec<P> = Vec::new();
    for i in 0..n {
        let t = i as f64 / (n - 1) as f64;
        let rr = r0 + ll * t;
        let aa = ang + bend * t * t * (l / rr.max(1.0)) * 0.6;
        s.push([cx + aa.cos() * rr, cy + aa.sin() * rr]);
    }
    let hw = |t: f64| -> f64 { (w / 2.0) * (std::f64::consts::PI * (t * 0.97 + 0.03).min(1.0).powf(0.62)).sin().powf(0.8) };
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for i in 0..n {
        let [dx, dy] = tan(&s, i);
        let h = hw(i as f64 / (n - 1) as f64);
        left.push([s[i][0] - dy * h, s[i][1] + dx * h]);
        right.push([s[i][0] + dy * h, s[i][1] - dx * h]);
    }
    let lft = (ang + std::f64::consts::PI / 2.0).cos() * LIGHT[0] + (ang + std::f64::consts::PI / 2.0).sin() * LIGHT[1] > 0.0;
    let body_l: Vec<P> = { let mut v = s.clone(); let mut q = left.clone(); q.reverse(); v.extend(q); v };
    let body_r: Vec<P> = { let mut v = s.clone(); let mut q = right.clone(); q.reverse(); v.extend(q); v };
    c.fill(&trace_path(&body_l, true), &Paint::solid(gallery::rgba(if lft { lit } else { shd }, a)));
    c.fill(&trace_path(&body_r, true), &Paint::solid(gallery::rgba(if lft { shd } else { lit }, a)));
    // streaks along the ray and a darker root
    let streak = darken(shd, 0.25);
    for k in 0..5 {
        let off = (k as f64 - 2.0) * 0.17;
        let from = 1 + (r.next() * 2.0).floor() as usize;
        let to = (n - 2).saturating_sub((r.next() * 3.0).floor() as usize);
        let al = a * (0.18 + r.next() * 0.2);
        let lw = (w * 0.06).max(0.5);
        let mut path = Path::new();
        let mut first = true;
        for i in from..=to.min(n - 2) {
            let [dx, dy] = tan(&s, i);
            let h = hw(i as f64 / (n - 1) as f64) * off * 2.0;
            let (x, y) = (s[i][0] - dy * h, s[i][1] + dx * h);
            if first { path.move_to(x as f32, y as f32); first = false; } else { path.line_to(x as f32, y as f32); }
        }
        if !first { c.stroke(&path, lw as f32, &Paint::solid(gallery::rgba(&streak, al))); }
    }
    let outline: Vec<P> = { let mut v = left.clone(); let mut q = right.clone(); q.reverse(); v.extend(q); v };
    c.stroke(&trace_path(&outline, true), (w * 0.07).max(0.6) as f32, &Paint::solid(gallery::rgba(&darken(shd, 0.3), a * 0.35)));
    let mut path = Path::new();
    path.move_to(s[2][0] as f32, s[2][1] as f32);
    for i in 3..n - 1 { path.line_to(s[i][0] as f32, s[i][1] as f32); }
    c.stroke(&path, (w * 0.08).max(0.5) as f32, &Paint::solid(gallery::rgba(&lighten(lit, 0.5), a * 0.3)));
}

// ---------------------------------------------------------------- the plate
/// The driver plate: the cream sheet, bare graphite at the back, a middle-distance wash dissolved
/// through a gradient mask, a brush front across the far field, and opaque foreground petals. Same
/// calls, same order as `harness/kits/folkTale.ts`, the 0.18.0 reference.
fn draw(c: &mut Canvas) {
    let rad = |d: f64| d * std::f64::consts::PI / 180.0;
    c.clear(gallery::rgba(PAPER, 1.0));
    // back: the drawing itself
    let mut hills = vec![
        Line::new(&[[-20.0, 520.0], [160.0, 470.0], [330.0, 495.0], [520.0, 455.0], [700.0, 480.0], [880.0, 450.0], [1100.0, 470.0]], 11),
        Line::new(&[[-20.0, 560.0], [200.0, 540.0], [420.0, 555.0], [640.0, 535.0], [860.0, 552.0], [1100.0, 540.0]], 12),
    ];
    hills[0].w = 1.2; hills[0].a = 0.6;
    hills[1].w = 0.9; hills[1].a = 0.45;
    sketch(c, &hills, 1.0);
    let mut house = Line::new(&[[300.0, 500.0], [300.0, 400.0], [372.0, 352.0], [444.0, 400.0], [444.0, 500.0], [300.0, 500.0]], 13);
    house.closed = true; house.w = 1.2; house.a = 0.7;
    pencil(c, &house, 1.0);
    let mut door = Line::new(&[[336.0, 500.0], [336.0, 452.0], [372.0, 452.0], [372.0, 500.0]], 14);
    door.w = 1.0; door.a = 0.6;
    pencil(c, &door, 1.0);
    line_leaf(c, &Leaf { x: 190.0, y: 512.0, a: rad(-64.0), len: 132.0, wid: 58.0, col: "#7f8f5a".into(), seed: 5, bend: 0.0, d: 1.0, serr: 0.0, vein: None, stalk: 0.0, round: 0.78, cord: 0.0, tri: false }, 1.0, None);

    // middle: paint that thins out into the drawing
    let mask = ramp_mask([0.0, 430.0, 1080.0, 620.0], [0.0, 620.0], [0.0, 430.0], &[(0.0, 1.0), (0.55, 0.75), (1.0, 0.0)]);
    faded(c, [0.0, 430.0, 1080.0, 620.0], mask, |s| {
        gouache(s, &[[-20.0, 600.0], [180.0, 560.0], [400.0, 585.0], [620.0, 555.0], [860.0, 580.0], [1100.0, 560.0], [1100.0, 700.0], [-20.0, 700.0]], "#a8b271", &Gouache {
            seed: 21, a: 1.0, wob: 5.0, rim: Some("#7d8a4e".into()), rim_w: 2.0, rim_a: 0.3,
            tex: Some(Tex { cols: vec!["#9aa765".into(), "#b7c07f".into()], n: 44, len: 64.0, w: 13.0, ang: 0.08, jit: 0.3, a: 0.3 }),
            mottle: Some(Mottle { cols: vec!["#8f9b5c".into(), "#c2c98d".into()], n: 34, r: 17.0, a: 0.34, freq: 0.06 }),
        });
    });

    // the brush front over the far field
    reveal(c, [0.0, 600.0, 1080.0, 760.0], rad(6.0), 0.82, 44, |s| {
        gouache(s, &[[-20.0, 700.0], [240.0, 672.0], [520.0, 700.0], [780.0, 668.0], [1100.0, 692.0], [1100.0, 800.0], [-20.0, 800.0]], "#8fa25e", &Gouache {
            seed: 31, a: 1.0, wob: 0.0, rim: None, rim_w: 2.0, rim_a: 0.4,
            tex: Some(Tex { cols: vec!["#84975a".into(), "#a3b374".into()], n: 30, len: 58.0, w: 11.0, ang: 0.12, jit: 0.3, a: 0.26 }),
            mottle: Some(Mottle { cols: vec!["#76874e".into(), "#aebd7d".into()], n: 24, r: 15.0, a: 0.3, freq: 0.06 }),
        });
    });

    // foreground: petals and a disc
    let (cx, cy) = (720.0, 800.0);
    for i in 0..8 {
        let ang = (i as f64 / 8.0) * std::f64::consts::PI * 2.0 - 0.35;
        petal(c, cx, cy, ang, 44.0, 190.0, 96.0, "#e8a33a", "#c07a1c", 100 + i as u32, 1.0, 1.0);
    }
    gouache(c, &[[cx - 46.0, cy], [cx, cy - 46.0], [cx + 46.0, cy], [cx, cy + 46.0]], "#5a3a16", &Gouache {
        seed: 41, a: 1.0, wob: 0.0, rim: Some("#2d1d0b".into()), rim_w: 2.0, rim_a: 0.5,
        tex: None, mottle: Some(Mottle { cols: vec!["#6d4a1e".into(), "#3f2810".into()], n: 40, r: 9.0, a: 0.5, freq: 0.06 }),
    });
    stroke(c, &[[cx, cy + 40.0], [cx - 18.0, cy + 190.0], [cx + 6.0, cy + 330.0]], 14.0, 7.0, "#6f8a44", 1.0, 1.0, 6);
    for i in 0..3 {
        petal(c, 250.0, 900.0, -2.2 + i as f64 * 0.42, 24.0, 120.0, 62.0, "#d98a3c", "#a85c1c", 210 + i as u32, 1.0, 0.95);
    }
}

/// bilinear resample of an RGB buffer, for a plate asked for at another size
pub fn resample_rgb(src: &[u8], sw: usize, sh: usize, w: usize, h: usize) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 3];
    for y in 0..h {
        let sy = (y as f64 + 0.5) * sh as f64 / h as f64 - 0.5;
        let y0 = sy.floor().max(0.0) as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let fy = (sy - y0 as f64).clamp(0.0, 1.0);
        for x in 0..w {
            let sx = (x as f64 + 0.5) * sw as f64 / w as f64 - 0.5;
            let x0 = sx.floor().max(0.0) as usize;
            let x1 = (x0 + 1).min(sw - 1);
            let fx = (sx - x0 as f64).clamp(0.0, 1.0);
            for ch in 0..3 {
                let p = |xx: usize, yy: usize| src[(yy * sw + xx) * 3 + ch] as f64;
                let top = p(x0, y0) + (p(x1, y0) - p(x0, y0)) * fx;
                let bot = p(x0, y1) + (p(x1, y1) - p(x0, y1)) * fx;
                out[(y * w + x) * 3 + ch] = (top + (bot - top) * fy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

pub fn plates() -> usize { 1 }

pub fn manifest() -> &'static [(&'static str, &'static str)] {
    &[("folkTale", "a folk-tale sheet: bare graphite (pencil, sketch, lineLeaf) at the back, gouache thinned through a gradient mask in the middle, a brush front across the far field, opaque petals in front")]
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
    resample_rgb(&rgb, S, S, w, h)
}
