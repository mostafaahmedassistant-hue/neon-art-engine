//! kit_colouredpencil.rs: the coloured-pencil kit, ported from the engine's `colouredPencilKit.ts`
//! (0.18.0, 219 lines). A picture is an ordered list of PASSES; a pass is an ordered list of MARKS;
//! a mark is one pencil stroke (a centreline, a width, a colour, a pressure). The still is every
//! pass complete.
//!
//! Wax-based coloured pencil only deposits on the TOOTH of the sheet: each pass is drawn on its own
//! layer and then punched by one tooth field that belongs to the paper, so the same valleys stay
//! cream through every layer. Harder pressure fills more of the valleys, so a pass picks a level.
//!
//! Ported whole: the regions (poly/union/minus/ellipse/edgeDist), the stroke and its pressure
//! profile, `Sheet`, `hatch`, `contour`, `layLine`, `dot`, the tooth field and mask, and `replay`
//! as far as a still needs it (the cumulative sheet, the tooth punch per pass, the design camera
//! and the paper finish). The film clock (`cue` interpolation inside a pass) is not in the plate:
//! a plate is the still, every pass complete, which is the kit's own definition of one.
use crate::canvas::{Canvas, Paint};
use crate::gallery::{self as gl, P};
use crate::texpass::{self, Noise, Rng};

pub const KIT: &str = "colouredpencil";

pub fn plates() -> usize { 1 }

pub fn manifest() -> &'static [(&'static str, &'static str)] {
    &[
        ("plate", "a coloured-pencil still life on the sheet's tooth: lay-in lines, a pencil contour, two hatching passes at different pressures and a burnished accent pass"),
        ("sheet", "Sheet/Pass/Mark: an ordered list of passes, each a list of strokes with a centreline, width, colour, alpha and length"),
        ("hatch", "hatch(): parallel strokes at one angle, laid in strips the way a hand works a patch, density and pressure from `dens`"),
        ("contour", "contour(): a chain of overlapping strokes with the pressure lifting between them"),
        ("tooth", "toothField/toothMask: one paper field per sheet, streaked along the hatch diagonal, punched into every pass at its own level"),
    ]
}

pub fn clamp01(v: f64) -> f64 { v.max(0.0).min(1.0) }
pub fn smoothstep(a: f64, b: f64, v: f64) -> f64 { let t = clamp01((v - a) / (b - a)); t * t * (3.0 - 2.0 * t) }

// ---------------------------------------------------------------- regions
pub struct Region { pub b: [f64; 4], pub has: Box<dyn Fn(f64, f64) -> bool> }

impl Region {
    pub fn inside(&self, x: f64, y: f64) -> bool { (self.has)(x, y) }
}

pub fn in_poly(pts: &[P], x: f64, y: f64) -> bool {
    let mut k = false;
    let n = pts.len();
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (pts[i], pts[j]);
        if (a[1] > y) != (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0] { k = !k; }
        j = i;
    }
    k
}

pub fn poly_region(pts: &[P]) -> Region {
    let b = gl::bounds(pts);
    let pts = pts.to_vec();
    Region { b, has: Box::new(move |x, y| x >= b[0] && x <= b[2] && y >= b[1] && y <= b[3] && in_poly(&pts, x, y)) }
}

pub fn union(rs: Vec<Region>) -> Region {
    let b = [
        rs.iter().fold(f64::INFINITY, |a, r| a.min(r.b[0])),
        rs.iter().fold(f64::INFINITY, |a, r| a.min(r.b[1])),
        rs.iter().fold(f64::NEG_INFINITY, |a, r| a.max(r.b[2])),
        rs.iter().fold(f64::NEG_INFINITY, |a, r| a.max(r.b[3])),
    ];
    Region { b, has: Box::new(move |x, y| rs.iter().any(|r| (r.has)(x, y))) }
}

pub fn minus(a: Region, bs: Vec<Region>) -> Region {
    let b = a.b;
    Region { b, has: Box::new(move |x, y| (a.has)(x, y) && !bs.iter().any(|r| (r.has)(x, y))) }
}

pub fn ellipse_region(cx: f64, cy: f64, rx: f64, ry: f64) -> Region {
    Region {
        b: [cx - rx, cy - ry, cx + rx, cy + ry],
        has: Box::new(move |x, y| ((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2) <= 1.0),
    }
}

/// Distance from a point to a closed polygon's boundary: tone that thickens toward the edge of a form.
pub fn edge_dist(pts: &[P]) -> impl Fn(f64, f64) -> f64 + 'static {
    let pts = pts.to_vec();
    move |x: f64, y: f64| {
        let mut d = 1e9f64;
        let n = pts.len();
        let mut j = n - 1;
        for i in 0..n {
            let (ax, ay) = (pts[j][0], pts[j][1]);
            let (bx, by) = (pts[i][0], pts[i][1]);
            let (dx, dy) = (bx - ax, by - ay);
            let l = dx * dx + dy * dy;
            let l = if l == 0.0 { 1.0 } else { l };
            let t = clamp01(((x - ax) * dx + (y - ay) * dy) / l);
            d = d.min((x - ax - t * dx).hypot(y - ay - t * dy));
            j = i;
        }
        d
    }
}

// ---------------------------------------------------------------- the stroke
/// A pencil hatch stroke: pressure arrives fast, holds, lifts off in a long taper (the flick).
fn profile(t: f64) -> f64 {
    (0.22f64).max(clamp01(t / 0.16).powf(0.6) * clamp01((1.0 - t) / 0.42).powf(0.75))
}

fn outline(c: &[P], w: f64) -> Vec<P> {
    let n = c.len();
    let mut l: Vec<P> = Vec::new();
    let mut r: Vec<P> = Vec::new();
    for i in 0..n {
        let p = c[i];
        let q = c[(i + 1).min(n - 1)];
        let o = c[i.saturating_sub(1)];
        let (dx, dy) = (q[0] - o[0], q[1] - o[1]);
        let mut len = dx.hypot(dy);
        if len == 0.0 { len = 1.0; }
        let h = w * profile(i as f64 / (n - 1) as f64) / 2.0;
        l.push([p[0] - (dy / len) * h, p[1] + (dx / len) * h]);
        r.insert(0, [p[0] + (dy / len) * h, p[1] - (dx / len) * h]);
    }
    l.extend(r);
    l
}

fn length_of(c: &[P]) -> f64 {
    let mut s = 0.0;
    for i in 1..c.len() { s += (c[i][0] - c[i - 1][0]).hypot(c[i][1] - c[i - 1][1]); }
    s
}

pub struct Mark { pub c: Vec<P>, pub w: f64, pub col: String, pub a: f64, pub len: f64, pub poly: Vec<P> }

pub fn stroke(pts: &[P], w: f64, col: &str, a: f64) -> Mark {
    let len = length_of(pts);
    let per = (len / 6.0).round().max(2.0).min(10.0);
    let c: Vec<P> = if pts.len() > 2 {
        gl::sample(pts, false, ((per / (pts.len() - 1) as f64).round().max(2.0) + 1.0) as usize)
    } else {
        let n = per as usize;
        (0..=n).map(|i| {
            let t = i as f64 / per;
            [pts[0][0] + (pts[1][0] - pts[0][0]) * t, pts[0][1] + (pts[1][1] - pts[0][1]) * t]
        }).collect()
    };
    let poly = outline(&c, w);
    Mark { c, w, col: col.to_string(), a, len, poly }
}

// ---------------------------------------------------------------- the sheet being drawn
pub struct Pass { pub id: &'static str, pub tooth: usize, pub marks: Vec<Mark> }

#[derive(Default)]
pub struct Sheet { pub passes: Vec<Pass>, cur: usize }

impl Sheet {
    pub fn new() -> Sheet { Sheet { passes: Vec::new(), cur: 0 } }
    pub fn pass(&mut self, id: &'static str, tooth: usize) -> &mut Sheet {
        self.passes.push(Pass { id, tooth, marks: Vec::new() });
        self.cur = self.passes.len() - 1;
        self
    }
    pub fn add(&mut self, m: Mark) { self.passes[self.cur].marks.push(m); }
    pub fn line(&mut self, pts: &[P], w: f64, col: &str, a: f64) { self.add(stroke(pts, w, col, a)); }
}

pub struct HatchOpts<'a> {
    pub ang: f64,
    pub gap: f64,
    pub len: f64,
    pub w: f64,
    pub col: &'a str,
    pub a: f64,
    pub seed: u32,
    pub jit: f64,
    pub strip: f64,
    pub over: f64,
    /// 0..1: pressure and coverage at a point
    pub dens: Option<Box<dyn Fn(f64, f64) -> f64>>,
}

impl<'a> Default for HatchOpts<'a> {
    fn default() -> Self {
        HatchOpts { ang: 0.0, gap: 6.0, len: 30.0, w: 2.5, col: "#333333", a: 0.5, seed: 1, jit: 0.09, strip: 150.0, over: 1.2, dens: None }
    }
}

/// Hatch a region: parallel strokes at one angle, laid side by side in strips the way a hand works
/// a patch, each stroke a slightly bowed, flicked line. Edges are where the strokes stop.
pub fn hatch(s: &mut Sheet, reg: &Region, o: &HatchOpts) {
    let (ang, gap, len, w, a, seed) = (o.ang, o.gap, o.len, o.w, o.a, o.seed);
    let (jit, strip, over) = (o.jit, o.strip, o.over);
    let dens: &dyn Fn(f64, f64) -> f64 = match &o.dens { Some(d) => d.as_ref(), None => &|_, _| 1.0 };
    let mut r = Rng::new(seed);
    let (cs, sn) = (ang.cos(), ang.sin());
    let b = reg.b;
    let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let rr = (b[2] - b[0]).hypot(b[3] - b[1]) / 2.0 + gap;
    let at = |u: f64, v: f64| -> P { [cx + u * cs - v * sn, cy + u * sn + v * cs] };
    let mut found: Vec<(f64, f64, Mark)> = Vec::new();
    let mut v = -rr;
    while v <= rr {
        let mut run0 = f64::NAN;
        let mut u = -rr;
        while u <= rr + 2.0 {
            let [x, y] = at(u, v);
            let ins = u <= rr && x >= b[0] - 1.0 && x <= b[2] + 1.0 && y >= b[1] - 1.0 && y <= b[3] + 1.0 && reg.inside(x, y);
            if ins && run0.is_nan() { run0 = u; }
            if !ins && !run0.is_nan() {
                let u0 = run0 - r.next() * over;
                let u1 = u - 2.0 + r.next() * over;
                run0 = f64::NAN;
                let mut sv = u0 + (r.next() - 0.5) * len * 0.5;
                while sv < u1 {
                    let l = len * (0.55 + r.next() * 0.8);
                    let e = u1.min(sv + l);
                    let s0 = u0.max(sv);
                    if e - s0 > 2.0 {
                        let mu = (s0 + e) / 2.0;
                        let [mx, my] = at(mu, v);
                        let d = clamp01(dens(mx, my));
                        if d > 0.02 && r.next() < d.powf(0.55) {
                            let tw = (r.next() - 0.5) * 2.0 * jit;
                            let dv = (e - s0) * tw.sin() / 2.0;
                            let bow = (r.next() - 0.5) * 1.4;
                            let p0 = at(s0, v - dv);
                            let p1 = at(e, v + dv);
                            let pm = at(mu, v + bow);
                            let ww = w * (0.8 + r.next() * 0.4) * (0.75 + 0.25 * d);
                            let aa = a * (0.35 + 0.65 * d) * (0.75 + r.next() * 0.45);
                            found.push((mu, v, stroke(&[p0, pm, p1], ww, o.col, aa)));
                        }
                    }
                    sv = e + (r.next() - 0.45) * len * 0.3;
                }
            }
            u += 2.0;
        }
        v += gap * (0.8 + r.next() * 0.4);
    }
    // the hand works a strip at a time, back and forth across it
    found.sort_by(|p, q| {
        let sp = ((p.0 + rr) / strip).floor();
        let sq = ((q.0 + rr) / strip).floor();
        if sp != sq { return sp.partial_cmp(&sq).unwrap(); }
        if (sp as i64) % 2 != 0 { q.1.partial_cmp(&p.1).unwrap() } else { p.1.partial_cmp(&q.1).unwrap() }
    });
    for (_, _, m) in found { s.add(m); }
}

pub struct ContourOpts<'a> {
    pub w: f64,
    pub col: &'a str,
    pub a: f64,
    pub seed: u32,
    pub seg: f64,
    pub closed: bool,
    pub smooth: bool,
    pub skip: f64,
    pub keep: Option<Box<dyn Fn(f64, f64) -> bool>>,
}

/// A contour drawn the way a pencil draws one: a chain of overlapping strokes, each a little off
/// the last, pressure lifting between them. `keep` loses the edge where the light eats it.
pub fn contour(s: &mut Sheet, pts: &[P], o: &ContourOpts) {
    let mut r = Rng::new(o.seed);
    let base = if o.smooth { gl::sample(pts, o.closed, 8) } else { densify(&if o.closed { [pts.to_vec(), vec![pts[0]]].concat() } else { pts.to_vec() }, 3.0) };
    let path = densify(&base, 2.5);
    let n = path.len();
    let keep: &dyn Fn(f64, f64) -> bool = match &o.keep { Some(k) => k.as_ref(), None => &|_, _| true };
    let mut i = 0usize;
    while i + 1 < n {
        let seg_len = o.seg * (0.6 + r.next() * 0.8);
        let start = i.saturating_sub((1.0 + r.next() * 2.0).round() as usize);
        let mut j = start;
        let mut acc = 0.0;
        while j + 1 < n && acc < seg_len {
            acc += (path[j + 1][0] - path[j][0]).hypot(path[j + 1][1] - path[j][1]);
            j += 1;
        }
        let piece = &path[start..=(j.min(n - 1))];
        let mid = piece[piece.len() >> 1];
        if piece.len() > 1 && keep(mid[0], mid[1]) && r.next() >= o.skip {
            let off = (r.next() - 0.5) * 0.9;
            let mut jj = Rng::new(o.seed.wrapping_mul(13).wrapping_add(i as u32));
            let mut out: Vec<P> = Vec::new();
            for (k, q) in piece.iter().enumerate() {
                if k % 2 == 0 || k == piece.len() - 1 {
                    out.push([q[0] + off + (jj.next() - 0.5) * 0.5, q[1] + (jj.next() - 0.5) * 0.5]);
                }
            }
            let ww = o.w * (0.8 + r.next() * 0.4);
            let aa = o.a * (0.75 + r.next() * 0.3);
            s.line(&out, ww, o.col, aa);
        }
        i = j;
    }
}

fn densify(s: &[P], step: f64) -> Vec<P> {
    let mut out: Vec<P> = vec![s[0]];
    for i in 1..s.len() {
        let (a, b) = (s[i - 1], s[i]);
        let n = (((b[0] - a[0]).hypot(b[1] - a[1])) / step).ceil().max(1.0) as usize;
        for k in 1..=n {
            out.push([a[0] + (b[0] - a[0]) * k as f64 / n as f64, a[1] + (b[1] - a[1]) * k as f64 / n as f64]);
        }
    }
    out
}

/// A construction line: ruled freehand, running past both corners the way a lay-in does.
pub fn lay_line(s: &mut Sheet, a: P, b: P, col: &str, seed: u32, w: f64, al: f64) {
    let mut r = Rng::new(seed);
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let mut l = dx.hypot(dy);
    if l == 0.0 { l = 1.0; }
    let e0 = 5.0 + r.next() * 12.0;
    let e1 = 5.0 + r.next() * 12.0;
    let pts = vec![
        [a[0] - (dx / l) * e0, a[1] - (dy / l) * e0],
        [(a[0] + b[0]) / 2.0 + (r.next() - 0.5) * 2.0, (a[1] + b[1]) / 2.0 + (r.next() - 0.5) * 2.0],
        [b[0] + (dx / l) * e1, b[1] + (dy / l) * e1],
    ];
    s.line(&pts, w, col, al);
}

/// A tiny dark dot (a rivet, a pin, a pupil): a pencil twisted in a small spiral.
pub fn dot(s: &mut Sheet, x: f64, y: f64, rad: f64, col: &str, a: f64, w: f64) {
    let mut pts: Vec<P> = Vec::new();
    for k in 0..=14 {
        let t = k as f64 / 14.0;
        let an = t * std::f64::consts::PI * 3.2;
        let rr = rad * (1.0 - t * 0.8);
        pts.push([x + an.cos() * rr, y + an.sin() * rr]);
    }
    s.line(&pts, w, col, a);
}

// ---------------------------------------------------------------- the paper's tooth
pub const LEVELS: [f64; 3] = [0.53, 0.575, 0.645];

/// One field per sheet: slightly streaked along the dominant hatch diagonal (the pencil drags
/// across the ridges), plus a fine isotropic grain. Computed at design resolution, once.
pub fn tooth_field(d: usize, ang: f64) -> Vec<f32> {
    let mut n = Noise::new();
    let (c, s) = (ang.cos(), ang.sin());
    let mut f = vec![0f32; d * d];
    for y in 0..d {
        for x in 0..d {
            let (fx, fy) = (x as f64, y as f64);
            let u = fx * c + fy * s;
            let v = -fx * s + fy * c;
            // the engine's fractal() with its default tile of 0: no wrap, kx = fx
            f[y * d + x] = (0.62 * n.fractal(71, u, v, 0.12, 0.62, 2, 0.0) + 0.38 * n.fractal(73, fx, fy, 0.8, 0.8, 1, 0.0)) as f32;
        }
    }
    f
}

/// The mask at frame size: the design-resolution field thresholded at the pass's level, then
/// bilinear up to w x h the way the engine's drawImage(D x D -> DW x DH) does it.
pub fn tooth_mask(field: &[f32], d: usize, lvl: usize, w: usize, h: usize) -> Vec<f32> {
    let t = LEVELS[lvl];
    let mut small = vec![0f32; d * d];
    for i in 0..d * d { small[i] = (255.0 * clamp01((t - field[i] as f64) * 11.0 + 0.5)) as f32 / 255.0; }
    // bilinear, with Chrome's quantised second tap (k/16), the same resample texpass uses
    let mut out = vec![0f32; w * h];
    let (sx, sy) = (d as f32 / w as f32, d as f32 / h as f32);
    for y in 0..h {
        let fy = (((y as f32 + 0.5) * sy - 0.5).max(0.0)) as f64;
        let y0 = fy.floor() as usize;
        let y1 = (y0 + 1).min(d - 1);
        let wy = fy - y0 as f64;
        let ky = (wy * 16.0) as u32;
        let iy = 16 - ky;
        for x in 0..w {
            let fx = (((x as f32 + 0.5) * sx - 0.5).max(0.0)) as f64;
            let x0 = fx.floor() as usize;
            let x1 = (x0 + 1).min(d - 1);
            let wx = fx - x0 as f64;
            let kx = (wx * 16.0) as u32;
            let ix = 16 - kx;
            let p00 = (small[y0 * d + x0] * 255.0).round() as u32;
            let p10 = (small[y0 * d + x1] * 255.0).round() as u32;
            let p01 = (small[y1 * d + x0] * 255.0).round() as u32;
            let p11 = (small[y1 * d + x1] * 255.0).round() as u32;
            let acc = p00 * ix * iy + p10 * kx * iy + p01 * ix * ky + p11 * kx * ky;
            out[y * w + x] = ((acc >> 8).min(255) as f32) / 255.0;
        }
    }
    out
}

// ---------------------------------------------------------------- replaying the sheet
fn fill_mark(c: &mut Canvas, m: &Mark) {
    if m.poly.len() < 3 { return; }
    let path = gl::trace(&m.poly, true);
    c.fill(&path, &Paint::solid(gl::rgba(&m.col, m.a)));
}

/// The design camera: design coordinates -> frame, the engine's `design()` transform.
pub struct View { pub d: f64, pub zoom: f64, pub cx: f64, pub cy: f64 }

fn design(c: &mut Canvas, w: usize, h: usize, v: &View) {
    let kx = w as f64 * v.zoom / v.d;
    let ky = h as f64 * v.zoom / v.d;
    let tx = w as f64 / 2.0 - v.cx * kx;
    let ty = h as f64 / 2.0 - v.cy * ky;
    c.transform(crate::canvas::Mat::translate(tx as f32, ty as f32).mul(crate::canvas::Mat::scale(kx as f32, ky as f32)));
}

/// Lay one pass on `dst`: its marks on a scratch surface, punched by the tooth at the pass's level.
pub fn lay(dst: &mut Canvas, pass: &Pass, w: usize, h: usize, v: &View, mask: &[f32]) {
    let mut scratch = Canvas::new(w, h);
    design(&mut scratch, w, h, v);
    for m in &pass.marks { fill_mark(&mut scratch, m); }
    // destination-in with the tooth: alpha multiplied by the mask
    let px = scratch.pixels_mut();
    for i in 0..w * h {
        let a = mask[i];
        for c in 0..4 { px[i * 4 + c] *= a; }
    }
    scratch.compose_at(dst, 0.0, 0.0);
}

/// The still: every pass complete, over the paper, then the sheet's own paper texture on top.
pub fn render(sheet: &Sheet, w: usize, h: usize, v: &View, paper: &str, ang: f64) -> Canvas {
    let mut out = Canvas::new(w, h);
    out.clear(gl::rgba(paper, 1.0));
    let field = tooth_field(v.d as usize, ang);
    for p in &sheet.passes {
        let mask = tooth_mask(&field, v.d as usize, p.tooth, w, h);
        lay(&mut out, p, w, h, v, &mask);
    }
    // `finish`: the kit's own paper pass over the finished sheet
    texpass::paper(out.pixels_mut(), w, h, "paper", 0.05);
    out
}

// ---------------------------------------------------------------- the subject on the sheet
/// The plate's subject, built with the kit's own primitives in design coordinates. The engine's
/// subjects live in their own modules (`colouredPencil.ts` and the character renders); this is the
/// plate's, and `harness/colouredpencil/plate.ts` builds the same one with the same numbers.
pub fn subject() -> Sheet {
    let mut s = Sheet::new();
    let paper_ink = "#2b2b33";
    // the bottle and the pear, in design units on the 720 square
    let body: Vec<P> = vec![
        [248.0, 300.0], [248.0, 560.0], [262.0, 592.0], [300.0, 606.0], [400.0, 606.0],
        [438.0, 592.0], [452.0, 560.0], [452.0, 300.0], [430.0, 282.0], [270.0, 282.0],
    ];
    let neck: Vec<P> = vec![
        [318.0, 296.0], [322.0, 150.0], [332.0, 128.0], [368.0, 128.0], [378.0, 150.0], [382.0, 296.0],
    ];
    let pear: Vec<P> = vec![
        [560.0, 440.0], [610.0, 470.0], [634.0, 530.0], [620.0, 590.0], [572.0, 616.0],
        [522.0, 600.0], [496.0, 552.0], [502.0, 494.0], [528.0, 452.0],
    ];
    let bottle = union(vec![poly_region(&gl::smooth(&body, true, 6)), poly_region(&gl::smooth(&neck, true, 6))]);
    let pear_r = poly_region(&gl::smooth(&pear, true, 6));

    // 1. the lay-in: construction lines and the contour, light pressure
    s.pass("layin", 0);
    lay_line(&mut s, [70.0, 610.0], [660.0, 596.0], paper_ink, 3, 1.2, 0.4);
    lay_line(&mut s, [300.0, 90.0], [300.0, 640.0], paper_ink, 4, 1.0, 0.3);
    contour(&mut s, &body, &ContourOpts { w: 2.2, col: paper_ink, a: 0.55, seed: 7, seg: 70.0, closed: true, smooth: true, skip: 0.0, keep: None });
    contour(&mut s, &neck, &ContourOpts { w: 2.0, col: paper_ink, a: 0.5, seed: 8, seg: 60.0, closed: true, smooth: true, skip: 0.0, keep: None });
    contour(&mut s, &pear, &ContourOpts { w: 2.0, col: paper_ink, a: 0.5, seed: 9, seg: 60.0, closed: true, smooth: true, skip: 0.0, keep: None });

    // 2. the shaded form: two hatches at their own angles, tone thickest at the edges
    s.pass("shade", 1);
    {
        let ed = edge_dist(&body);
        let dens = move |x: f64, y: f64| 0.22 + 0.78 * clamp01(1.0 - ed(x, y) / 70.0);
        hatch(&mut s, &bottle, &HatchOpts { ang: -0.95, gap: 6.0, len: 30.0, w: 2.8, col: "#2e3a5c", a: 0.6, seed: 21, dens: Some(Box::new(dens)), ..Default::default() });
        let ed2 = edge_dist(&pear);
        let dens2 = move |x: f64, y: f64| 0.25 + 0.75 * clamp01(1.0 - ed2(x, y) / 55.0);
        hatch(&mut s, &pear_r, &HatchOpts { ang: 0.55, gap: 7.0, len: 24.0, w: 2.4, col: "#8a3a2e", a: 0.55, seed: 22, dens: Some(Box::new(dens2)), ..Default::default() });
    }

    // 3. burnished: harder pressure, a second angle across the whole form
    s.pass("burnish", 2);
    hatch(&mut s, &bottle, &HatchOpts { ang: -0.6, gap: 9.0, len: 44.0, w: 3.2, col: "#1d2438", a: 0.45, seed: 31, ..Default::default() });

    // 4. the accents: the lit edge redrawn, and two pins
    s.pass("accents", 1);
    contour(&mut s, &body, &ContourOpts { w: 1.8, col: paper_ink, a: 0.6, seed: 41, seg: 50.0, closed: true, smooth: true, skip: 0.25, keep: None });
    dot(&mut s, 300.0, 170.0, 5.0, paper_ink, 0.85, 1.2);
    dot(&mut s, 640.0, 520.0, 4.0, paper_ink, 0.8, 1.2);
    s
}

// ---------------------------------------------------------------- the driver plate
pub fn plate(w: usize, h: usize, t: f32, _probe: bool) -> Vec<u8> {
    let _ = t; // a still is every pass complete; the kit's own definition, so t does not enter it
    let sheet = subject();
    let view = View { d: 720.0, zoom: 1.0, cx: 360.0, cy: 360.0 };
    let mut c = render(&sheet, w, h, &view, "#f6f1e6", -0.95);
    let mut rgb = vec![0u8; w * h * 3];
    c.compose_into(&mut rgb);
    rgb
}
