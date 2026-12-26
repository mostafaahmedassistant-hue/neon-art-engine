// RUBBER HOSE KIT. The cel-and-film machinery for a 1930s plate: the scene is a z-ordered list of
// PARTS; each part has painted fills (the back of the cel), a union outline, and ink details. The
// inker's line is uniform, with a slight wobble, and it stops where a nearer shape sits: every part
// knocks its own interior out of the ink beneath it. Then the film look: toning, per-frame grain,
// flicker, dust, gate weave, the rounded gate.
//
// DIVERGENCES from the TypeScript, recorded rather than tuned:
//  * g.pen()/the Gfx surface does not exist in this tree, so lines are stroked on Canvas with a
//    uniform width, exactly as the engine's inker does (its line is a constant-pressure brush).
//  * The engine lays the grain with a canvas PATTERN under globalCompositeOperation "overlay" and a
//    random translate. pattern_tiled() here has no pattern offset and folds Overlay onto Multiply, so
//    this kit does the overlay itself over the pixel buffer and takes the offset from the seeded rng.
//  * globalAlpha on fills becomes the alpha of the fill colour; this tree's pixels are straight-alpha.
use crate::canvas::{Blend, Canvas, FillRule, Paint, Path, Rgba};
use crate::gallery::cut_poly;
use crate::texpass;

pub const KIT: &str = "rubberhose";
pub fn plates() -> usize { 1 }
pub fn manifest() -> &'static [(&'static str, &'static str)] {
    &[("cb", "a cubic run"), ("qb", "a quadratic run"), ("ell", "a rotated ellipse run"),
      ("capsule", "a rounded tube between two points"), ("noodle", "a bowed hose arc, no elbow"),
      ("place", "place local points: mirror, squash, rotate, translate"),
      ("wob", "the inker's slow wobble field"), ("schedule", "each mark's start and end time"),
      ("paintFills", "fills flooded from the brush touch, stopped by the line"),
      ("inkCel", "union outlines that knock their own interior out of the ink beneath"),
      ("grainTile", "independent speckle per device pixel"), ("filmPrint", "the print")]
}

type P = [f64; 2];
const INK: Rgba = [22.0 / 255.0, 19.0 / 255.0, 15.0 / 255.0, 1.0];
const PI: f64 = std::f64::consts::PI;
fn clamp(v: f64, a: f64, b: f64) -> f64 { v.max(a).min(b) }

// ---------------------------------------------------------------- geometry
pub fn cb(a: P, c1: P, c2: P, b: P, n: usize) -> Vec<P> {
    (0..=n).map(|i| { let t = i as f64 / n as f64; let u = 1.0 - t;
        [u*u*u*a[0] + 3.0*u*u*t*c1[0] + 3.0*u*t*t*c2[0] + t*t*t*b[0],
         u*u*u*a[1] + 3.0*u*u*t*c1[1] + 3.0*u*t*t*c2[1] + t*t*t*b[1]] }).collect()
}
pub fn qb(a: P, c: P, b: P, n: usize) -> Vec<P> {
    (0..=n).map(|i| { let t = i as f64 / n as f64; let u = 1.0 - t;
        [u*u*a[0] + 2.0*u*t*c[0] + t*t*b[0], u*u*a[1] + 2.0*u*t*c[1] + t*t*b[1]] }).collect()
}
pub fn ell(cx: f64, cy: f64, rx: f64, ry: f64, rot: f64, n: usize) -> Vec<P> {
    (0..n).map(|i| { let a = (i as f64 / n as f64) * PI * 2.0;
        let (x, y) = (a.cos() * rx, a.sin() * ry);
        [cx + x * rot.cos() - y * rot.sin(), cy + x * rot.sin() + y * rot.cos()] }).collect()
}
pub fn capsule(a: P, b: P, r: f64, n: usize) -> Vec<P> {
    let ang = (b[1] - a[1]).atan2(b[0] - a[0]);
    let mut out = Vec::new();
    for i in 0..=n { let t = ang + PI / 2.0 + (i as f64 / n as f64) * PI; out.push([a[0] + t.cos() * r, a[1] + t.sin() * r]); }
    for i in 0..=n { let t = ang - PI / 2.0 + (i as f64 / n as f64) * PI; out.push([b[0] + t.cos() * r, b[1] + t.sin() * r]); }
    out
}
pub fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<P> { vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]] }
pub fn noodle(a: P, b: P, bend: f64, n: usize) -> Vec<P> {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = dx.hypot(dy) ; let l = if l == 0.0 { 1.0 } else { l };
    qb(a, [(a[0] + b[0]) / 2.0 - (dy / l) * bend, (a[1] + b[1]) / 2.0 + (dx / l) * bend], b, n)
}
pub fn place(pts: &[P], o: P, ang: f64, sx: f64, sy: f64, mirror: bool) -> Vec<P> {
    let (c, s) = (ang.cos(), ang.sin());
    pts.iter().map(|p| { let x = (if mirror { -p[0] } else { p[0] }) * sx; let y = p[1] * sy;
        [o[0] + x * c - y * s, o[1] + x * s + y * c] }).collect()
}
/// the inker's slight wobble: two noise tables only, so a new drawing samples elsewhere in them
pub fn wob(n: &mut texpass::Noise, pts: &[P], amp: f64, seed: f64) -> Vec<P> {
    let ox = (seed * 97.31) % 5000.0; let oy = (seed * 57.17) % 5000.0;
    pts.iter().map(|p| [
        p[0] + (n.fractal(1930, p[0] + ox, p[1] + oy, 0.035, 0.035, 2, 0.0) - 0.5) * amp,
        p[1] + (n.fractal(1931, p[0] + oy, p[1] + ox, 0.035, 0.035, 2, 0.0) - 0.5) * amp]).collect()
}
pub fn poly_len(s: &[P]) -> f64 { s.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum() }
pub fn poly_area(s: &[P]) -> f64 {
    let mut a = 0.0;
    for i in 0..s.len() { let q = s[(i + 1) % s.len()]; a += s[i][0] * q[1] - q[0] * s[i][1]; }
    (a / 2.0).abs()
}

// ---------------------------------------------------------------- the scene as parts
pub struct Fill { pub pts: Vec<P>, pub col: Rgba, pub alpha: f64, pub touch: Option<P>, pub rank: i32 }
pub struct Line { pub pts: Vec<P>, pub w: f64, pub closed: bool, pub rank: i32, pub col: Option<Rgba> }
pub struct Part { pub fills: Vec<Fill>, pub outline: Vec<Vec<P>>, pub ow: f64, pub orank: i32,
                  pub details: Vec<Line>, pub knock: bool }
impl Part {
    fn new() -> Part { Part { fills: Vec::new(), outline: Vec::new(), ow: 5.0, orank: 0, details: Vec::new(), knock: true } }
    fn fill(mut self, pts: Vec<P>, col: Rgba, rank: i32) -> Part { self.fills.push(Fill { pts, col, alpha: 1.0, touch: None, rank }); self }
    fn outline(mut self, o: Vec<Vec<P>>, w: f64, rank: i32) -> Part { self.outline = o; self.ow = w; self.orank = rank; self }
    fn detail(mut self, pts: Vec<P>, w: f64, rank: i32, closed: bool) -> Part {
        self.details.push(Line { pts, w, closed, rank, col: None }); self }
}

// ---------------------------------------------------------------- the schedule of marks
pub struct Schedule { m: std::collections::HashMap<(usize, char, usize), [f64; 2]> }
impl Schedule {
    fn get(&self, k: (usize, char, usize)) -> Option<[f64; 2]> { self.m.get(&k).copied() }
}
fn lay(items: &mut Vec<((usize, char, usize), i32, usize, f64)>) -> Schedule {
    items.sort_by(|a, b| a.1.cmp(&b.1).then(a.2.cmp(&b.2)));
    let tot: f64 = items.iter().map(|i| i.3).sum();
    let mut m = std::collections::HashMap::new();
    let mut t = 0.0;
    for (k, _, _, w) in items.iter() { m.insert(*k, [t / tot, (t + w) / tot]); t += w; }
    Schedule { m }
}
pub fn schedule(parts: &[Part]) -> (Schedule, Schedule) {
    let mut ink = Vec::new(); let mut fl = Vec::new();
    for (z, pt) in parts.iter().enumerate() {
        for (i, o) in pt.outline.iter().enumerate() { ink.push(((z, 'o', i), pt.orank, z * 100 + i, 5.0 + poly_len(o) / 55.0)); }
        for (i, d) in pt.details.iter().enumerate() { ink.push(((z, 'd', i), d.rank, z * 100 + 50 + i, 4.0 + poly_len(&d.pts) / 55.0)); }
        for (i, f) in pt.fills.iter().enumerate() { fl.push(((z, 'f', i), f.rank, z * 100 + i, 0.8 + poly_area(&f.pts).sqrt() / 30.0)); }
    }
    (lay(&mut ink), lay(&mut fl))
}
fn at(sch: &Schedule, k: (usize, char, usize), p: f64) -> f64 {
    if p >= 1.0 { return 1.0; }
    match sch.get(k) { Some(w) => { if w[1] <= w[0] { 1.0 } else { clamp((p - w[0]) / (w[1] - w[0]), 0.0, 1.0) } }, None => 1.0 }
}

// ---------------------------------------------------------------- painting the cel
fn trace(pts: &[P], close: bool) -> Path {
    let mut p = Path::new();
    if pts.is_empty() { return p; }
    p.move_to(pts[0][0] as f32, pts[0][1] as f32);
    for q in &pts[1..] { p.line_to(q[0] as f32, q[1] as f32); }
    if close { p.close(); }
    p
}
pub fn paint_fills(c: &mut Canvas, parts: &[Part], sch: &Schedule, p: f64) {
    for (z, pt) in parts.iter().enumerate() {
        for (i, f) in pt.fills.iter().enumerate() {
            let q = at(sch, (z, 'f', i), p);
            if q <= 0.0 { continue; }
            let col: Rgba = [f.col[0], f.col[1], f.col[2], f.col[3] * f.alpha as f32];
            if q < 1.0 {
                let t = f.touch.unwrap_or_else(|| {
                    let mut a: P = [0.0, 0.0];
                    for q in &f.pts { a[0] += q[0] / f.pts.len() as f64; a[1] += q[1] / f.pts.len() as f64; }
                    a
                });
                let mut rm: f64 = 0.0;
                for q in &f.pts { rm = rm.max((q[0] - t[0]).hypot(q[1] - t[1])); }
                let rad = rm * (1.0 - (1.0 - q) * (1.0 - q)) + 2.0;
                let mut circ = Vec::new();
                for k in 0..=40 { let a = (k as f64 / 40.0) * PI * 2.0; let rr = rad * (1.0 + 0.06 * (a * 5.0 + z as f64).sin());
                    circ.push([t[0] + a.cos() * rr, t[1] + a.sin() * rr]); }
                c.save();
                c.clip_path(&trace(&circ, true));
                c.fill(&trace(&f.pts, true), &Paint::solid(col));
                c.restore();
                continue;
            }
            c.fill(&trace(&f.pts, true), &Paint::solid(col));
        }
    }
}
pub fn ink_cel(c: &mut Canvas, parts: &[Part], sch: &Schedule, p: f64) {
    for (z, pt) in parts.iter().enumerate() {
        let knock = |c: &mut Canvas| {
            if !pt.knock { return; }
            c.save();
            c.set_blend(Blend::DestinationOut);
            let src: Vec<&Vec<P>> = if !pt.outline.is_empty() { pt.outline.iter().collect() }
                                    else { pt.fills.iter().filter(|f| f.alpha >= 1.0).map(|f| &f.pts).collect() };
            for o in src { c.fill(&trace(o, true), &Paint::solid([0.0, 0.0, 0.0, 1.0])); }
            c.restore();
        };
        knock(c);
        if !pt.outline.is_empty() {
            for (i, o) in pt.outline.iter().enumerate() {
                let q = at(sch, (z, 'o', i), p);
                if q <= 0.0 { continue; }
                let path = if q >= 1.0 { trace(o, true) }
                           else { let mut c2 = o.clone(); c2.push(o[0]); trace(&cut_poly(&c2, q), false) };
                c.stroke(&path, (pt.ow * 2.0) as f32, &Paint::solid(INK));
            }
            knock(c);
        }
        for (i, d) in pt.details.iter().enumerate() {
            let q = at(sch, (z, 'd', i), p);
            if q <= 0.0 { continue; }
            let path = if q >= 1.0 { trace(&d.pts, d.closed) }
                       else { let mut c2 = d.pts.clone(); if d.closed { c2.push(d.pts[0]); } trace(&cut_poly(&c2, q), false) };
            c.stroke(&path, d.w as f32, &Paint::solid(d.col.unwrap_or(INK)));
        }
    }
}

// ---------------------------------------------------------------- film
/// a grain tile: independent speckle per device pixel, mid-grey centred, built once per seed
pub fn grain_tile(n: usize, seed: u32) -> Vec<u8> {
    let mut r = texpass::Rng::new(seed);
    let mut t = vec![0u8; n * n * 4];
    for i in 0..n * n {
        let v = (r.next() + r.next() + r.next()) / 3.0;
        let g = (clamp(0.5 + (v - 0.5) * 2.2, 0.0, 1.0) * 255.0).round() as u8;
        t[i * 4] = g; t[i * 4 + 1] = g; t[i * 4 + 2] = g; t[i * 4 + 3] = 255;
    }
    t
}
fn overlay_pass(c: &mut Canvas, tile: &[u8], n: usize, alpha: f32, ox: usize, oy: usize) {
    let (w, h) = c.size();
    let px = c.pixels_mut();
    for y in 0..h {
        for x in 0..w {
            let t = (((y + oy) % n) * n + ((x + ox) % n)) * 4;
            let s = tile[t] as f32 / 255.0;
            let i = (y * w + x) * 4;
            let a = px[i + 3];
            if a <= 0.0 { continue; }
            for k in 0..3 {
                let d = px[i + k] / a;
                let o = if d < 0.5 { 2.0 * s * d } else { 1.0 - 2.0 * (1.0 - s) * (1.0 - d) };
                px[i + k] = (d + (o - d) * alpha) * a;
            }
        }
    }
}
pub fn film_print(c: &mut Canvas, w: f64, h: f64, seed: u32) {
    let mut r = texpass::Rng::new(7000 + seed * 13);
    // a warm silver print
    c.save();
    c.set_blend(Blend::Multiply);
    c.fill(&Path::rect(0.0, 0.0, w as f32, h as f32), &Paint::solid([236.0 / 255.0, 223.0 / 255.0, 198.0 / 255.0, 1.0]));
    c.restore();
    // the grain, over the whole frame
    let n = 256usize;
    let tile = grain_tile(n, 1931);
    let (ox, oy) = ((r.next() * n as f64) as usize, (r.next() * n as f64) as usize);
    overlay_pass(c, &tile, n, 0.34, ox, oy);
    // the lamp flickers
    let f = 0.02 + r.next() * 0.05;
    c.fill(&Path::rect(0.0, 0.0, w as f32, h as f32), &Paint::solid([20.0 / 255.0, 14.0 / 255.0, 8.0 / 255.0, f as f32]));
    // dust on the print: black flecks (dirt on the positive) and white ones (dirt on the negative)
    let nd = 5 + (r.next() * 5.0) as usize;
    for _ in 0..nd {
        let (x, y) = (r.next() * w, r.next() * h);
        let s = 1.0 + r.next() * 2.6;
        let dark = r.next() < 0.6;
        let col: Rgba = if dark { [18.0 / 255.0, 12.0 / 255.0, 8.0 / 255.0, 0.7] } else { [1.0, 250.0 / 255.0, 236.0 / 255.0, 0.75] };
        c.fill(&trace(&ell(x, y, s, s * (0.5 + r.next()), r.next() * 3.0, 8), true), &Paint::solid(col));
    }
    if r.next() < 0.55 {
        let (x, y, a) = (r.next() * w, r.next() * h, r.next() * 6.0);
        let hair = qb([x, y], [x + a.cos() * 30.0, y + a.sin() * 30.0 + 12.0], [x + (a + 1.0).cos() * 44.0, y + (a + 1.0).sin() * 40.0], 16);
        c.stroke(&trace(&hair, false), 1.0, &Paint::solid([20.0 / 255.0, 14.0 / 255.0, 8.0 / 255.0, 0.55]));
    }
    // the scratch the sprocket made
    let sx = w * (0.62 + r.next() * 0.3);
    let mut sc = Path::new();
    sc.move_to(sx as f32, 0.0);
    sc.line_to((sx + (r.next() - 0.5) * 6.0) as f32, h as f32);
    c.stroke(&sc, 1.2, &Paint::solid([1.0, 250.0 / 255.0, 236.0 / 255.0, 0.35]));
    // the lamp's vignette
    c.fill_radial2(&Path::rect(0.0, 0.0, w as f32, h as f32), None,
        (w * 0.48, h * 0.44), w * 0.2, (w / 2.0, h / 2.0), w * 0.78,
        &[(0.0, [0.0, 0.0, 0.0, 0.0]), (1.0, [22.0 / 255.0, 14.0 / 255.0, 6.0 / 255.0, 0.55])]);
    // the projector's gate
    let m = 16.0; let rr = 46.0;
    let mut g = Path::new();
    g.move_to(0.0, 0.0); g.line_to(w as f32, 0.0); g.line_to(w as f32, h as f32); g.line_to(0.0, h as f32); g.close();
    let (x0, y0, x1, y1) = (m, m, w - m, h - m);
    let arc = |g: &mut Path, cx: f64, cy: f64, a0: f64, a1: f64| {
        for k in 0..=12 { let a = a0 + (a1 - a0) * (k as f64 / 12.0);
            g.line_to((cx + a.cos() * rr) as f32, (cy + a.sin() * rr) as f32); }
    };
    g.move_to((x0 + rr) as f32, y0 as f32);
    g.line_to((x1 - rr) as f32, y0 as f32); arc(&mut g, x1 - rr, y0 + rr, -PI / 2.0, 0.0);
    g.line_to(x1 as f32, (y1 - rr) as f32); arc(&mut g, x1 - rr, y1 - rr, 0.0, PI / 2.0);
    g.line_to((x0 + rr) as f32, y1 as f32); arc(&mut g, x0 + rr, y1 - rr, PI / 2.0, PI);
    g.line_to(x0 as f32, (y0 + rr) as f32); arc(&mut g, x0 + rr, y0 + rr, PI, PI * 1.5);
    g.close();
    c.fill_rule(&g, &Paint::solid([11.0 / 255.0, 9.0 / 255.0, 7.0 / 255.0, 1.0]), FillRule::EvenOdd);
}

// ---------------------------------------------------------------- the scene
fn scene(w: f64, h: f64) -> Vec<Part> {
    let mut n = texpass::Noise::new();
    let mut parts: Vec<Part> = Vec::new();
    let sky: Rgba = [0.93, 0.90, 0.82, 1.0];
    let cream: Rgba = [0.96, 0.93, 0.85, 1.0];
    let red: Rgba = [0.80, 0.18, 0.15, 1.0];
    let blue: Rgba = [0.16, 0.28, 0.42, 1.0];
    let ochre: Rgba = [0.78, 0.58, 0.22, 1.0];
    let brown: Rgba = [0.35, 0.24, 0.16, 1.0];
    // the sheet behind everything
    let mut back = Part::new().fill(rect(-20.0, -20.0, w + 20.0, h + 20.0), sky, 0);
    back.knock = false;
    parts.push(back);
    // a sun, upper left, with its rays
    let (sx, sy, sr) = (w * 0.24, h * 0.20, w * 0.13);
    let mut sun = Part::new().fill(ell(sx, sy, sr, sr, 0.0, 40), ochre, 1)
        .outline(vec![ell(sx, sy, sr, sr, 0.0, 40)], 4.0, 1);
    for k in 0..12 {
        let a = k as f64 / 12.0 * PI * 2.0;
        let a0: P = [sx + a.cos() * sr * 1.22, sy + a.sin() * sr * 1.22];
        let a1: P = [sx + a.cos() * sr * 1.62, sy + a.sin() * sr * 1.62];
        sun = sun.detail(wob(&mut n, &[a0, a1], 3.0, k as f64 + 3.0), 4.0, 1, false);
    }
    parts.push(sun);
    // the ground: a band with a rolling top edge
    let gy = h * 0.72;
    let mut ground_pts: Vec<P> = (0..=24).map(|i| { let x = -20.0 + (w + 40.0) * (i as f64 / 24.0);
        [x, gy + (n.fractal(700, x, 0.0, 0.004, 0.004, 2, 0.0) - 0.5) * 46.0] }).collect();
    ground_pts.push([w + 20.0, h + 20.0]);
    ground_pts.push([-20.0, h + 20.0]);
    parts.push(Part::new().fill(ground_pts.clone(), ochre, 2).outline(vec![ground_pts], 4.5, 2));
    // the character: legs, shoes, torso, arms, gloves, head
    let cx = w * 0.52;
    let hip = [cx, h * 0.60];
    for s in [-1.0f64, 1.0] {
        let foot = [cx + s * w * 0.16, h * 0.735];
        let leg = noodle(hip, foot, s * 14.0, 18);
        let shoe = capsule([foot[0] - s * 26.0, foot[1] + 10.0], [foot[0] + s * 44.0, foot[1] + 14.0], 15.0, 10);
        parts.push(Part::new().fill(capsule(hip, foot, 15.0, 10), blue, 3)
            .outline(vec![capsule(hip, foot, 15.0, 10)], 4.0, 3)
            .detail(wob(&mut n, &leg, 2.0, 11.0 + s), 3.0, 4, false));
        parts.push(Part::new().fill(shoe.clone(), brown, 5).outline(vec![shoe], 4.0, 5));
    }
    let chest = [cx, h * 0.47];
    parts.push(Part::new().fill(capsule(hip, chest, 46.0, 14), red, 6)
        .outline(vec![capsule(hip, chest, 46.0, 14)], 4.5, 6)
        .detail(wob(&mut n, &[[cx - 30.0, h * 0.545], [cx + 30.0, h * 0.545]], 2.0, 21.0), 3.0, 7, false));
    for s in [-1.0f64, 1.0] {
        let sh = [cx + s * 42.0, h * 0.475];
        let hand = [cx + s * w * 0.20, h * 0.42];
        let arm = noodle(sh, hand, s * 22.0, 18);
        parts.push(Part::new().fill(capsule(sh, hand, 12.0, 10), red, 8)
            .outline(vec![capsule(sh, hand, 12.0, 10)], 4.0, 8)
            .detail(wob(&mut n, &arm, 2.0, 31.0 + s), 3.0, 9, false));
        let glove = ell(hand[0], hand[1], 26.0, 22.0, s * 0.4, 24);
        parts.push(Part::new().fill(glove.clone(), cream, 10).outline(vec![glove], 4.0, 10));
    }
    let head = ell(cx, h * 0.345, 92.0, 84.0, 0.0, 44);
    parts.push(Part::new().fill(head.clone(), cream, 11).outline(vec![head], 5.0, 11)
        // the face: two eyes and a rubber-hose smile
        .detail(wob(&mut n, &ell(cx - 32.0, h * 0.325, 9.0, 13.0, 0.0, 16), 1.5, 41.0), 3.0, 12, true)
        .detail(wob(&mut n, &ell(cx + 32.0, h * 0.325, 9.0, 13.0, 0.0, 16), 1.5, 42.0), 3.0, 12, true)
        .detail(wob(&mut n, &qb([cx - 34.0, h * 0.375], [cx, h * 0.415], [cx + 34.0, h * 0.375], 20), 1.5, 43.0), 3.2, 13, false));
    // a hat, so the silhouette reads at a glance
    let brim = capsule([cx - 104.0, h * 0.285], [cx + 104.0, h * 0.285], 11.0, 10);
    let crown = capsule([cx, h * 0.245], [cx, h * 0.285], 42.0, 12);
    parts.push(Part::new().fill(brim.clone(), brown, 14).fill(crown.clone(), brown, 14)
        .outline(vec![brim, crown], 4.0, 14));
    parts
}

pub fn plate(w: usize, h: usize, t: f32, probe: bool) -> Vec<u8> {
    let (fw, fh) = (720.0, 1280.0);
    let s = w as f64 / fw;
    let mut c = Canvas::new(w, h);
    c.scale(s as f32, s as f32);
    let parts = scene(fw, fh);
    let (ink, fill) = schedule(&parts);
    let p = 1.0;
    paint_fills(&mut c, &parts, &fill, p);
    // THE CEL. The fills are the BACK of the cel and the ink is the front, so the ink goes on its own
    // layer: a knock erases what is under the ink, and if the fills shared that layer every part would
    // erase its own paint and the plate would read as a silhouette. Composited after, the knocks reach
    // only ink.
    let mut inklayer = Canvas::new(w, h);
    inklayer.scale(s as f32, s as f32);
    ink_cel(&mut inklayer, &parts, &ink, p);
    inklayer.compose_at(&mut c, 0.0, 0.0);
    film_print(&mut c, fw, fh, if probe { 1 } else { 0 });
    let _ = t;
    let mut rgb = vec![255u8; w * h * 3];
    c.compose_into(&mut rgb);
    rgb
}
