// kit_material: the material kit - rich, shaded, large-subject science films where a material
// changes state on screen and the pixels have to prove it (copper turning sea-green, grease ending
// up inside a micelle, egg white turning opaque). Ported from the 0.18.0 TypeScript
// `src/canvas-core/episode-kit.material.ts` (599 lines), not from the Dec 10 port: that transcribed
// art-engine 0.12.6, and every reference still made from it measures an older picture.
//
// The kit is a drawing vocabulary, not a scene. It draws through `canvas.rs` and nothing else, so a
// film that uses it never touches the renderer.
//
// The plate (`plate()`) is the proof: one composition that draws every primitive made of geometry
// and surface, in a fixed order, as a pure function of seconds. The reference at
// `harness/material/engine-reference.png` was rendered by the 0.18.0 TypeScript kit itself from the
// same composition (`harness/material/materialPlate.ts`), at t = 0.5 s, probe = false, 1080x1920.
//
// Three things the canvas layer does not have and this file keeps to itself:
//   * a TWO-CENTRE radial gradient (`fill_radial2`). The engine's `createRadialGradient` takes two
//     circles and every shaded sphere/blob in the kit is built on it; a single-centre `Paint::Radial`
//     would move the highlight and flatten the terminator.
//   * an elliptical soft shadow under a scale transform (`soft_shadow`), which a canvas gradient
//     cannot express because this layer evaluates gradients in canvas space, not user space.
//   * the kit's own `globalAlpha` (threaded as an alpha argument), because a group buffer per dot
//     would cost 260 full canvases in one `speckle`.
use crate::canvas::{Blend, Canvas, Face, FillRule, Mat, Paint, Path, Rgba};

pub const KIT: &str = "material";
/// The kit's own frame: every number in the plate is authored here.
pub const PW: usize = 1080;
pub const PH: usize = 1920;
/// The canonical comparison point (merge contract): t = 0.5 s, probe = false.
pub const CANON_T: f32 = 0.5;

pub type P = [f64; 2];

// ---------------------------------------------------------------- palettes
#[derive(Clone, Copy)]
pub struct Palette {
    pub hi: &'static str,
    pub mid: &'static str,
    pub lo: &'static str,
    pub rim: Option<&'static str>,
}

pub const COPPER: Palette = Palette { hi: "#ffd9a8", mid: "#c96f3b", lo: "#6e3318", rim: Some("#3d1c0c") };
pub const OXIDE: Palette = Palette { hi: "#8a5a36", mid: "#5b3a22", lo: "#2e1c10", rim: None };
pub const PATINA: Palette = Palette { hi: "#b8f0dc", mid: "#3fae94", lo: "#17604f", rim: Some("#0b3a30") };
pub const GREASE: Palette = Palette { hi: "#ffe3a1", mid: "#e89a1e", lo: "#9a5604", rim: Some("#6b3a02") };
pub const WATER_HEAD: Palette = Palette { hi: "#d8f6ff", mid: "#35b6e8", lo: "#0d6ea8", rim: Some("#084a73") };
pub const YOLK: Palette = Palette { hi: "#ffd98a", mid: "#f28c13", lo: "#b85a05", rim: None };
pub const STEEL: Palette = Palette { hi: "#cfd8e2", mid: "#5b6673", lo: "#232a33", rim: None };

/// `MATERIALS` in the kit, by the names a film uses.
pub fn material(name: &str) -> Palette {
    match name {
        "copper" => COPPER,
        "oxide" => OXIDE,
        "patina" => PATINA,
        "grease" => GREASE,
        "waterHead" => WATER_HEAD,
        "yolk" => YOLK,
        "steel" => STEEL,
        _ => COPPER,
    }
}

pub const TAU: f64 = std::f64::consts::PI * 2.0;

// ---------------------------------------------------------------- numbers
pub fn clamp(x: f64, a: f64, b: f64) -> f64 { if x < a { a } else if x > b { b } else { x } }
pub fn clamp01(x: f64) -> f64 { clamp(x, 0.0, 1.0) }
pub fn lerp(a: f64, b: f64, x: f64) -> f64 { a + (b - a) * x }
/// The kit's smoothstep, exactly: clamp, then x*x*(3-2x).
pub fn ss(x: f64) -> f64 { let x = clamp01(x); x * x * (3.0 - 2.0 * x) }
/// A smooth 0..1 between two times in seconds (`seg` in the kit; the film's motion layer is off in
/// the plate, so this is the plain smoothstep the kit falls back to).
pub fn seg(t: f64, a: f64, b: f64) -> f64 { if b > a { ss((t - a) / (b - a)) } else if t >= b { 1.0 } else { 0.0 } }
/// The raw smoothstep segment: for a PROGRESS, not a moment (`segRaw` in the kit).
pub fn seg_raw(t: f64, a: f64, b: f64) -> f64 { seg(t, a, b) }

// ---------------------------------------------------------------- colour
pub fn hex(h: &str) -> [f64; 3] {
    let s = h.trim_start_matches('#');
    let v = |i: usize| u8::from_str_radix(s.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0) as f64;
    [v(0), v(2), v(4)]
}

pub fn rgba(h: &str, a: f64) -> Rgba {
    let v = hex(h);
    [(v[0] / 255.0) as f32, (v[1] / 255.0) as f32, (v[2] / 255.0) as f32, a as f32]
}

/// `mix()`: an sRGB component lerp, rounded, as `#rrggbb`.
pub fn mix(a: &str, b: &str, x: f64) -> String {
    let (p, q) = (hex(a), hex(b));
    let x = clamp01(x);
    let mut s = String::from("#");
    for i in 0..3 {
        let v = lerp(p[i], q[i], x).round().clamp(0.0, 255.0) as u8;
        s.push_str(&format!("{:02x}", v));
    }
    s
}

fn alpha(c: Rgba, a: f64) -> Rgba { [c[0], c[1], c[2], (c[3] as f64 * a) as f32] }

// ---------------------------------------------------------------- seeded randomness
/// The kit's `rng(seed)`: a mulberry32, bit for bit, so a frame draws identically in any order.
pub struct Rng { a: u32 }
impl Rng {
    pub fn new(seed: u32) -> Rng { Rng { a: seed } }
    pub fn next(&mut self) -> f64 {
        self.a = self.a.wrapping_add(0x6d2b_79f5);
        let mut t = (self.a ^ (self.a >> 15)).wrapping_mul(1 | self.a);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        ((t ^ (t >> 14)) as f64) / 4_294_967_296.0
    }
}

// ---------------------------------------------------------------- paint
fn ramp(stops: &[(f64, Rgba)], t: f64) -> Rgba {
    if stops.is_empty() { return [0.0, 0.0, 0.0, 1.0]; }
    if t <= stops[0].0 { return stops[0].1; }
    for w in stops.windows(2) {
        let (t0, c0) = w[0];
        let (t1, c1) = w[1];
        if t <= t1 {
            let f = if t1 > t0 { (t - t0) / (t1 - t0) } else { 1.0 };
            return [c0[0] + (c1[0] - c0[0]) * f as f32, c0[1] + (c1[1] - c0[1]) * f as f32, c0[2] + (c1[2] - c0[2]) * f as f32, c0[3] + (c1[3] - c0[3]) * f as f32];
        }
    }
    stops[stops.len() - 1].1
}

/// Colours at explicit offsets, the way a canvas gradient takes them.
fn stops_of(s: &[(f64, &str)]) -> Vec<(f64, Rgba)> {
    s.iter().map(|(t, c)| (*t, rgba(c, 1.0))).collect()
}

fn paint_linear(from: P, to: P, stops: Vec<(f64, Rgba)>) -> Paint {
    Paint::Linear { from: (from[0] as f32, from[1] as f32), to: (to[0] as f32, to[1] as f32), stops: stops.into_iter().map(|(t, c)| (t as f32, c)).collect() }
}

fn paint_radial(at: P, r0: f64, r1: f64, stops: Vec<(f64, Rgba)>) -> Paint {
    Paint::Radial { at: (at[0] as f32, at[1] as f32), r0: r0 as f32, r1: r1 as f32, stops: stops.into_iter().map(|(t, c)| (t as f32, c)).collect() }
}

/// Straight-alpha source over the canvas's premultiplied buffer.
fn over(px: &mut [f32], i: usize, c: Rgba) {
    let a = c[3];
    if a <= 0.0 { return; }
    let ia = 1.0 - a;
    px[i] = c[0] * a + px[i] * ia;
    px[i + 1] = c[1] * a + px[i + 1] * ia;
    px[i + 2] = c[2] * a + px[i + 2] * ia;
    px[i + 3] = a + px[i + 3] * ia;
}

fn path_bounds(p: &Path) -> (f64, f64, f64, f64) {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for s in &p.subpaths {
        for (x, y) in s {
            x0 = x0.min(*x as f64); y0 = y0.min(*y as f64);
            x1 = x1.max(*x as f64); y1 = y1.max(*y as f64);
        }
    }
    (x0, y0, x1, y1)
}

/// The canvas's `createRadialGradient(x0,y0,r0, x1,y1,r1)`: a gradient between TWO circles. The
/// colour at a point is the `t` where the circle C(t)=C0+t*(C1-C0) of radius R(t)=r0+t*(r1-r0)
/// passes through it, i.e. the root of |P-C(t)|^2 = R(t)^2, clamped to 0..1.
pub fn fill_radial2(c: &mut Canvas, shape: &Path, clip: Option<&Path>, c0: P, r0: f64, c1: P, r1: f64, stops: &[(f64, Rgba)]) {
    // DELEGATES to the shared Canvas::fill_radial2. This used to be a hand-written copy that
    // rasterised the shape into a scratch buffer at the shape's OWN coordinates and wrote the
    // result into c.pixels_mut() at those same coordinates - so under any non-identity CTM the
    // whole gradient landed at the path's local position: a fragment at the canvas origin for a
    // blob translated 600 px, and a highlight a few pixels off its own sphere under the scene's
    // 1.0138 push scale. The shared layer owns this function; there must not be two.
    c.fill_radial2(shape, clip, (c0[0], c0[1]), r0, (c1[0], c1[1]), r1, stops);
}

// ---------------------------------------------------------------- scene light
/// Vertical gradient scene with the kit's soft vignette. The vignette is a two-centre radial, so it
/// goes through `fill_radial2` rather than a single-centre `Paint::Radial`.
pub fn gradient_scene(c: &mut Canvas, w: f64, h: f64, stops: &[(f64, &str)], vignette: f64) {
    let p = Path::rect(0.0, 0.0, w as f32, h as f32);
    c.fill(&p, &paint_linear([0.0, 0.0], [0.0, h], stops_of(stops)));
    if vignette > 0.0 {
        let v = [(0.0, rgba("#000000", 0.0)), (1.0, rgba("#000000", vignette))];
        fill_radial2(c, &p, None, [w / 2.0, h * 0.42], h * 0.18, [w / 2.0, h * 0.5], h * 0.72, &v);
    }
}

pub fn glow(c: &mut Canvas, x: f64, y: f64, r: f64, color: &str, a: f64) {
    let stops = [(0.0, rgba(color, a)), (1.0, rgba(color, 0.0))];
    c.fill(&circle(x, y, r), &paint_radial([x, y], 0.0, r, stops.to_vec()));
}

/// The kit's `softShadow`: a radial fade under `translate(x,y); scale(1, ry/rx)`. Written per pixel
/// because a canvas gradient here is evaluated in canvas space and cannot carry that scale.
pub fn soft_shadow(c: &mut Canvas, x: f64, y: f64, rx: f64, ry: f64, a: f64) {
    let (w, h) = c.size();
    let x0 = ((x - rx).floor().max(0.0)) as usize;
    let y0 = ((y - ry).floor().max(0.0)) as usize;
    let x1 = (((x + rx).ceil() as i64) + 1).min(w as i64).max(0) as usize;
    let y1 = (((y + ry).ceil() as i64) + 1).min(h as i64).max(0) as usize;
    if x1 <= x0 || y1 <= y0 { return; }
    let px = c.pixels_mut();
    for py in y0..y1 {
        for pxi in x0..x1 {
            let dx = (pxi as f64 + 0.5 - x) / rx;
            let dy = (py as f64 + 0.5 - y) / ry;
            let d = (dx * dx + dy * dy).sqrt();
            if d >= 1.0 { continue; }
            let al = a * (1.0 - d);
            if al <= 0.0 { continue; }
            over(px, (py * w + pxi) * 4, [0.0, 0.0, 0.0, al as f32]);
        }
    }
}

/// Seeded speckle/texture inside the current clip (the caller clips).
pub fn speckle(c: &mut Canvas, seed: u32, x: f64, y: f64, w: f64, h: f64, colors: &[&str], n: usize, r_max: f64, al: f64) {
    let mut r = Rng::new(seed);
    for _ in 0..n {
        let a = al * (0.25 + r.next() * 0.75);
        let col = colors[((r.next() * colors.len() as f64) as usize) % colors.len()];
        let px = x + r.next() * w;
        let py = y + r.next() * h;
        let pr = 1.0 + r.next() * r_max;
        let rot = r.next() * TAU;
        let col = alpha(rgba(col, 1.0), a);
        c.fill(&ellipse(px, py, pr, pr * (0.5 + r.next() * 0.7), rot), &Paint::solid(col));
    }
}

// ---------------------------------------------------------------- paths
/// A circle at the engine's own smoothness: Skia draws a true circle, and 48 chords (the layer's
/// `Path::circle`) leave a visible sagitta at these radii, so this uses 192.
pub fn circle(cx: f64, cy: f64, r: f64) -> Path {
    let mut p = Path::new();
    let n = 192;
    for i in 0..=n {
        let a = i as f64 / n as f64 * TAU;
        let (x, y) = (cx + r * a.cos(), cy + r * a.sin());
        if i == 0 { p.move_to(x as f32, y as f32) } else { p.line_to(x as f32, y as f32) }
    }
    p.close();
    p
}

/// `ctx.ellipse(cx, cy, rx, ry, rot, 0, TAU)` as four cubic arcs (kappa), rotated about its centre.
pub fn ellipse(cx: f64, cy: f64, rx: f64, ry: f64, rot: f64) -> Path {
    const K: f64 = 0.552_284_749_830_793_6;
    let (s, co) = rot.sin_cos();
    let at = |x: f64, y: f64| -> (f32, f32) {
        let (px, py) = (x * co - y * s, x * s + y * co);
        ((cx + px) as f32, (cy + py) as f32)
    };
    let mut p = Path::new();
    let (sx, sy) = at(rx, 0.0);
    p.move_to(sx, sy);
    let seg = |p: &mut Path, c1: (f64, f64), c2: (f64, f64), e: (f64, f64)| {
        let (a1x, a1y) = at(c1.0, c1.1);
        let (a2x, a2y) = at(c2.0, c2.1);
        let (ex, ey) = at(e.0, e.1);
        p.cubic_to(a1x, a1y, a2x, a2y, ex, ey);
    };
    seg(&mut p, (rx, ry * K), (rx * K, ry), (0.0, ry));
    seg(&mut p, (-rx * K, ry), (-rx, ry * K), (-rx, 0.0));
    seg(&mut p, (-rx, -ry * K), (-rx * K, -ry), (0.0, -ry));
    seg(&mut p, (rx * K, -ry), (rx, -ry * K), (rx, 0.0));
    p.close();
    p
}

/// `blobPoints`: a seeded, wobbling ring of points (the organic mass a `shadedBlob` is built on).
pub fn blob_points(cx: f64, cy: f64, rx: f64, ry: f64, seed: u32, wobble: f64, n: usize, t: f64) -> Vec<P> {
    let mut r = Rng::new(seed);
    let ph: Vec<f64> = (0..n).map(|_| r.next() * TAU).collect();
    let am: Vec<f64> = (0..n).map(|_| (r.next() - 0.5) * 2.0 * wobble).collect();
    (0..n).map(|i| {
        let a = (i as f64 / n as f64) * TAU;
        let k = 1.0 + am[i] + 0.012 * (t * 1.7 + ph[i]).sin();
        [cx + a.cos() * rx * k, cy + a.sin() * ry * k]
    }).collect()
}

/// `smoothPath`: quadratics through the midpoints of a closed ring.
pub fn smooth_path(pts: &[P], close: bool) -> Path {
    let n = pts.len();
    let mut p = Path::new();
    if n == 0 { return p; }
    let mid = |i: usize| -> P { [(pts[i % n][0] + pts[(i + 1) % n][0]) / 2.0, (pts[i % n][1] + pts[(i + 1) % n][1]) / 2.0] };
    if !close {
        p.move_to(pts[0][0] as f32, pts[0][1] as f32);
        for i in 1..n - 1 {
            let m = [(pts[i][0] + pts[i + 1][0]) / 2.0, (pts[i][1] + pts[i + 1][1]) / 2.0];
            p.quad_to(pts[i][0] as f32, pts[i][1] as f32, m[0] as f32, m[1] as f32);
        }
        p.line_to(pts[n - 1][0] as f32, pts[n - 1][1] as f32);
        return p;
    }
    let m0 = mid(n - 1);
    p.move_to(m0[0] as f32, m0[1] as f32);
    for i in 0..n {
        let m = mid(i);
        p.quad_to(pts[i][0] as f32, pts[i][1] as f32, m[0] as f32, m[1] as f32);
    }
    p.close();
    p
}

// ---------------------------------------------------------------- subjects
/// A lit sphere: highlight upper-left, terminator, rim. The atom/droplet/head/yolk primitive.
pub fn shaded_sphere(c: &mut Canvas, x: f64, y: f64, r: f64, p: Palette, al: f64, spec: f64) {
    let body = circle(x, y, r);
    let stops = [
        (0.0, alpha(rgba(p.hi, 1.0), al)),
        (0.42, alpha(rgba(p.mid, 1.0), al)),
        (1.0, alpha(rgba(p.lo, 1.0), al)),
    ];
    fill_radial2(c, &body, None, [x - r * 0.38, y - r * 0.42], r * 0.08, [x + r * 0.15, y + r * 0.2], r * 1.25, &stops);
    if let Some(rim) = p.rim {
        c.stroke(&body, (r * 0.03).max(1.0) as f32, &Paint::solid(alpha(rgba(rim, 0.55), al)));
    }
    if spec > 0.0 {
        let hx = x - r * 0.4;
        let hy = y - r * 0.45;
        let hs = [(0.0, alpha(rgba("#ffffff", spec), al)), (1.0, alpha(rgba("#ffffff", 0.0), al))];
        c.fill(&ellipse(hx, hy, r * 0.42, r * 0.3, -0.6), &paint_radial([hx, hy], 0.0, r * 0.42, hs.to_vec()));
    }
}

/// A shaded organic mass (grease, egg white, a patina patch) with texture and a lit edge.
pub fn shaded_blob(c: &mut Canvas, pts: &[P], p: Palette, seed: u32, texture: usize, al: f64, edge: Option<&str>) {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for q in pts { x0 = x0.min(q[0]); x1 = x1.max(q[0]); y0 = y0.min(q[1]); y1 = y1.max(q[1]); }
    let shape = smooth_path(pts, true);
    let stops = [
        (0.0, alpha(rgba(p.hi, 1.0), al)),
        (0.5, alpha(rgba(p.mid, 1.0), al)),
        (1.0, alpha(rgba(p.lo, 1.0), al)),
    ];
    let c0 = [x0 + (x1 - x0) * 0.36, y0 + (y1 - y0) * 0.3];
    let c1 = [(x0 + x1) / 2.0, (y0 + y1) / 2.0];
    let rr = (x1 - x0).max(y1 - y0) * 0.72;
    fill_radial2(c, &shape, Some(&shape), c0, 10.0, c1, rr, &stops);
    if texture > 0 {
        // the speckle is clipped to the blob, like the engine's `c.clip()`
        c.clip_path(&shape);
        speckle(c, seed, x0, y0, x1 - x0, y1 - y0, &[p.hi, p.lo, p.mid], texture, 9.0, 0.42 * al);
        c.pop_mask();
    }
    let edge_col = edge.map(|e| rgba(e, 0.7)).unwrap_or_else(|| rgba(p.rim.unwrap_or(p.lo), 0.7));
    c.stroke(&shape, 3.0, &Paint::solid(alpha(edge_col, al)));
}

/// A material state SPREADING over a subject: seeded blotches in a fixed order as progress goes
/// 0..1, clipped to the subject, then a full wash so the finished state is unmistakable in pixels.
pub fn material_spread(c: &mut Canvas, subject: &Path, area: [f64; 4], progress: f64, p: Palette, seed: u32, blotches: usize, wash_at: f64) {
    let q = clamp01(progress);
    if q <= 0.0 { return; }
    let [x, y, w, h] = area;
    let mut r = Rng::new(seed);
    let spots: Vec<(f64, f64, f64, f64, f64)> = (0..blotches).map(|_| {
        let sx = x + r.next() * w;
        let sy = y + r.next() * h;
        let sr = 14.0 + r.next() * w.max(h) * 0.09;
        let at = r.next();
        let a = r.next() * TAU;
        (sx, sy, sr, at, a)
    }).collect();
    c.clip_path(subject);
    let wash = seg_raw(q, wash_at, 1.0);
    if wash > 0.0 {
        let stops = [
            (0.0, alpha(rgba(p.hi, 1.0), wash)),
            (0.45, alpha(rgba(p.mid, 1.0), wash)),
            (1.0, alpha(rgba(p.lo, 1.0), wash)),
        ];
        let rect = Path::rect(x as f32, y as f32, w as f32, h as f32);
        c.fill(&rect, &paint_linear([x, y], [x + w, y + h], stops.to_vec()));
    }
    for (sx, sy, sr, at, a) in spots {
        let k = seg_raw(q, at * 0.82, at * 0.82 + 0.18);
        if k <= 0.0 { continue; }
        let rr = sr * (0.4 + 0.6 * k);
        let stops = [
            (0.0, rgba(p.mid, 0.95)),
            (0.7, rgba(p.lo, 0.8)),
            (1.0, rgba(p.lo, 0.0)),
        ];
        c.fill(&ellipse(sx, sy, rr, rr * 0.75, a), &paint_radial([sx, sy], 0.0, rr, stops.to_vec()));
    }
    if q > 0.35 {
        speckle(c, seed + 5, x, y, w, h, &[p.hi, p.lo], (320.0 * q).round() as usize, 6.0, 0.5);
    }
    c.pop_mask();
}

pub struct LayerSpec { pub h: f64, pub p: Palette, pub texture: usize, pub seed: u32, pub grow: f64 }

/// Cross-section: stacked material layers, each with its own texture and a `grow` 0..1 on its height.
pub fn cross_section(c: &mut Canvas, x: f64, y_bottom: f64, w: f64, layers: &[LayerSpec]) -> f64 {
    let mut y = y_bottom;
    let mut placed: Vec<(usize, f64, f64)> = Vec::new();
    for (i, l) in layers.iter().enumerate() {
        let h = l.h * clamp01(l.grow);
        y -= h;
        placed.push((i, y, h));
    }
    let frame = Path::rect(x as f32, y as f32, w as f32, (y_bottom - y) as f32);
    c.shadow_of(&frame, 0.0, 14.0, 34.0, [0.0, 0.0, 0.0, 0.5]);
    c.fill(&frame, &Paint::solid(rgba("#101820", 1.0)));
    for (i, ly, h) in placed {
        if h < 2.0 { continue; }
        let l = &layers[i];
        let band = Path::rect(x as f32, ly as f32, w as f32, h as f32);
        let stops = [
            (0.0, rgba(l.p.hi, 1.0)),
            (0.35, rgba(l.p.mid, 1.0)),
            (1.0, rgba(l.p.lo, 1.0)),
        ];
        c.fill(&band, &paint_linear([x, ly], [x, ly + h], stops.to_vec()));
        c.clip_path(&band);
        speckle(c, l.seed, x, ly, w, h, &[l.p.hi, l.p.lo, l.p.mid], l.texture, 7.0, 0.5);
        c.pop_mask();
        c.fill(&Path::rect(x as f32, ly as f32, w as f32, 2.0), &Paint::solid(rgba("#ffffff", 0.35)));
        // a layer's label is a pill: the box and its accent border are the kit's, the glyphs are the
        // text crate's (see the manifest note on text).
    }
    let outline = Path::rect(x as f32, y as f32, w as f32, (y_bottom - y) as f32);
    c.stroke(&outline, 4.0, &Paint::solid(rgba("#000000", 0.65)));
    y
}

// ---------------------------------------------------------------- ambient motion
/// Drifting bubbles: always moving, so a held ending is never a dead frame.
pub fn bubbles(c: &mut Canvas, t: f64, seed: u32, w: f64, h: f64, n: usize, color: &str) {
    let mut r = Rng::new(seed);
    for _ in 0..n {
        let bx = r.next() * w;
        let by = r.next() * h;
        let br = 4.0 + r.next() * 26.0;
        let sp = 12.0 + r.next() * 30.0;
        let ph = r.next() * TAU;
        let y = ((by - t * sp) % (h + 80.0) + h + 80.0) % (h + 80.0) - 40.0;
        let x = bx + (t * 0.7 + ph).sin() * 14.0;
        c.stroke(&circle(x, y, br), 2.0, &Paint::solid(rgba(color, 0.35)));
        c.fill(&circle(x - br * 0.35, y - br * 0.4, (br * 0.14).max(1.5)), &Paint::solid(rgba(color, 0.5)));
    }
}

/// The ambient drift every material film carries: motes in the light, slow, seeded, always moving.
pub fn motes(c: &mut Canvas, t: f64, w: f64, h: f64, accent: &str, n: usize) {
    let mut r = Rng::new(9173);
    for _ in 0..n {
        let x0 = r.next() * w;
        let y0 = r.next() * h;
        let rad = 2.0 + r.next() * 5.0;
        let sp = 6.0 + r.next() * 16.0;
        let ph = r.next() * TAU;
        let warm = r.next() > 0.55;
        let y = ((y0 - t * sp) % (h + 60.0) + h + 60.0) % (h + 60.0) - 30.0;
        let x = x0 + (t * 0.31 + ph).sin() * 26.0;
        let col = if warm { rgba(accent, 0.10 + 0.05 * (t * 1.7 + ph).sin()) } else { rgba("#d6e8ff", 0.08 + 0.05 * (t * 1.3 + ph).sin()) };
        c.fill(&circle(x, y, rad), &Paint::solid(col));
    }
}

/// The fizz field: faint rising rims, so no half-second of a material film is dead air.
pub fn fizz(c: &mut Canvas, t: f64, w: f64, h: f64, accent: &str, n: usize) {
    let mut r = Rng::new(4471);
    for _ in 0..n {
        let x0 = r.next() * w;
        let y0 = r.next() * h;
        let rad = 22.0 + r.next() * 20.0;
        let sp = 280.0 + r.next() * 160.0;
        let ph = r.next() * TAU;
        let y = h + 60.0 - ((y0 + t * sp) % (h + 120.0));
        let x = x0 + (t * 0.7 + ph).sin() * 22.0;
        let a = 0.05 + 0.04 * (t * 1.3 + ph).sin();
        c.stroke(&circle(x, y, rad), 3.0, &Paint::solid(rgba(accent, a)));
        c.fill(&circle(x - rad * 0.32, y - rad * 0.32, rad * 0.26), &Paint::solid(rgba(accent, a * 0.4)));
    }
}

// ---------------------------------------------------------------- molecules
/// A water molecule: one oxygen, two hydrogens, no invented geometry.
pub fn water_molecule(c: &mut Canvas, x: f64, y: f64, s: f64, a: f64) {
    let o = Palette { hi: "#cfe6ff", mid: "#2f6fe0", lo: "#123a86", rim: None };
    for d in [-0.9f64, 0.9] {
        let hx = x + (a + d).cos() * s * 1.05;
        let hy = y + (a + d).sin() * s * 1.05;
        let mut line = Path::new();
        line.move_to(x as f32, y as f32);
        line.line_to(hx as f32, hy as f32);
        c.stroke(&line, (s * 0.22) as f32, &Paint::solid(rgba("#c8e6ff", 0.7)));
        shaded_sphere(c, hx, hy, s * 0.52, Palette { hi: "#ffffff", mid: "#dbe9f5", lo: "#8fa9c4", rim: None }, 1.0, 0.85);
    }
    shaded_sphere(c, x, y, s, o, 1.0, 0.85);
}

/// One surfactant: big water-loving head, zigzag tail along `angle`. No bond to anything else.
pub fn surfactant(c: &mut Canvas, hx: f64, hy: f64, angle: f64, s: f64, t: f64, head: Option<Palette>, tail: Option<&str>) -> P {
    let segs = 5;
    let step = s * 0.62;
    let mut x = hx + angle.cos() * s * 0.8;
    let mut y = hy + angle.sin() * s * 0.8;
    let mut pts: Vec<P> = vec![[x, y]];
    for i in 0..segs {
        let a = angle + if i % 2 == 1 { -0.72 } else { 0.72 } + (t * 2.2 + i as f64).sin() * 0.05;
        x += a.cos() * step;
        y += a.sin() * step;
        pts.push([x, y]);
    }
    let mut path = Path::new();
    for (i, q) in pts.iter().enumerate() {
        if i == 0 { path.move_to(q[0] as f32, q[1] as f32) } else { path.line_to(q[0] as f32, q[1] as f32) }
    }
    c.stroke(&path, (s * 0.3) as f32, &Paint::solid(rgba("#7a3c02", 1.0)));
    c.stroke(&path, (s * 0.2) as f32, &Paint::solid(rgba(tail.unwrap_or("#f07d12"), 1.0)));
    for q in &pts { shaded_sphere(c, q[0], q[1], s * 0.15, GREASE, 1.0, 0.4); }
    shaded_sphere(c, hx, hy, s, head.unwrap_or(WATER_HEAD), 1.0, 0.85);
    pts[pts.len() - 1]
}

/// A coated droplet: grease visible inside, tails buried in it, heads facing the water.
pub fn micelle(c: &mut Canvas, cx: f64, cy: f64, r: f64, t: f64, n: usize, coat: f64, seed: u32) {
    let coat = clamp01(coat);
    let pts = blob_points(cx, cy, r * 0.72, r * 0.72, seed, 0.03, 20, t);
    shaded_blob(c, &pts, GREASE, 43, 160, 1.0, None);
    for i in 0..n {
        let k = seg_raw(coat, (i as f64 / n as f64) * 0.7, (i as f64 / n as f64) * 0.7 + 0.3);
        if k <= 0.0 { continue; }
        let a = (i as f64 / n as f64) * TAU + (t * 0.6 + i as f64).sin() * 0.03;
        let d = lerp(r * 1.55, r, k);
        surfactant(c, cx + a.cos() * d, cy + a.sin() * d, a + std::f64::consts::PI, r * 0.16, t + i as f64, None, None);
    }
}

/// A folded protein: a coloured tangled bundle. `open` 0..1 unfolds it into a wavy chain.
pub fn protein(c: &mut Canvas, cx: f64, cy: f64, r: f64, color: &str, open: f64, seed: u32, t: f64) -> Vec<P> {
    let mut rng = Rng::new(seed);
    let n = 26;
    let mut folded: Vec<P> = Vec::new();
    let mut chain: Vec<P> = Vec::new();
    let mut a = rng.next() * TAU;
    for i in 0..n {
        a += 1.15 + rng.next() * 0.9;
        let rr = r * (0.25 + 0.7 * (i as f64 * 1.7 + seed as f64).sin().abs());
        folded.push([cx + a.cos() * rr, cy + a.sin() * rr * 0.85]);
        let u = i as f64 / (n - 1) as f64;
        chain.push([cx + (u - 0.5) * r * 3.4, cy + (u * 9.0 + seed as f64 + t * 0.8).sin() * r * 0.55]);
    }
    let o = ss(open);
    let pts: Vec<P> = folded.iter().zip(chain.iter()).map(|(p, q)| [lerp(p[0], q[0], o), lerp(p[1], q[1], o)]).collect();
    let shadow: Vec<P> = pts.iter().map(|p| [p[0], p[1] + 5.0]).collect();
    c.stroke(&smooth_path(&shadow, false), (r * 0.2) as f32, &Paint::solid(rgba("#000000", 0.45)));
    c.stroke(&smooth_path(&pts, false), (r * 0.16) as f32, &Paint::solid(rgba(color, 1.0)));
    let hi: Vec<P> = pts.iter().map(|p| [p[0] - 3.0, p[1] - 4.0]).collect();
    c.stroke(&smooth_path(&hi, false), (r * 0.05) as f32, &Paint::solid(rgba("#ffffff", 0.55)));
    if open > 0.35 {
        for (i, q) in pts.iter().enumerate() {
            if i % 4 == 1 {
                shaded_sphere(c, q[0], q[1], r * 0.13, Palette { hi: "#ffd0a8", mid: "#f05a1a", lo: "#9a2c05", rim: None }, 1.0, 0.5);
            }
        }
    }
    pts
}

/// Tangled network of unfolded chains with sticky nodes and trapped water.
pub fn protein_network(c: &mut Canvas, area: [f64; 4], t: f64, chains: usize, seed: u32, grow: f64) {
    let [x, y, w, h] = area;
    let colors = ["#2ec4b6", "#9b7ede", "#f2b134", "#5b9cf5", "#63d68a", "#ef7fb0"];
    let mut r = Rng::new(seed);
    let grow = clamp01(grow);
    let mut nodes: Vec<P> = Vec::new();
    for i in 0..chains {
        let cx = x + (0.18 + 0.64 * r.next()) * w;
        let cy = y + ((i as f64 + 0.5) / chains as f64) * h;
        let rr = w.min(h) * 0.085;
        let pts = protein(c, cx, cy + (t + i as f64).sin() * 6.0, rr, colors[i % colors.len()], seg_raw(grow, i as f64 / chains as f64 * 0.4, i as f64 / chains as f64 * 0.4 + 0.6), 100 + i as u32 * 17, t);
        nodes.push(pts[6]);
        nodes.push(pts[13]);
        nodes.push(pts[20]);
    }
    let mut links = Path::new();
    let mut i = 0;
    while i + 3 < nodes.len() {
        links.move_to(nodes[i][0] as f32, nodes[i][1] as f32);
        links.line_to(nodes[i + 3][0] as f32, nodes[i + 3][1] as f32);
        i += 2;
    }
    c.stroke(&links, 5.0, &Paint::solid(rgba("#ffaa5a", 0.75)));
    for q in &nodes {
        shaded_sphere(c, q[0], q[1], 13.0, Palette { hi: "#ffd0a8", mid: "#f05a1a", lo: "#9a2c05", rim: None }, 1.0, 0.5);
    }
    let mut r2 = Rng::new(55);
    for i in 0..34 {
        let px = x + r2.next() * w;
        let py = y + r2.next() * h + (t * 1.3 + i as f64).sin() * 5.0;
        let pr = 9.0 + r2.next() * 17.0;
        shaded_sphere(c, px, py, pr, WATER_HEAD, 0.85, 0.85);
    }
}

// ---------------------------------------------------------------- light
/// Straight rays through a clear medium: a wide soft stroke, a bright core, an arrow head, and a
/// travelling glow along the ray.
pub fn light_rays(c: &mut Canvas, pts: &[(f64, f64, f64, f64)], t: f64, color: &str, al: f64) {
    for (i, (x0, y0, x1, y1)) in pts.iter().enumerate() {
        let mut line = Path::new();
        line.move_to(*x0 as f32, *y0 as f32);
        line.line_to(*x1 as f32, *y1 as f32);
        c.stroke(&line, 11.0, &Paint::solid(rgba(color, 0.22 * al)));
        c.stroke(&line, 3.5, &Paint::solid(rgba(color, al)));
        let a = (y1 - y0).atan2(x1 - x0);
        let mut head = Path::new();
        head.move_to(*x1 as f32, *y1 as f32);
        head.line_to((x1 - (a - 0.42).cos() * 26.0) as f32, (y1 - (a - 0.42).sin() * 26.0) as f32);
        head.line_to((x1 - (a + 0.42).cos() * 26.0) as f32, (y1 - (a + 0.42).sin() * 26.0) as f32);
        head.close();
        c.fill(&head, &Paint::solid(rgba(color, al)));
        let u = (t * 0.55 + i as f64 * 0.23) % 1.0;
        glow(c, lerp(*x0, *x1, u), lerp(*y0, *y1, u), 26.0, color, 0.8 * al);
    }
}

/// Rays scattered off a surface: the incoming shaft, six scattered rays per hit, and a glow at each.
pub fn scatter_rays(c: &mut Canvas, hits: &[P], t: f64, len: f64, color: &str, al: f64) {
    let mut rays: Vec<(f64, f64, f64, f64)> = Vec::new();
    for (i, h) in hits.iter().enumerate() {
        let (x, y) = (h[0], h[1]);
        rays.push((x - 260.0, y - 620.0, x, y));
        for k in 0..6 {
            let a = -std::f64::consts::PI * (0.08 + 0.16 * k as f64) + (i as f64 * 7.0 + k as f64).sin() * 0.08;
            let l = len * (0.55 + 0.45 * (k as f64 * 2.3 + i as f64).sin().abs());
            rays.push((x, y, x + a.cos() * l, y + a.sin() * l));
        }
        glow(c, x, y, 70.0, color, 0.65);
    }
    light_rays(c, &rays, t, color, al);
}

/// Heat wisps / steam: `on` 0..1, drawn only when the narration has reached the heat.
pub fn wisps(c: &mut Canvas, x: f64, y: f64, w: f64, h: f64, t: f64, on: f64, color: &str, n: usize) {
    if on <= 0.0 { return; }
    for i in 0..n {
        let bx = x + (i as f64 / (n.max(2) - 1) as f64) * w;
        let mut p = Path::new();
        for k in 0..=20 {
            let u = k as f64 / 20.0;
            let px = bx + (u * 7.0 + t * 3.0 + i as f64 * 1.7).sin() * 20.0;
            let py = y - u * h * on;
            if k == 0 { p.move_to(px as f32, py as f32) } else { p.line_to(px as f32, py as f32) }
        }
        c.stroke(&p, 6.0, &Paint::solid(rgba(color, 0.55 * on)));
    }
}

// ---------------------------------------------------------------- the plate
/// The composition the port is measured on. Every number is the one in
/// `harness/material/materialPlate.ts`; the two must be changed together.
pub fn plate_draw(c: &mut Canvas, t: f64) {
    let (w, h) = (PW as f64, PH as f64);
    // ground
    gradient_scene(c, w, h, &[(0.0, "#0a1a33"), (0.52, "#123a52"), (1.0, "#07111f")], 0.34);
    glow(c, 700.0, 330.0, 520.0, "#7fe3d0", 0.26);
    bubbles(c, t, 9173, w, h, 34, "#bfe9ff");

    // 1. the lit sphere, with its shadow
    soft_shadow(c, 280.0, 690.0, 230.0, 40.0, 0.42);
    shaded_sphere(c, 280.0, 470.0, 185.0, COPPER, 1.0, 0.85);

    // 2. the shaded organic mass, textured
    let blob = blob_points(760.0, 450.0, 175.0, 140.0, 41, 0.07, 18, t);
    shaded_blob(c, &blob, GREASE, 43, 170, 1.0, None);

    // 3. a copper plate with patina spreading over it
    let slab = [90.0, 720.0, 380.0, 280.0];
    let slab_path = Path::rrect(90.0, 720.0, 380.0, 280.0, 44.0);
    c.clip_path(&slab_path);
    let cg = [
        (0.0, rgba("#e4a56a", 1.0)),
        (0.42, rgba(COPPER.mid, 1.0)),
        (1.0, rgba("#8a4a24", 1.0)),
    ];
    c.fill(&Path::rect(90.0, 720.0, 380.0, 280.0), &paint_linear([90.0, 720.0], [470.0, 1000.0], cg.to_vec()));
    speckle(c, 11, 90.0, 720.0, 380.0, 280.0, &[COPPER.hi, COPPER.lo, COPPER.mid], 320, 7.0, 0.4);
    c.pop_mask();
    material_spread(c, &slab_path, slab, seg(t, 0.0, 1.5), PATINA, 71, 170, 0.72);
    c.stroke(&slab_path, 3.0, &Paint::solid(rgba("#0b3a30", 0.7)));

    // 4. the protein network
    protein_network(c, [540.0, 700.0, 480.0, 300.0], t, 5, 97, seg(t, 0.1, 1.2));

    // 5. the cross-section
    cross_section(c, 96.0, 1780.0, 888.0, &[
        LayerSpec { h: 300.0, p: COPPER, texture: 340, seed: 7, grow: 1.0 },
        LayerSpec { h: 90.0, p: OXIDE, texture: 340, seed: 19, grow: seg(t, 0.15, 1.1) },
        LayerSpec { h: 110.0, p: PATINA, texture: 380, seed: 29, grow: seg(t, 0.25, 1.45) },
    ]);

    // 6. the micelle
    micelle(c, 800.0, 1080.0, 145.0, t, 18, seg(t, 0.2, 1.4), 41);

    // 7. molecules
    water_molecule(c, 200.0, 1100.0, 30.0, 0.5);
    water_molecule(c, 330.0, 1180.0, 24.0, 2.1);
    surfactant(c, 600.0, 1200.0, -0.6, 30.0, t, None, None);

    // 8. light
    light_rays(c, &[(60.0, -40.0, 940.0, 780.0), (980.0, -20.0, 700.0, 620.0)], t, "#ffd166", 0.9);
    scatter_rays(c, &[[600.0, 1150.0], [880.0, 900.0]], t, 300.0, "#ffd166", 0.92);
    wisps(c, 600.0, 1010.0, 240.0, 180.0, t, 1.0, "#ffb35c", 5);

    // 9. the ambient layers
    motes(c, t, w, h, "#ffd166", 18);
    fizz(c, t, w, h, "#ffffff", 40);
}

/// The probe overlay: a magenta frame and the seven palettes as hi/mid/lo swatches, so a probe plate
/// reports the palette it actually drew with. Identical in the TypeScript probe.
fn probe_overlay(c: &mut Canvas) {
    let (w, h) = (PW as f64, PH as f64);
    c.stroke(&Path::rect(6.0, 6.0, (w - 12.0) as f32, (h - 12.0) as f32), 12.0, &Paint::solid(rgba("#ff00ff", 1.0)));
    let names = ["copper", "oxide", "patina", "grease", "waterHead", "yolk", "steel"];
    let bw = 96.0;
    let x0 = (w - bw * names.len() as f64) / 2.0;
    for (i, n) in names.iter().enumerate() {
        let p = material(n);
        let x = x0 + i as f64 * bw;
        for (j, col) in [p.hi, p.mid, p.lo].iter().enumerate() {
            let y = 1820.0 + j as f64 * 26.0;
            c.fill(&Path::rect((x + 2.0) as f32, y as f32, (bw - 4.0) as f32, 24.0), &Paint::solid(rgba(col, 1.0)));
        }
    }
}

fn resample(src: &[u8], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<u8> {
    let mut out = vec![0u8; dw * dh * 3];
    for y in 0..dh {
        let sy = (y as f64 + 0.5) * sh as f64 / dh as f64 - 0.5;
        let y0 = sy.floor().max(0.0) as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let fy = (sy - y0 as f64).clamp(0.0, 1.0);
        for x in 0..dw {
            let sx = (x as f64 + 0.5) * sw as f64 / dw as f64 - 0.5;
            let x0 = sx.floor().max(0.0) as usize;
            let x1 = (x0 + 1).min(sw - 1);
            let fx = (sx - x0 as f64).clamp(0.0, 1.0);
            for ch in 0..3 {
                let p = |xx: usize, yy: usize| src[(yy * sw + xx) * 3 + ch] as f64;
                let top = p(x0, y0) + (p(x1, y0) - p(x0, y0)) * fx;
                let bot = p(x0, y1) + (p(x1, y1) - p(x0, y1)) * fx;
                out[(y * dw + x) * 3 + ch] = (top + (bot - top) * fy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}

/// The driver plate: one RGB frame at `t` seconds, 1080x1920 authored, resampled if asked otherwise.
pub fn plate(w: usize, h: usize, t: f32, probe: bool) -> Vec<u8> {
    let mut c = Canvas::new(PW, PH);
    plate_draw(&mut c, t as f64);
    if probe { probe_overlay(&mut c); }
    let mut rgb = vec![0u8; PW * PH * 3];
    for v in rgb.iter_mut() { *v = 255; }
    c.compose_into(&mut rgb);
    if (w, h) == (PW, PH) { rgb } else { resample(&rgb, PW, PH, w, h) }
}

pub fn plates() -> usize { 1 }

pub fn manifest() -> &'static [(&'static str, &'static str)] {
    &[
        ("kit", "material: shaded, large-subject science films where a material changes state"),
        ("source", "art-engine 0.18.0 src/canvas-core/episode-kit.material.ts (599 lines)"),
        ("reference", "harness/material/engine-reference.png, rendered by the 0.18.0 TypeScript kit at t=0.5s probe=false 1080x1920"),
        ("plate", "gradient_scene, glow, soft_shadow, bubbles, shaded_sphere, shaded_blob+blob_points, material_spread, protein_network, cross_section, micelle, water_molecule, surfactant, light_rays, scatter_rays, wisps, motes, fizz"),
        ("gradientScene", "vertical gradient plus the kit's two-centre radial vignette"),
        ("shadedSphere", "two-centre radial body, rim stroke, off-centre specular ellipse"),
        ("shadedBlob", "two-centre radial inside the blob's own clip, seeded speckle, lit edge"),
        ("materialSpread", "seeded blotches in a fixed order clipped to the subject, then a wash"),
        ("crossSection", "stacked layers, each grown by 0..1, textured, blurred drop shadow"),
        ("micelle", "grease blob inside, surfactant heads out, tails buried, coat 0..1"),
        ("protein", "folded bundle unfolding to a wavy chain by `open` 0..1"),
        ("proteinNetwork", "chains, sticky nodes, trapped water"),
        ("text", "NOT in the plate: headline, label pills and captions are the text crate's job; the kit draws a pill's box and border only"),
        ("canon", "t = 0.5 s, probe = false, 1080x1920; deterministic - the same call twice gives the same bytes"),
    ]
}

// ---------------------------------------------------------------- type
// The kit's own type: `headline`, `labelPill` and `drawCaptions`. The face is IBM Plex Sans Bold -
// typefaces.ts line 17 `SANS = "IBMPlexSansBold"` - and the crate's `plex-sans-bold.glyphs` was
// baked from the same TTF, so the advances are the engine's advances, not a lookalike.
pub const SAFE: [f64; 4] = [72.0, 928.0, 272.0, 1440.0]; // x0, x1, y0, y1 in a 1080x1920 frame
/// The phone's safe band, scaled from the kit's 1080x1920 declaration.
pub fn safe_of(w: f64, h: f64) -> [f64; 4] {
    let k = h / 1920.0;
    [SAFE[0] * (w / 1080.0), SAFE[1] * (w / 1080.0), SAFE[2] * k, SAFE[3] * k]
}
pub const CAPTION_MARGIN: f64 = 72.0;
/// Skia's `textBaseline = "middle"`: half the hhea ascent-plus-descent above the baseline. IBM Plex
/// Sans Bold declares 1025 / -275 on a 1000 upem, so the ink box's middle is 0.375 em above the
/// baseline - but MEASURED against the engine at 118 px, the port's middle sits at 0.28 em
/// (the 0.375 put the year 12 px low on f117). 0.28 is the number that matches the reference.
pub const MIDDLE_EM: f64 = 0.28;

pub fn measure(size: f64, s: &str) -> f64 { crate::canvas::text_width(Face::SansBold, size as f32, s) as f64 }

pub fn wrap_text(size: f64, text: &str, max_w: f64) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split(' ') {
        let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if measure(size, &cand) <= max_w || cur.is_empty() { cur = cand; } else { lines.push(std::mem::take(&mut cur)); cur = word.to_string(); }
    }
    if !cur.is_empty() { lines.push(cur); }
    lines
}

fn text_middle(c: &mut Canvas, size: f64, cx: f64, cy: f64, s: &str, col: Rgba) {
    let w = measure(size, s);
    c.text(Face::SansBold, size as f32, (cx - w / 2.0) as f32, (cy + size * MIDDLE_EM) as f32, s, &Paint::solid(col));
}

pub type Rect = [f64; 4]; // x, y, w, h

#[derive(Clone, Copy, Default)]
pub struct HeadOpts { pub y: f64, pub color: Option<&'static str>, pub accent: Option<&'static str>, pub size: f64, pub alpha: f64, pub sub: Option<&'static str> }

/// The kit's `headline`: shrink to the band, wrap to the band, clamp the whole BLOCK inside it,
/// then a shadow line, the line, an accent bar and an optional sub plate.
pub fn headline(c: &mut Canvas, w: f64, h: f64, text: &str, o: HeadOpts, reserved: &mut Vec<Rect>) {
    let al = if o.alpha == 0.0 { 1.0 } else { o.alpha };
    if al <= 0.01 { return; }
    let band = safe_of(w, h);
    let cx = (band[0] + band[1]) / 2.0;
    let max_w = band[1] - band[0];
    let mut size = if o.size == 0.0 { 78.0 } else { o.size };
    while measure(size, text) > max_w && size > 40.0 { size -= 4.0; }
    let lines = if measure(size, text) > max_w { wrap_text(size, text, max_w) } else { vec![text.to_string()] };
    let block_h = lines.len() as f64 * size * 1.08 + if o.sub.is_some() { 52.0 } else { 0.0 };
    let y = (if o.y == 0.0 { 332.0 } else { o.y }).max(band[2] + size * 0.62 + 8.0).min((band[3] - block_h + size * 0.5).max(band[2]));
    let col = alpha(rgba(o.color.unwrap_or("#ffffff"), 1.0), al);
    for (i, l) in lines.iter().enumerate() {
        let ly = y + i as f64 * size * 1.08;
        let lw = measure(size, l);
        reserved.push([cx - lw / 2.0, ly - size * 0.62, lw, size * 1.1]);
        text_middle(c, size, cx, ly + 5.0, l, rgba("#000000", 0.55 * al));
        text_middle(c, size, cx, ly, l, col);
    }
    let uy = y + (lines.len() as f64 - 0.5) * size * 1.08 + size * 0.42;
    c.fill(&Path::rrect((cx - 90.0) as f32, uy as f32, 180.0, 10.0, 5.0), &Paint::solid(alpha(rgba(o.accent.unwrap_or("#ffd166"), 1.0), al)));
    if let Some(sub) = o.sub {
        let sub_lines = wrap_text(36.0, sub, max_w - 32.0);
        let width = sub_lines.iter().map(|l| measure(36.0, l)).fold(0.0f64, f64::max) + 32.0;
        let plate = [cx - width / 2.0, uy + 31.0, width, 44.0 + (sub_lines.len() as f64 - 1.0) * 40.0];
        reserved.push(plate);
        c.fill(&Path::rrect(plate[0] as f32, plate[1] as f32, plate[2] as f32, plate[3] as f32, 12.0), &Paint::solid(rgba("#07111f", 1.0)));
        for (i, l) in sub_lines.iter().enumerate() {
            text_middle(c, 36.0, cx, uy + 52.0 + i as f64 * 40.0 - 36.0 * MIDDLE_EM, l, rgba("#ffffff", 1.0));
        }
    }
}

pub fn caption_box(w: f64, h: f64, lines: usize) -> Rect {
    let band = safe_of(w, h);
    let bh = lines as f64 * 78.0 + 26.0;
    [band[0], band[3] - bh, band[1] - band[0], bh]
}

/// The kit's `drawCaptions`: word-timed chunks, wrapped to the caption box, the box ending at the
/// top of the phone's chrome, an accent bar down its left edge.
pub fn draw_captions(c: &mut Canvas, w: f64, h: f64, t: f64, chunks: &[(f64, f64, &str)], accent: &str, reserved: &mut Vec<Rect>) {
    if chunks.is_empty() { return; }
    let cur = chunks.iter().find(|(a, b, _)| t >= *a && t < *b).unwrap_or_else(|| if t < chunks[0].0 { &chunks[0] } else { &chunks[chunks.len() - 1] });
    let band = safe_of(w, h);
    let max_w = band[1] - band[0] - 64.0;
    let mut size = 47.0;
    let mut lines = wrap_text(size, cur.2, max_w);
    if lines.len() > 2 { size = 42.0; lines = wrap_text(size, cur.2, max_w); }
    let b = caption_box(w, h, lines.len());
    reserved.push([b[0], b[1] - 24.0, b[2], b[3] + 24.0]);
    c.fill(&Path::rrect(b[0] as f32, b[1] as f32, b[2] as f32, b[3] as f32, 34.0), &Paint::solid(rgba("#07111f", 0.9)));
    c.fill(&Path::rrect(b[0] as f32, b[1] as f32, 16.0, b[3] as f32, 8.0), &Paint::solid(rgba(accent, 1.0)));
    let cx = b[0] + b[2] / 2.0;
    let n = lines.len() as f64;
    for (i, l) in lines.iter().enumerate() {
        let ly = b[1] + b[3] / 2.0 + (i as f64 - (n - 1.0) / 2.0) * 78.0;
        text_middle(c, size, cx, ly, l, rgba("#ffffff", 1.0));
    }
}

#[derive(Clone, Copy, Default)]
pub struct PillOpts { pub left: bool, pub accent: Option<&'static str>, pub size: f64, pub alpha: f64 }

/// The kit's pill slot search: keep the requested horizontal anchor, find the nearest clear vertical
/// slot inside the safe band that does not collide with the text already placed.
fn pill_slot(r: Rect, band: [f64; 4], reserved: &[Rect], gap: f64) -> Option<Rect> {
    let lo = band[2] + 2.0;
    let hi = band[3] - r[3] - 2.0;
    if lo > hi || r[2] + 4.0 > band[1] - band[0] { return None; }
    let x = clamp(r[0], band[0] + 2.0, band[1] - r[2] - 2.0);
    let obstacles: Vec<Rect> = reserved.iter().copied().filter(|b| x < b[0] + b[2] + gap && x + r[2] > b[0] - gap).collect();
    let mut cands: Vec<f64> = vec![clamp(r[1], lo, hi), lo, hi];
    for b in &obstacles { cands.push(b[1] - r[3] - gap); cands.push(b[1] + b[3] + gap); }
    cands.sort_by(|a, b| (a - r[1]).abs().partial_cmp(&(b - r[1]).abs()).unwrap_or(std::cmp::Ordering::Equal));
    for y in cands {
        if y < lo || y > hi { continue; }
        if obstacles.iter().all(|b| y + r[3] <= b[1] - gap + 1e-7 || y >= b[1] + b[3] + gap - 1e-7) {
            return Some([x, y, r[2], r[3]]);
        }
    }
    None
}

/// `labelPill`: measure, shrink to the band, place through the slot search, dark pill, accent border.
pub fn label_pill(c: &mut Canvas, w: f64, h: f64, x: f64, y: f64, text: &str, o: PillOpts, reserved: &mut Vec<Rect>) {
    let al = if o.alpha == 0.0 { 1.0 } else { o.alpha };
    if al <= 0.01 { return; }
    let band = safe_of(w, h);
    let mut size = if o.size == 0.0 { 34.0 } else { o.size };
    while size > 20.0 && measure(size, text) + 48.0 > band[1] - band[0] { size -= 1.0; }
    let pw = measure(size, text) + 44.0;
    let ph = size + 26.0;
    let want = [if o.left { x } else { x - pw / 2.0 }, y - ph / 2.0, pw, ph];
    let Some(b) = pill_slot(want, band, reserved, 12.0) else { return };
    reserved.push([b[0] - 1.25, b[1] - 1.25, b[2] + 2.5, b[3] + 2.5]);
    c.fill(&Path::rrect(b[0] as f32, b[1] as f32, b[2] as f32, b[3] as f32, (b[3] / 2.0) as f32), &Paint::solid(rgba("#06101c", 0.88 * al)));
    c.stroke(&Path::rrect(b[0] as f32, b[1] as f32, b[2] as f32, b[3] as f32, (b[3] / 2.0) as f32), 2.5, &Paint::solid(alpha(rgba(o.accent.unwrap_or("#ffd166"), 1.0), al)));
    text_middle(c, size, b[0] + b[2] / 2.0, b[1] + b[3] / 2.0 + 1.0, text, alpha(rgba("#ffffff", 1.0), al));
}

/// Public spellings of the two gradient paints, so a scene file does not build them by hand.
pub fn linear(from: P, to: P, stops: Vec<(f64, Rgba)>) -> Paint { paint_linear(from, to, stops) }
pub fn radial(at: P, r0: f64, r1: f64, stops: Vec<(f64, Rgba)>) -> Paint { paint_radial(at, r0, r1, stops) }

/// The kit's `fade`: a title's alpha in over `f`, out over `f * EXIT_SHARE`. With the film's motion
/// off it is the plain linear fade the released films have always used.
pub const EXIT_SHARE: f64 = 0.7;
pub fn fade(t: f64, a: f64, b: f64, f: f64) -> f64 { ((t - a) / f).min((b - t) / f).min(1.0).max(0.0) }

/// A CSS colour string as a paint colour: `#rrggbb` or `rgba(r,g,b,a)`, which is how the engine's
/// scene code writes most of its shading.
pub fn css(s: &str) -> Rgba {
    if let Some(rest) = s.strip_prefix("rgba(") {
        let body = rest.trim_end_matches(')');
        let v: Vec<f64> = body.split(',').map(|p| p.trim().parse().unwrap_or(0.0)).collect();
        if v.len() == 4 { return [v[0] as f32 / 255.0, v[1] as f32 / 255.0, v[2] as f32 / 255.0, v[3] as f32]; }
    }
    rgba(s, 1.0)
}
