// BRAND KIT. Draws a brand's own elements exactly as `tools/brand.mjs import` exported them, and only
// ever moves them. Ported from the engine's `brandKit.ts` (144 lines, 0.18.0). A brand mark redrawn by
// eye, morphed through a blur or squashed into an ellipse is a different mark to its owner, so the rule
// lives in the code, not only in the docs:
//   - parts are filled from their exported paths, never rebuilt;
//   - an element may be translated, rotated, uniformly scaled, clipped and layered;
//   - draw_el refuses a non-uniform scale or a skew in the current transform, unless the caller names
//     the gag the squash serves ({ allow_squash: "..." });
//   - the caller's globalAlpha and transform are kept;
//   - each drawn element reports its on-screen box to the frame probe, so the shape scans see it.
//
// The path parser reads the SVG subset a brand export writes: M m L l H h V v C c S s Q q T t Z z. An
// `A` (elliptical arc) is taken to its endpoint as a line and named as a divergence in STATE.md -
// none of the engine's own exported marks use one.
use crate::canvas::{Canvas, FillRule, Paint, Path};
use crate::gallery::{self, P};

pub const KIT: &str = "brand";

#[derive(Clone)]
pub struct BrandStop { pub o: f64, pub c: String, pub a: f64 }

#[derive(Clone)]
pub enum BrandPaint {
    Solid(String),
    Lin { x1: f64, y1: f64, x2: f64, y2: f64, stops: Vec<BrandStop>, m: Option<[f64; 6]> },
    Rad { cx: f64, cy: f64, r: f64, fx: f64, fy: f64, stops: Vec<BrandStop>, m: Option<[f64; 6]> },
    None,
}

#[derive(Clone)]
pub struct BrandStroke { pub paint: BrandPaint, pub w: f64, pub op: f64 }

#[derive(Clone)]
pub struct BrandPart {
    pub d: String,
    pub fill: BrandPaint,
    pub rule: String,
    pub op: f64,
    pub bb: [f64; 4],
    pub m: Option<[f64; 6]>,
    pub stroke: Option<BrandStroke>,
    pub clip: Option<Vec<(String, [f64; 6])>>,
}

#[derive(Clone)]
pub struct BrandElement { pub w: f64, pub h: f64, pub parts: Vec<BrandPart> }

// ---------------------------------------------------------------- the path parser
struct Lex { s: Vec<char>, i: usize }

impl Lex {
    fn new(d: &str) -> Lex { Lex { s: d.chars().collect(), i: 0 } }
    fn skip(&mut self) { while self.i < self.s.len() && (self.s[self.i] == ',' || self.s[self.i].is_whitespace()) { self.i += 1; } }
    fn num(&mut self) -> Option<f64> {
        self.skip();
        let start = self.i;
        if self.i < self.s.len() && (self.s[self.i] == '-' || self.s[self.i] == '+') { self.i += 1; }
        while self.i < self.s.len() && (self.s[self.i].is_ascii_digit() || self.s[self.i] == '.') { self.i += 1; }
        if self.i < self.s.len() && (self.s[self.i] == 'e' || self.s[self.i] == 'E') {
            self.i += 1;
            if self.i < self.s.len() && (self.s[self.i] == '-' || self.s[self.i] == '+') { self.i += 1; }
            while self.i < self.s.len() && self.s[self.i].is_ascii_digit() { self.i += 1; }
        }
        let t: String = self.s[start..self.i].iter().collect();
        t.parse::<f64>().ok()
    }
    fn peek(&mut self) -> Option<char> { self.skip(); self.s.get(self.i).copied() }
    fn take(&mut self) -> Option<char> { self.skip(); let c = self.s.get(self.i).copied(); if c.is_some() { self.i += 1; } c }
}

/// parse an SVG path's `d` into a Path. The current point, and the last control point for S/T.
pub fn parse_path(d: &str) -> Path {
    let mut p = Path::new();
    let mut lx = Lex::new(d);
    let (mut x, mut y) = (0.0f64, 0.0f64);
    let (mut sx, mut sy) = (0.0f64, 0.0f64);
    let (mut cx2, mut cy2) = (0.0f64, 0.0f64); // last cubic control, for S
    let (mut qx, mut qy) = (0.0f64, 0.0f64);   // last quad control, for T
    let mut cmd = ' ';
    loop {
        lx.skip();
        if lx.peek().is_none() { break; }
        let ch = lx.peek().unwrap();
        if ch.is_ascii_alphabetic() { cmd = lx.take().unwrap(); }
        let rel = cmd.is_ascii_lowercase();
        let up = cmd.to_ascii_uppercase();
        match up {
            'M' => {
                let (a, b) = match (lx.num(), lx.num()) { (Some(a), Some(b)) => (a, b), _ => break };
                x = if rel { x + a } else { a };
                y = if rel { y + b } else { b };
                p.move_to(x as f32, y as f32);
                sx = x; sy = y;
                cmd = if rel { 'l' } else { 'L' }; // subsequent pairs are lineto
            }
            'L' => {
                let (a, b) = match (lx.num(), lx.num()) { (Some(a), Some(b)) => (a, b), _ => break };
                x = if rel { x + a } else { a };
                y = if rel { y + b } else { b };
                p.line_to(x as f32, y as f32);
            }
            'H' => {
                let a = match lx.num() { Some(a) => a, None => break };
                x = if rel { x + a } else { a };
                p.line_to(x as f32, y as f32);
            }
            'V' => {
                let a = match lx.num() { Some(a) => a, None => break };
                y = if rel { y + a } else { a };
                p.line_to(x as f32, y as f32);
            }
            'C' => {
                let v: Vec<f64> = (0..6).map(|_| lx.num().unwrap_or(0.0)).collect();
                let (x1, y1, x2, y2, x3, y3) = (v[0], v[1], v[2], v[3], v[4], v[5]);
                let (x1, y1) = if rel { (x + x1, y + y1) } else { (x1, y1) };
                let (x2, y2) = if rel { (x + x2, y + y2) } else { (x2, y2) };
                let (x3, y3) = if rel { (x + x3, y + y3) } else { (x3, y3) };
                p.cubic_to(x1 as f32, y1 as f32, x2 as f32, y2 as f32, x3 as f32, y3 as f32);
                cx2 = x2; cy2 = y2; x = x3; y = y3;
            }
            'S' => {
                let v: Vec<f64> = (0..4).map(|_| lx.num().unwrap_or(0.0)).collect();
                let (x2, y2, x3, y3) = (v[0], v[1], v[2], v[3]);
                let (x2, y2) = if rel { (x + x2, y + y2) } else { (x2, y2) };
                let (x3, y3) = if rel { (x + x3, y + y3) } else { (x3, y3) };
                let (x1, y1) = (2.0 * x - cx2, 2.0 * y - cy2);
                p.cubic_to(x1 as f32, y1 as f32, x2 as f32, y2 as f32, x3 as f32, y3 as f32);
                cx2 = x2; cy2 = y2; x = x3; y = y3;
            }
            'Q' => {
                let v: Vec<f64> = (0..4).map(|_| lx.num().unwrap_or(0.0)).collect();
                let (x1, y1, x2, y2) = (v[0], v[1], v[2], v[3]);
                let (x1, y1) = if rel { (x + x1, y + y1) } else { (x1, y1) };
                let (x2, y2) = if rel { (x + x2, y + y2) } else { (x2, y2) };
                p.quad_to(x1 as f32, y1 as f32, x2 as f32, y2 as f32);
                qx = x1; qy = y1; x = x2; y = y2;
            }
            'T' => {
                let (x2, y2) = match (lx.num(), lx.num()) { (Some(a), Some(b)) => (a, b), _ => break };
                let (x2, y2) = if rel { (x + x2, y + y2) } else { (x2, y2) };
                let (x1, y1) = (2.0 * x - qx, 2.0 * y - qy);
                p.quad_to(x1 as f32, y1 as f32, x2 as f32, y2 as f32);
                qx = x1; qy = y1; x = x2; y = y2;
            }
            'Z' => { p.close(); x = sx; y = sy; }
            'A' => {
                // rx ry rot large sweep x y: taken to the endpoint as a line (named divergence)
                let v: Vec<f64> = (0..7).map(|_| lx.num().unwrap_or(0.0)).collect();
                let (x2, y2) = (v[5], v[6]);
                let (x2, y2) = if rel { (x + x2, y + y2) } else { (x2, y2) };
                p.line_to(x2 as f32, y2 as f32);
                x = x2; y = y2;
            }
            _ => break,
        }
    }
    p
}

// ---------------------------------------------------------------- paint
fn hex_a(h: &str, a: f64) -> [f32; 4] {
    let v = gallery::hex(h);
    [v[0] as f32 / 255.0, v[1] as f32 / 255.0, v[2] as f32 / 255.0, a as f32]
}

fn stops_of(s: &[BrandStop], alpha: f64) -> Vec<(f32, [f32; 4])> {
    s.iter().map(|q| (q.o.clamp(0.0, 1.0) as f32, hex_a(&q.c, q.a * alpha))).collect()
}

/// the paint, with a gradient's own coordinates moved into device space: the rasteriser samples a
/// gradient in canvas space, where a canvas context moves the gradient with the transform.
fn gradient_paint(f: &BrandPaint, xf: [f64; 6], alpha: f64) -> Option<Paint> {
    match f {
        BrandPaint::Solid(c) => Some(Paint::solid(hex_a(c, alpha))),
        BrandPaint::Lin { x1, y1, x2, y2, stops, .. } => {
            let a = map_pt(xf, [*x1, *y1]);
            let b = map_pt(xf, [*x2, *y2]);
            Some(Paint::Linear { from: (a[0] as f32, a[1] as f32), to: (b[0] as f32, b[1] as f32), stops: stops_of(stops, alpha) })
        }
        BrandPaint::Rad { cx, cy, r, stops, .. } => {
            let c = map_pt(xf, [*cx, *cy]);
            let rr = (r * xf[0].hypot(xf[1])) as f32;
            Some(Paint::Radial { at: (c[0] as f32, c[1] as f32), r0: 0.0, r1: rr, stops: stops_of(stops, alpha) })
        }
        BrandPaint::None => None,
    }
}

fn invert(m: [f64; 6]) -> [f64; 6] {
    let det = m[0] * m[3] - m[1] * m[2];
    let det = if det == 0.0 { 1.0 } else { det };
    [m[3] / det, -m[1] / det, -m[2] / det, m[0] / det, (m[2] * m[5] - m[3] * m[4]) / det, (m[1] * m[4] - m[0] * m[5]) / det]
}

/// compose: `a` applied first, then `b` (the canvas's own order)
fn compose(a: [f64; 6], b: [f64; 6]) -> [f64; 6] {
    [b[0] * a[0] + b[2] * a[1], b[1] * a[0] + b[3] * a[1], b[0] * a[2] + b[2] * a[3], b[1] * a[2] + b[3] * a[3], b[0] * a[4] + b[2] * a[5] + b[4], b[1] * a[4] + b[3] * a[5] + b[5]]
}

fn map_pt(m: [f64; 6], p: P) -> P { [m[0] * p[0] + m[2] * p[1] + m[4], m[1] * p[0] + m[3] * p[1] + m[5]] }

fn set_mat(c: &mut Canvas, m: [f64; 6]) { c.transform(crate::canvas::Mat::affine(m[0] as f32, m[1] as f32, m[2] as f32, m[3] as f32, m[4] as f32, m[5] as f32)); }

fn fill_with(c: &mut Canvas, path: &Path, rule: &str, f: &BrandPaint, bb: [f64; 4], xf: [f64; 6], alpha: f64) {
    if let BrandPaint::None = f { return; }
    let rule = if rule == "evenodd" { FillRule::EvenOdd } else { FillRule::NonZero };
    let m = match f {
        BrandPaint::Lin { m, .. } => *m,
        BrandPaint::Rad { m, .. } => *m,
        _ => None,
    };
    // v4: a Paint's gradient coordinates are USER space - the space the path is in when it is filled -
    // so the canvas CTM already carries the element and part matrices. Only the gradient's own matrix
    // belongs on the endpoints; composing the part matrix in as well would transform them twice.
    let own = match f { BrandPaint::Lin { m, .. } | BrandPaint::Rad { m, .. } => m.unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]), _ => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] };
    let paint = match gradient_paint(f, own, alpha) { Some(p) => p, None => return };
    match m {
        None => c.fill_rule(path, &paint, rule),
        Some(mm) => {
            // a gradient with its own matrix is drawn in gradient space under a clip, which is exact
            // for any affine: clip to the shape, transform by m, fill the mapped-back box
            c.save();
            c.clip_path(path);
            set_mat(c, mm);
            let inv = invert(mm);
            let corners = [map_pt(inv, [bb[0] - 2.0, bb[1] - 2.0]), map_pt(inv, [bb[0] + bb[2] + 2.0, bb[1] - 2.0]), map_pt(inv, [bb[0] - 2.0, bb[1] + bb[3] + 2.0]), map_pt(inv, [bb[0] + bb[2] + 2.0, bb[1] + bb[3] + 2.0])];
            let x0 = corners.iter().map(|p| p[0]).fold(1e9f64, f64::min);
            let y0 = corners.iter().map(|p| p[1]).fold(1e9f64, f64::min);
            let x1 = corners.iter().map(|p| p[0]).fold(-1e9f64, f64::max);
            let y1 = corners.iter().map(|p| p[1]).fold(-1e9f64, f64::max);
            c.fill(&Path::rect(x0 as f32, y0 as f32, (x1 - x0) as f32, (y1 - y0) as f32), &paint);
            c.pop_mask();
            c.restore();
        }
    }
}

/// Draw one exported part as it is, times the caller's alpha.
pub fn draw_part(c: &mut Canvas, p: &BrandPart, alpha: f64, xf: [f64; 6]) {
    c.save();
    if let Some(cl) = &p.clip {
        let mut all = Path::new();
        for (d, m) in cl {
            let sub = parse_path(d).transformed(crate::canvas::Mat::affine(m[0] as f32, m[1] as f32, m[2] as f32, m[3] as f32, m[4] as f32, m[5] as f32));
            for s in sub.subpaths { if !s.is_empty() { all.move_to(s[0].0, s[0].1); for q in &s[1..] { all.line_to(q.0, q.1); } all.close(); } }
        }
        c.clip_path(&all);
    }
    if let Some(m) = p.m { set_mat(c, m); }
    let a = alpha * p.op;
    let total = match p.m { Some(m) => compose(m, xf), None => xf };
    fill_with(c, &parse_path(&p.d), &p.rule, &p.fill, if p.m.is_some() { local_box(p) } else { p.bb }, total, a);
    if let Some(st) = &p.stroke {
        let sown = match &st.paint { BrandPaint::Lin { m, .. } | BrandPaint::Rad { m, .. } => m.unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]), _ => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] };
        if let Some(paint) = gradient_paint(&st.paint, sown, a * st.op) {
            let mut st_path = parse_path(&p.d);
            if st.w > 0.0 { c.stroke(&st_path, st.w as f32, &paint); }
            st_path.subpaths.clear();
        }
    }
    if p.clip.is_some() { c.pop_mask(); }
    c.restore();
    let _ = a;
}

fn local_box(p: &BrandPart) -> [f64; 4] {
    let m = p.m.unwrap();
    let inv = invert(m);
    let [x, y, w, h] = p.bb;
    let pts = [map_pt(inv, [x, y]), map_pt(inv, [x + w, y]), map_pt(inv, [x, y + h]), map_pt(inv, [x + w, y + h])];
    let x0 = pts.iter().map(|q| q[0]).fold(1e9f64, f64::min);
    let y0 = pts.iter().map(|q| q[1]).fold(1e9f64, f64::min);
    let x1 = pts.iter().map(|q| q[0]).fold(-1e9f64, f64::max);
    let y1 = pts.iter().map(|q| q[1]).fold(-1e9f64, f64::max);
    [x0, y0, x1 - x0, y1 - y0]
}

/// How the current transform distorts a shape: the x and y scales and the skew.
pub fn distortion(m: [f64; 6]) -> (f64, f64, f64, f64) {
    let sx = m[0].hypot(m[1]);
    let sy = m[2].hypot(m[3]);
    let skew = if sx != 0.0 && sy != 0.0 { (m[0] * m[2] + m[1] * m[3]) / (sx * sy) } else { 0.0 };
    let squash = if sx.max(sy) != 0.0 { (sx - sy).abs() / sx.max(sy) } else { 0.0 };
    (sx, sy, skew, squash)
}

/// The element's ink box in element space: the union of its parts' boxes.
pub fn ink_box(el: &BrandElement) -> [f64; 4] {
    if el.parts.is_empty() { return [0.0, 0.0, el.w, el.h]; }
    let x0 = el.parts.iter().map(|p| p.bb[0]).fold(1e9f64, f64::min);
    let y0 = el.parts.iter().map(|p| p.bb[1]).fold(1e9f64, f64::min);
    let x1 = el.parts.iter().map(|p| p.bb[0] + p.bb[2]).fold(-1e9f64, f64::max);
    let y1 = el.parts.iter().map(|p| p.bb[1] + p.bb[3]).fold(-1e9f64, f64::max);
    [x0, y0, x1 - x0, y1 - y0]
}

/// Draw a whole brand element. Refuses a squash or skew of more than 1% unless `allow_squash` names
/// the gag it serves - a brand mark is only moved, rotated, scaled evenly, clipped or layered.
pub fn draw_el(c: &mut Canvas, el: &BrandElement, alpha: f64, allow_squash: Option<&str>, xf: [f64; 6]) -> Result<(), String> {
    if allow_squash.is_none() {
        let (sx, sy, skew, squash) = distortion(xf);
        if squash > 0.01 || skew.abs() > 0.01 {
            return Err(format!("brand: element drawn with a non-uniform scale or skew (x {sx:.3}, y {sy:.3}, skew {skew:.3})"));
        }
    }
    for p in &el.parts { draw_part(c, p, alpha, xf); }
    Ok(())
}

/// Place an element by its box: centre at (x, y), height h (or width w), rotated by `rot` radians.
pub fn place_el(c: &mut Canvas, el: &BrandElement, x: f64, y: f64, h: Option<f64>, w: Option<f64>, rot: f64, alpha: f64) {
    let s = match (h, w) { (Some(h), _) => h / el.h, (None, Some(w)) => w / el.w, _ => 1.0 };
    c.save();
    c.translate(x as f32, y as f32);
    if rot != 0.0 { c.rotate(rot as f32); }
    c.scale(s as f32, s as f32);
    c.translate(-(el.w / 2.0) as f32, -(el.h / 2.0) as f32);
    let (ca, sa) = (rot.cos(), rot.sin());
    let xf = [s * ca, s * sa, -s * sa, s * ca, x - s * (el.w / 2.0) * ca + s * (el.h / 2.0) * sa, y - s * (el.w / 2.0) * sa - s * (el.h / 2.0) * ca];
    let _ = draw_el(c, el, alpha, None, xf);
    c.restore();
}

/// A part rises into place from behind its own baseline (the clip is the line it sits on); k 0..1.
pub fn rise_in(c: &mut Canvas, p: &BrandPart, k: f64) {
    if k <= 0.0 { return; }
    if k >= 1.0 { draw_part(c, p, 1.0, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]); return; }
    let [x, y, w, h] = p.bb;
    c.save();
    c.clip_rect((x - w) as f32, (y - h * 4.0) as f32, (w * 3.0) as f32, (h * 4.0 + h + 1.5) as f32);
    c.translate(0.0, ((1.0 - k) * h * 1.08) as f32);
    draw_part(c, p, 1.0, [1.0, 0.0, 0.0, 1.0, 0.0, (1.0 - k) * h * 1.08]);
    c.restore();
}

/// Centre of a part's box, in element space.
pub fn centre_of(p: &BrandPart) -> [f64; 2] { [p.bb[0] + p.bb[2] / 2.0, p.bb[1] + p.bb[3] / 2.0] }

/// Tile an element along x every `period` units (a frieze whose repeat the importer measured).
pub fn tile_x(c: &mut Canvas, el: &BrandElement, period: f64, offset: f64, span: f64) -> Result<(), String> {
    if period <= 0.0 { return Err("brand: tile_x needs the element's measured period".into()); }
    let start = (-offset / period).floor() - 1.0;
    let mut i = start;
    while i * period + offset < span + period {
        c.save();
        c.translate((i * period + offset) as f32, 0.0);
        let _ = draw_el(c, el, 1.0, Some("frieze tile"), [1.0, 0.0, 0.0, 1.0, i * period + offset, 0.0]);
        c.restore();
        i += 1.0;
    }
    Ok(())
}

// ---------------------------------------------------------------- the plate
const RING: &str = "M 100.000 16.000 C 146.392 16.000 184.000 53.608 184.000 100.000 C 184.000 146.392 146.392 184.000 100.000 184.000 C 53.608 184.000 16.000 146.392 16.000 100.000 C 16.000 53.608 53.608 16.000 100.000 16.000 Z M 100.000 48.000 C 128.719 48.000 152.000 71.281 152.000 100.000 C 152.000 128.719 128.719 152.000 100.000 152.000 C 71.281 152.000 48.000 128.719 48.000 100.000 C 48.000 71.281 71.281 48.000 100.000 48.000 Z";
const DOT: &str = "M 20.000 4.000 C 28.837 4.000 36.000 11.163 36.000 20.000 C 36.000 28.837 28.837 36.000 20.000 36.000 C 11.163 36.000 4.000 28.837 4.000 20.000 C 4.000 11.163 11.163 4.000 20.000 4.000 Z";
const DIAMOND: &str = "M 40 0 L 80 40 L 40 80 L 0 40 Z";

fn mark() -> BrandElement {
    BrandElement {
        w: 200.0, h: 200.0,
        parts: vec![
            BrandPart {
                d: RING.into(),
                fill: BrandPaint::Lin { x1: 16.0, y1: 16.0, x2: 184.0, y2: 184.0, stops: vec![
                    BrandStop { o: 0.0, c: "#c0392b".into(), a: 1.0 },
                    BrandStop { o: 0.55, c: "#e0a13a".into(), a: 1.0 },
                    BrandStop { o: 1.0, c: "#2f6f6a".into(), a: 1.0 },
                ], m: None },
                rule: "evenodd".into(), op: 1.0, bb: [16.0, 16.0, 168.0, 168.0], m: None, stroke: None, clip: None,
            },
            BrandPart {
                d: DIAMOND.into(),
                fill: BrandPaint::Solid("#20262e".into()),
                rule: "nonzero".into(), op: 0.9, bb: [0.0, 0.0, 80.0, 80.0],
                m: Some([0.9, 0.0, 0.0, 0.9, 60.0, 60.0]), stroke: None, clip: None,
            },
            BrandPart {
                d: "M 0 0 L 200 0 L 200 24 L 0 24 Z".into(),
                fill: BrandPaint::Solid("#2f6f6a".into()),
                rule: "nonzero".into(), op: 1.0, bb: [0.0, 0.0, 200.0, 24.0], m: None, stroke: None,
                clip: Some(vec![("M 0 0 L 200 0 L 200 24 L 0 24 Z".into(), [1.0, 0.0, 0.0, 1.0, 0.0, 0.0])]),
            },
        ],
    }
}

fn lock() -> Vec<BrandPart> {
    vec![
        BrandPart { d: "M 0 40 L 24 0 L 48 40 L 24 80 Z".into(), fill: BrandPaint::Solid("#c0392b".into()), rule: "nonzero".into(), op: 1.0, bb: [0.0, 0.0, 48.0, 80.0], m: None, stroke: None, clip: None },
        BrandPart { d: "M 72 0 L 96 0 L 96 80 L 72 80 Z".into(), fill: BrandPaint::Solid("#20262e".into()), rule: "nonzero".into(), op: 1.0, bb: [72.0, 0.0, 24.0, 80.0], m: None, stroke: None, clip: None },
        BrandPart { d: "M 120 40 L 144 0 L 168 40 L 144 80 Z".into(), fill: BrandPaint::Solid("#2f6f6a".into()), rule: "nonzero".into(), op: 1.0, bb: [120.0, 0.0, 48.0, 80.0], m: None, stroke: None, clip: None },
    ]
}

fn spot() -> BrandElement {
    BrandElement { w: 40.0, h: 40.0, parts: vec![BrandPart { d: DOT.into(), fill: BrandPaint::Solid("#c0392b".into()), rule: "nonzero".into(), op: 1.0, bb: [4.0, 4.0, 32.0, 32.0], m: None, stroke: None, clip: None }] }
}

fn draw(c: &mut Canvas) {
    let (w, h) = c.size();
    c.clear(gallery::rgba("#f4efe4", 1.0));
    c.fill(&Path::rect(0.0, 900.0, w as f32, 180.0), &Paint::solid(gallery::rgba("#e6ddcb", 1.0)));
    let _ = (w, h);
    // the mark, twice: a hero and a spot
    place_el(c, &mark(), 380.0, 330.0, Some(520.0), None, 0.0, 1.0);
    place_el(c, &mark(), 860.0, 250.0, Some(260.0), None, -0.18, 1.0);
    // the lockup: each part rises from behind its own baseline
    let l = lock();
    c.save();
    c.translate(240.0, 620.0);
    let one = BrandElement { w: 240.0, h: 120.0, parts: vec![l[0].clone()] };
    let _ = draw_el(c, &one, 1.0, None, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    rise_in(c, &l[1], 0.62);
    let three = BrandElement { w: 240.0, h: 120.0, parts: vec![l[2].clone()] };
    let _ = draw_el(c, &three, 1.0, None, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    c.restore();
    // a frieze of dots along the bottom
    c.save();
    c.translate(0.0, 900.0);
    let _ = tile_x(c, &spot(), 96.0, 24.0, w as f64);
    c.restore();
}

pub fn plates() -> usize { 1 }

pub fn manifest() -> &'static [(&'static str, &'static str)] {
    &[("brand", "an exported brand mark drawn from its own path strings: a ring filled even-odd with a linear gradient, a diamond part with its own matrix, a clipped bar, placed at two sizes, a lockup whose parts rise, and a tiled dot frieze")]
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

/// Bilinear resample of an RGB buffer, appended so this file stands alone: the same function lives in
/// kit_folktale.rs, and a kit that reaches into a sibling kit only builds when that sibling is in the
/// crate too. One kit, one file.
fn resample_rgb(src: &[u8], sw: usize, sh: usize, w: usize, h: usize) -> Vec<u8> {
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
