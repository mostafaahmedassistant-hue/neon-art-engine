//! The cutaway style, drawn entirely on the 2D canvas layer (`src/canvas.rs`).
//!
//! The specification is the Dec 10 port's `cutaway.rs` (977 lines): the engine's
//! `episode-kit.cutaway.ts` (art-engine 0.12.6) transcribed. That file emits SVG elements; this one
//! emits the same shapes, in the same order, as canvas calls, and nothing here touches the renderer,
//! the pipelines or the frame buffer. One registration line in `main` runs it.
//!
//! What the style draws, in the order the port draws it:
//!
//! * the void: a two-stop vertical gradient, a floor gradient, a radial vignette, and 2600 grain
//!   specks at 2.5% group opacity (the kit's own seed and order);
//! * the subject: cut-away meshes built from cylinders, spheres, sectors, a gear and capsules, lit by
//!   the kit's three-light rig, projected through the kit's 34-degree camera and painted far to near,
//!   each triangle filled and stroked in its own colour at the object's alpha;
//! * the HUD, after the objects: frame corners and ticks, the camera read-out, the title panel with
//!   its progress bar, the live panel, the object-data table, the callouts, tags, chips, arrows and
//!   the punchline lines;
//! * the beats themselves, from the shipped twelve-and-a-half-second plan and from the probe plan
//!   that exercises the scenes the shipped film leaves out.
//!
//! Type is laid out the way the port lays it out, which is the way the engine's canvas does: every
//! glyph advance rounded to a whole pixel, kerning added unrounded on top from the baked pair table,
//! the run width rounded, every glyph origin and the baseline snapped to whole pixels, and
//! "middle" the em-box midpoint from the typo metrics (round(0.28 * size)). The glyph outlines are
//! the canvas's own baked Plex tables, so the shapes are the port's shapes.
//!
//! Geometry is authored in the engine's 1080x1920 space and scaled to whatever canvas it is given,
//! so the style renders at any frame size without a second set of numbers.
//!
//! Run it: `CUTE3D_CUTAWAY=1 cute3d-render out.png --frames 375` writes `out_0000.png` and on;
//! `CUTE3D_CUTAWAY=probe` renders the probe plan instead. `CUTE3D_FONTS` must point at the tree's
//! `assets/fonts`, as it must for any style that draws text through the canvas.

use crate::canvas::{text_width, Canvas, Face, FillRule, Paint, Path, Rgba};

// ---------------------------------------------------------------- the engine's frame

const W: f64 = 1080.0;
const H: f64 = 1920.0;
const CAM_Z: f64 = 4.4;
const FOV: f64 = 34.0;

type V3 = [f64; 3];
const WHITE: V3 = [1.0, 1.0, 1.0];

fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn dot(a: V3, b: V3) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn norm(a: V3) -> V3 { let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt(); let l = if l == 0.0 { 1.0 } else { l }; [a[0] / l, a[1] / l, a[2] / l] }
fn clampf(v: f64, a: f64, b: f64) -> f64 { if v < a { a } else if v > b { b } else { v } }
fn lerp(a: f64, b: f64, t: f64) -> f64 { a + (b - a) * t }
fn hex(h: &str) -> V3 {
    let p = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap() as f64 / 255.0;
    [p(1), p(3), p(5)]
}
fn rgb(c: V3) -> String {
    format!("rgb({},{},{})", (255.0 * clampf(c[0], 0.0, 1.0)).round(), (255.0 * clampf(c[1], 0.0, 1.0)).round(), (255.0 * clampf(c[2], 0.0, 1.0)).round())
}
fn mix_c(a: V3, b: V3, t: f64) -> V3 { [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)] }

// ---------------------------------------------------------------- camera
fn focal() -> f64 { H / 2.0 / (FOV * std::f64::consts::PI / 360.0).tan() }
fn px_per_unit() -> f64 { focal() / CAM_Z }
/// world in, screen out: the camera sits at +z looking back down -z
fn proj(p: V3) -> (f64, f64, f64) {
    let z = CAM_Z - p[2];
    (W / 2.0 + focal() * p[0] / z, H / 2.0 - focal() * p[1] / z, z)
}

// ---------------------------------------------------------------- light
fn key() -> V3 { norm([-0.46, 0.80, 0.40]) }
fn fill_l() -> V3 { norm([0.72, 0.16, 0.52]) }
fn rim() -> V3 { norm([0.10, 0.55, -0.85]) }
fn shade(base: V3, n: V3, flat: f64) -> V3 {
    let view: V3 = [0.0, 0.0, 1.0];
    let k = dot(n, key()).max(0.0);
    let f = dot(n, fill_l()).max(0.0);
    let r = (1.0 - dot(n, view).abs()).powi(3) * (dot(n, rim()) + 0.55).max(0.0);
    let lit = 0.56 + 0.42 * k + 0.20 * f;
    mix_c([base[0] * lit, base[1] * lit, base[2] * lit], WHITE, clampf(r * 0.55 + flat, 0.0, 1.0))
}

// ---------------------------------------------------------------- meshes
#[derive(Clone, Copy)]
struct Tri { v: [V3; 3], n: V3, col: V3, a: f64 }

fn face(a: V3, b: V3, c: V3, col: V3, a2: f64) -> Tri {
    Tri { v: [a, b, c], n: norm(cross(sub(b, a), sub(c, a))), col, a: a2 }
}
fn cen(t: &Tri) -> V3 {
    [(t.v[0][0] + t.v[1][0] + t.v[2][0]) / 3.0, (t.v[0][1] + t.v[1][1] + t.v[2][1]) / 3.0, (t.v[0][2] + t.v[1][2] + t.v[2][2]) / 3.0]
}
/// the wedge: faces whose centroid sits within `half` of +z are sawn away
fn in_wedge(c: V3, half: f64) -> bool { c[0].atan2(c[2]).abs() < half }

struct Cyl { y0: f64, y1: f64, r: f64, seg: usize, col: V3, x: f64, z: f64, cut: Option<f64> }
fn cyl(out: &mut Vec<Tri>, o: Cyl) {
    let (y0, y1, r, seg, col, cx, cz) = (o.y0, o.y1, o.r, o.seg, o.col, o.x, o.z);
    let ring = |y: f64, k: usize| -> V3 {
        let a = (k as f64 / seg as f64) * std::f64::consts::PI * 2.0;
        [cx + r * a.sin(), y, cz + r * a.cos()]
    };
    for k in 0..seg {
        let a = ring(y0, k);
        let b = ring(y0, k + 1);
        let c = ring(y1, k + 1);
        let d = ring(y1, k);
        for t in [face(a, b, c, col, 1.0), face(a, c, d, col, 1.0)] {
            if let Some(half) = o.cut {
                let g = cen(&t);
                if in_wedge([g[0] - cx, 0.0, g[2] - cz], half) { continue; }
            }
            out.push(t);
        }
    }
    for (y, flip) in [(y0, true), (y1, false)] {
        for k in 0..seg {
            let a: V3 = [cx, y, cz];
            let b = ring(y, k);
            let c = ring(y, k + 1);
            let t = if flip { face(a, c, b, col, 1.0) } else { face(a, b, c, col, 1.0) };
            if let Some(half) = o.cut {
                if in_wedge([(b[0] + c[0]) / 2.0 - cx, 0.0, (b[2] + c[2]) / 2.0 - cz], half) { continue; }
            }
            out.push(t);
        }
    }
}

struct Sphere { cy: f64, r: f64, rings: usize, segs: usize, col: V3, cut: Option<f64> }
fn sphere(out: &mut Vec<Tri>, o: Sphere) {
    let (cy, r, rings, segs, col) = (o.cy, o.r, o.rings, o.segs, o.col);
    let pt = |i: usize, j: usize| -> V3 {
        let th = (i as f64 / rings as f64) * std::f64::consts::PI;
        let ph = (j as f64 / segs as f64) * std::f64::consts::PI * 2.0;
        [r * th.sin() * ph.sin(), cy + r * th.cos(), r * th.sin() * ph.cos()]
    };
    for i in 0..rings {
        for j in 0..segs {
            let a = pt(i, j);
            let b = pt(i + 1, j);
            let c = pt(i + 1, j + 1);
            let d = pt(i, j + 1);
            let tris: Vec<Tri> = if i == 0 {
                vec![face(a, c, d, col, 1.0)]
            } else if i == rings - 1 {
                vec![face(a, b, d, col, 1.0)]
            } else {
                vec![face(a, b, d, col, 1.0), face(b, c, d, col, 1.0)]
            };
            for t in tris {
                if let Some(half) = o.cut {
                    let g = cen(&t);
                    if in_wedge([g[0], 0.0, g[2]], half) { continue; }
                }
                out.push(t);
            }
        }
    }
}

struct SectRect { a: f64, r: f64, r0: f64, y0: f64, y1: f64, col: V3 }
fn sect_rect(out: &mut Vec<Tri>, o: SectRect) {
    let (dx, dz) = (o.a.sin(), o.a.cos());
    let p0: V3 = [o.r0 * dx, o.y0, o.r0 * dz];
    let p1: V3 = [o.r * dx, o.y0, o.r * dz];
    let p2: V3 = [o.r * dx, o.y1, o.r * dz];
    let p3: V3 = [o.r0 * dx, o.y1, o.r0 * dz];
    let toward = [dx, 0.0, dz];
    let t1 = if dot(norm(cross(sub(p1, p0), sub(p2, p0))), toward) > 0.0 { face(p0, p1, p2, o.col, 1.0) } else { face(p0, p2, p1, o.col, 1.0) };
    let t2 = if dot(norm(cross(sub(p2, p0), sub(p3, p0))), toward) > 0.0 { face(p0, p2, p3, o.col, 1.0) } else { face(p0, p3, p2, o.col, 1.0) };
    out.push(t1);
    out.push(t2);
}

struct SectDisc { a: f64, cy: f64, r: f64, r0: f64, col: V3, segs: usize }
fn sect_disc(out: &mut Vec<Tri>, o: SectDisc) {
    let (dx, dz) = (o.a.sin(), o.a.cos());
    let segs = o.segs;
    let ri = o.r0;
    let at = |t: usize, rr: f64| -> V3 {
        let ph = (t as f64 / segs as f64) * std::f64::consts::PI;
        [rr * ph.cos() * dx, o.cy + rr * ph.sin(), rr * ph.cos() * dz]
    };
    for k in 0..segs {
        let a0 = at(k, o.r);
        let a1 = at(k + 1, o.r);
        let b0 = at(k, ri);
        let b1 = at(k + 1, ri);
        if ri > 0.0001 {
            out.push(face(b0, a0, a1, o.col, 1.0));
            out.push(face(b0, a1, b1, o.col, 1.0));
            out.push(face(b0, a1, a0, o.col, 1.0));
            out.push(face(b0, b1, a1, o.col, 1.0));
        } else {
            out.push(face([0.0, o.cy, 0.0], a0, a1, o.col, 1.0));
            out.push(face([0.0, o.cy, 0.0], a1, a0, o.col, 1.0));
        }
    }
}

struct Gear { cy: f64, r: f64, teeth: usize, depth: f64, col: V3, spin: f64 }
fn gear(out: &mut Vec<Tri>, o: Gear) {
    let (cy, r, teeth, depth, col, spin) = (o.cy, o.r, o.teeth, o.depth, o.col, o.spin);
    let pt = |k: usize, outer: bool, z: f64| -> V3 {
        let a = spin + (k as f64 / (teeth * 4) as f64) * std::f64::consts::PI * 2.0;
        let rr = if outer { r } else { r * 0.78 };
        [rr * a.sin(), cy + rr * a.cos(), z]
    };
    let (zf, zb) = (depth / 2.0, -depth / 2.0);
    for k in 0..teeth * 4 {
        let outer = k % 2 == 0;
        let a0 = pt(k, outer, zf);
        let a1 = pt(k + 1, outer, zf);
        let b0 = pt(k, outer, zb);
        let b1 = pt(k + 1, outer, zb);
        out.push(face([0.0, cy, zf], a0, a1, col, 1.0));
        out.push(face([0.0, cy, zb], b1, b0, col, 1.0));
        out.push(face(a0, b0, b1, col, 1.0));
        out.push(face(a0, b1, a1, col, 1.0));
    }
}

struct Capsule { p: V3, q: V3, r: f64, col: V3, seg: usize, cut: Option<f64> }
fn capsule(out: &mut Vec<Tri>, o: Capsule) {
    let seg = o.seg;
    let ax = norm(sub(o.q, o.p));
    let up: V3 = if ax[1].abs() > 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let u = norm(cross(ax, up));
    let w = cross(ax, u);
    let ring_at = |c: V3| -> Vec<V3> {
        (0..seg).map(|k| {
            let a = (k as f64 / seg as f64) * std::f64::consts::PI * 2.0;
            [c[0] + o.r * (u[0] * a.cos() + w[0] * a.sin()), c[1] + o.r * (u[1] * a.cos() + w[1] * a.sin()), c[2] + o.r * (u[2] * a.cos() + w[2] * a.sin())]
        }).collect()
    };
    let r1 = ring_at(o.p);
    let r2 = ring_at(o.q);
    for k in 0..seg {
        let k2 = (k + 1) % seg;
        for t in [face(r1[k], r2[k], r2[k2], o.col, 1.0), face(r1[k], r2[k2], r1[k2], o.col, 1.0)] {
            if let Some(half) = o.cut {
                let g = cen(&t);
                if in_wedge([g[0], 0.0, g[2]], half) { continue; }
            }
            out.push(t);
        }
    }
    sphere(out, Sphere { cy: o.q[1], r: o.r, rings: 4, segs: seg, col: o.col, cut: o.cut });
}

// ---------------------------------------------------------------- objects
struct Obj { tris: Vec<Tri>, anchors: Vec<(String, V3)> }

fn thermometer_obj(value: f64, range: (f64, f64)) -> Obj {
    let mut out: Vec<Tri> = Vec::new();
    let cut = 1.15;
    let glass = hex("#cfdde9");
    let glass_in = hex("#8ea6bb");
    let sect = hex("#c6d2dd");
    let merc = hex("#b32b22");
    let merc_dark = hex("#7d1a15");
    let (y0, y1, r, wall, bulb_y, bulb_r) = (-0.34, 0.50, 0.062, 0.72, -0.42, 0.115);
    cyl(&mut out, Cyl { y0, y1, r, seg: 24, col: glass, x: 0.0, z: 0.0, cut: Some(cut) });
    cyl(&mut out, Cyl { y0, y1, r: r * wall, seg: 20, col: glass_in, x: 0.0, z: 0.0, cut: Some(cut) });
    sect_rect(&mut out, SectRect { a: cut, r, r0: r * wall, y0, y1, col: sect });
    sect_rect(&mut out, SectRect { a: -cut, r, r0: r * wall, y0, y1, col: sect });
    sphere(&mut out, Sphere { cy: bulb_y, r: bulb_r, rings: 10, segs: 24, col: glass, cut: Some(cut) });
    sphere(&mut out, Sphere { cy: bulb_y, r: bulb_r * wall, rings: 8, segs: 18, col: glass_in, cut: Some(cut) });
    sect_disc(&mut out, SectDisc { a: cut, cy: bulb_y, r: bulb_r, r0: bulb_r * wall, col: sect, segs: 10 });
    sect_disc(&mut out, SectDisc { a: -cut, cy: bulb_y, r: bulb_r, r0: bulb_r * wall, col: sect, segs: 10 });
    let t = clampf((value - range.0) / (range.1 - range.0).max(0.001), 0.0, 1.0);
    let top = y0 + t * (y1 - y0);
    sphere(&mut out, Sphere { cy: bulb_y, r: bulb_r * 0.58, rings: 7, segs: 16, col: merc, cut: None });
    cyl(&mut out, Cyl { y0: bulb_y, y1: top, r: r * 0.34, seg: 12, col: merc, x: 0.0, z: 0.0, cut: None });
    sphere(&mut out, Sphere { cy: top, r: r * 0.34, rings: 4, segs: 12, col: merc_dark, cut: None });
    gear(&mut out, Gear { cy: bulb_y + 0.004, r: bulb_r * 0.46, teeth: 9, depth: 0.030, col: hex("#c9a45c"), spin: 0.3 });
    let anchors = vec![
        ("bulb-bottom".to_string(), [0.0, bulb_y - bulb_r, 0.0]),
        ("bulb-centre".to_string(), [0.0, bulb_y, 0.0]),
        ("top".to_string(), [0.0, y1, 0.0]),
        ("reading".to_string(), [0.0, top, 0.0]),
    ];
    Obj { tris: out, anchors }
}

fn probes_obj() -> Obj {
    let mut out: Vec<Tri> = Vec::new();
    let porcelain = hex("#e4e7ec");
    cyl(&mut out, Cyl { y0: -0.5, y1: -0.36, r: 0.11, seg: 14, col: hex("#c9ced6"), x: 0.0, z: 0.0, cut: None });
    let finger = |out: &mut Vec<Tri>, tx: f64, ty: f64, tz: f64, r: f64| {
        capsule(out, Capsule { p: [tx * 0.35, -0.34, 0.0], q: [tx, ty, tz], r, col: porcelain, seg: 10, cut: None });
    };
    finger(&mut out, -0.115, 0.34, 0.02, 0.042);
    finger(&mut out, 0.075, 0.46, 0.02, 0.042);
    let anchors = vec![
        ("fingertip:index".to_string(), [-0.115, 0.34, 0.02]),
        ("fingertip:middle".to_string(), [0.075, 0.46, 0.02]),
        ("base".to_string(), [0.0, -0.5, 0.0]),
    ];
    Obj { tris: out, anchors }
}

fn specimen_obj() -> Obj {
    let mut out: Vec<Tri> = Vec::new();
    let cut = 0.95;
    let shell = hex("#eef0f3");
    let sect = hex("#c2c8d0");
    let (y0, y1, r) = (-0.42, 0.42, 0.20);
    cyl(&mut out, Cyl { y0, y1, r, seg: 8, col: shell, x: 0.0, z: 0.0, cut: Some(cut) });
    sect_rect(&mut out, SectRect { a: cut, r, r0: 0.0, y0, y1, col: sect });
    sect_rect(&mut out, SectRect { a: -cut, r, r0: 0.0, y0, y1, col: sect });
    gear(&mut out, Gear { cy: 0.0, r: r * 0.55, teeth: 11, depth: 0.05, col: hex("#c9a45c"), spin: 0.2 });
    let anchors = vec![("top".to_string(), [0.0, y1, 0.0]), ("base".to_string(), [0.0, y0, 0.0])];
    Obj { tris: out, anchors }
}

/// the object a subject beat asks for
fn obj_for(kind: &str, value: f64) -> Obj {
    match kind {
        "thermometer" => thermometer_obj(value, (0.0, 10.0)),
        "hand" => probes_obj(),
        _ => specimen_obj(),
    }
}

// ---------------------------------------------------------------- colours and the draw list
//
// The port pushes SVG elements; this pushes the same elements and draws them at the end, in order.
// Keeping the list means the beats can emit the HUD in two places (objects first, then the "late"
// HUD) exactly as the port does, and the paint order stays the port's order.

#[derive(Clone, Copy, PartialEq, Eq)]
enum Align { Left, Center, Right }

enum El {
    Fill { p: Path, paint: Paint, rule: FillRule },
    Stroke { p: Path, col: Rgba, w: f32, dash: Option<Vec<f32>> },
    Text { face: Face, size: f32, x: f32, y: f32, align: Align, middle: bool, s: String, col: Rgba },
    Group { alpha: f32, kids: Vec<El> },
}

/// `#rrggbb`, `rgb(r,g,b)` or `rgba(r,g,b,a)`, times the element's own alpha.
fn rgba(s: &str, alpha: f64) -> Rgba {
    let a0 = alpha as f32;
    if let Some(h) = s.strip_prefix('#') {
        let p = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0) as f32 / 255.0;
        return [p(0), p(2), p(4), a0];
    }
    let inner = s
        .strip_prefix("rgba")
        .or_else(|| s.strip_prefix("rgb"))
        .unwrap_or(s)
        .trim_start_matches('(')
        .trim_end_matches(')');
    let v: Vec<f32> = inner.split(',').map(|x| x.trim().parse::<f32>().unwrap_or(0.0)).collect();
    let g = |i: usize| v.get(i).copied().unwrap_or(0.0) / 255.0;
    [g(0), g(1), g(2), v.get(3).copied().unwrap_or(1.0) * a0]
}

fn solid(s: &str, alpha: f64) -> Paint { Paint::solid(rgba(s, alpha)) }

fn rect_el(out: &mut Vec<El>, x: f64, y: f64, w: f64, h: f64, fill: &str, alpha: f64) {
    out.push(El::Fill { p: Path::rect(x as f32, y as f32, w as f32, h as f32), paint: solid(fill, alpha), rule: FillRule::NonZero });
}

fn line_el(out: &mut Vec<El>, x0: f64, y0: f64, x1: f64, y1: f64, col: &str, w: f64, alpha: f64) {
    let mut p = Path::new();
    p.move_to(x0 as f32, y0 as f32);
    p.line_to(x1 as f32, y1 as f32);
    out.push(El::Stroke { p, col: rgba(col, alpha), w: w as f32, dash: None });
}

fn poly_el(out: &mut Vec<El>, pts: &[(f64, f64)], col: &str, w: f64, alpha: f64, close: bool) {
    let mut p = Path::new();
    for (i, (x, y)) in pts.iter().enumerate() {
        if i == 0 { p.move_to(*x as f32, *y as f32); } else { p.line_to(*x as f32, *y as f32); }
    }
    if close { p.close(); }
    out.push(El::Stroke { p, col: rgba(col, alpha), w: w as f32, dash: None });
}

fn fill_poly(out: &mut Vec<El>, pts: &[(f64, f64)], col: &str, alpha: f64) {
    let mut p = Path::new();
    for (i, (x, y)) in pts.iter().enumerate() {
        if i == 0 { p.move_to(*x as f32, *y as f32); } else { p.line_to(*x as f32, *y as f32); }
    }
    p.close();
    out.push(El::Fill { p, paint: solid(col, alpha), rule: FillRule::NonZero });
}

// ---------------------------------------------------------------- type
//
// The engine canvas's layout model, as the port's plex module implements it: rounded advances,
// unrounded kerning from the baked pair table, a rounded run width, whole-pixel glyph origins and
// baseline, and "middle" at the em-box midpoint from the typo metrics.

const SANS_DATA: &str = include_str!("../assets/fonts/plex-sans-bold.glyphs");
const MONO_DATA: &str = include_str!("../assets/fonts/plex-mono-medium.glyphs");

struct FontTable {
    upem: f32,
    asc: f32,
    desc: f32,
    adv: std::collections::HashMap<u32, f32>,
    kern: std::collections::HashMap<(u32, u32), f32>,
    notdef: f32,
}

impl FontTable {
    fn parse(data: &str) -> FontTable {
        let mut t = FontTable { upem: 1000.0, asc: 780.0, desc: -220.0, adv: Default::default(), kern: Default::default(), notdef: 500.0 };
        for line in data.lines() {
            let mut it = line.split_whitespace();
            match it.next() {
                Some("upem") => t.upem = it.next().and_then(|v| v.parse().ok()).unwrap_or(1000.0),
                Some("ascender") => t.asc = it.next().and_then(|v| v.parse().ok()).unwrap_or(780.0),
                Some("descender") => t.desc = it.next().and_then(|v| v.parse().ok()).unwrap_or(-220.0),
                Some("n") => t.notdef = it.next().and_then(|v| v.parse().ok()).unwrap_or(500.0),
                Some("g") => {
                    if let (Some(cp), Some(adv)) = (it.next().and_then(|v| v.parse::<u32>().ok()), it.next().and_then(|v| v.parse::<f32>().ok())) {
                        t.adv.insert(cp, adv);
                    }
                }
                Some("k") => {
                    if let (Some(a), Some(b), Some(v)) = (
                        it.next().and_then(|v| v.parse::<u32>().ok()),
                        it.next().and_then(|v| v.parse::<u32>().ok()),
                        it.next().and_then(|v| v.parse::<f32>().ok()),
                    ) {
                        t.kern.insert((a, b), v);
                    }
                }
                _ => {}
            }
        }
        t
    }

    fn advance(&self, cp: u32) -> f32 { *self.adv.get(&cp).unwrap_or(&self.notdef) }
    fn kern_of(&self, a: u32, b: u32) -> f32 { *self.kern.get(&(a, b)).unwrap_or(&0.0) }
}

fn table(face: Face) -> &'static FontTable {
    static SANS: std::sync::OnceLock<FontTable> = std::sync::OnceLock::new();
    static MONO: std::sync::OnceLock<FontTable> = std::sync::OnceLock::new();
    match face {
        Face::MonoMedium => MONO.get_or_init(|| FontTable::parse(MONO_DATA)),
        _ => SANS.get_or_init(|| FontTable::parse(SANS_DATA)),
    }
}

/// Pen x for each glyph relative to the run origin, and the run width the canvas would report.
fn pens(t: &FontTable, s: &str, size: f32) -> (Vec<f32>, f32) {
    let scale = size / t.upem;
    let cps: Vec<u32> = s.chars().map(|c| c as u32).collect();
    let mut xs = Vec::with_capacity(cps.len());
    let (mut x, mut total) = (0.0f32, 0.0f32);
    for k in 0..cps.len() {
        xs.push(x);
        let advance = (t.advance(cps[k]) * scale).round();
        let kern = match cps.get(k + 1) {
            Some(&b) => t.kern_of(cps[k], b) * scale,
            None => 0.0,
        };
        total += advance + kern;
        x += advance + kern;
    }
    (xs, total.round())
}

fn measure_f(t: &str, size: f64, mono: bool) -> f64 {
    let ft = table(if mono { Face::MonoMedium } else { Face::SansBold });
    pens(ft, t, size as f32).1 as f64
}

fn ink(out: &mut Vec<El>, t: &str, x: f64, y: f64, size: f64, color: &str, align: &str, middle: bool, mono: bool, alpha: f64) {
    let al = match align { "left" => Align::Left, "right" => Align::Right, _ => Align::Center };
    out.push(El::Text {
        face: if mono { Face::MonoMedium } else { Face::SansBold },
        size: size as f32,
        x: x as f32,
        y: y as f32,
        align: al,
        middle,
        s: t.to_string(),
        col: rgba(color, alpha),
    });
}

// ---------------------------------------------------------------- the object pass
struct Item { z: f64, pts: [(f64, f64); 3], col: Rgba, a: f64 }

fn emit(items: &mut Vec<Item>, tris: &[Tri], xf: &dyn Fn(V3) -> V3, alpha: f64) {
    for tr in tris {
        let w = [xf(tr.v[0]), xf(tr.v[1]), xf(tr.v[2])];
        let c: V3 = [(w[0][0] + w[1][0] + w[2][0]) / 3.0, (w[0][1] + w[1][1] + w[2][1]) / 3.0, (w[0][2] + w[1][2] + w[2][2]) / 3.0];
        let mut n = tr.n;
        if dot(n, sub([0.0, 0.0, CAM_Z], c)) < 0.0 { n = [-n[0], -n[1], -n[2]]; }
        let sp: Vec<(f64, f64, f64)> = w.iter().map(|p| proj(*p)).collect();
        if sp.iter().any(|q| q.2 < 0.1) { continue; }
        items.push(Item {
            z: (sp[0].2 + sp[1].2 + sp[2].2) / 3.0,
            pts: [(sp[0].0, sp[0].1), (sp[1].0, sp[1].1), (sp[2].0, sp[2].1)],
            col: rgba(&rgb(shade(tr.col, n, 0.0)), 1.0),
            a: tr.a * alpha,
        });
    }
}

/// draw one object and return its projected anchors
fn draw_obj(items: &mut Vec<Item>, obj: &Obj, b: [f64; 4], yaw: f64, alpha: f64) -> Vec<(String, (f64, f64))> {
    let [bx, by, bw, bh] = b;
    let cx = bx + bw / 2.0;
    let cy = by + bh / 2.0;
    let k = px_per_unit();
    let sx = bw / k;
    let sy = bh / k;
    let pitch: f64 = -0.13;
    let (cyw, syw) = (yaw.cos(), yaw.sin());
    let (cp, sp2) = (pitch.cos(), pitch.sin());
    let x0 = (cx - W / 2.0) / k;
    let y0 = (H / 2.0 - cy) / k;
    let xf = move |p: V3| -> V3 {
        let x = p[0] * sx;
        let y = p[1] * sy;
        let z = p[2] * sx;
        let x1 = x * cyw + z * syw;
        let z1 = -x * syw + z * cyw;
        let y2 = y * cp - z1 * sp2;
        let z2 = y * sp2 + z1 * cp;
        [x0 + x1, y0 + y2, z2]
    };
    emit(items, &obj.tris, &xf, alpha);
    obj.anchors.iter().map(|(name, p)| {
        let q = proj(xf(*p));
        (name.clone(), (q.0, q.1))
    }).collect()
}

// ---------------------------------------------------------------- HUD primitives
const LINE_COL: &str = "rgba(18,21,27,0.20)";

fn panel(out: &mut Vec<El>, x: f64, y: f64, w: f64, h: f64) {
    let p = Path::rrect(x as f32, y as f32, w as f32, h as f32, 3.0);
    out.push(El::Fill { p: p.clone(), paint: solid("rgba(255,255,255,0.90)", 1.0), rule: FillRule::NonZero });
    out.push(El::Stroke { p, col: rgba(LINE_COL, 1.0), w: 1.0, dash: None });
}

/// The kit's registration mark: four arms with a gap at the centre, one 1.6px stroke.
pub fn bracket(out: &mut Vec<El>, x: f64, y: f64, arm: f64, col: &str) {
    let mut p = Path::new();
    p.move_to((x - arm) as f32, y as f32);
    p.line_to((x - 4.0) as f32, y as f32);
    p.move_to((x + 4.0) as f32, y as f32);
    p.line_to((x + arm) as f32, y as f32);
    p.move_to(x as f32, (y - arm) as f32);
    p.line_to(x as f32, (y - 4.0) as f32);
    p.move_to(x as f32, (y + 4.0) as f32);
    p.line_to(x as f32, (y + arm) as f32);
    out.push(El::Stroke { p, col: rgba(col, 1.0), w: 1.6, dash: None });
}

fn hud_frame(out: &mut Vec<El>, t: f64) {
    let (m, arm) = (34.0, 46.0);
    for (x, y, sx, sy) in [(m, m, 1.0, 1.0), (W - m, m, -1.0, 1.0), (m, H - m, 1.0, -1.0), (W - m, H - m, -1.0, -1.0)] {
        poly_el(out, &[(x + arm * sx, y), (x, y), (x, y + arm * sy)], "rgba(18,21,27,0.30)", 1.4, 1.0, false);
    }
    for i in 1..10 {
        let y = m + ((H - 2.0 * m) * i as f64) / 10.0;
        line_el(out, m - 6.0, y, m + 6.0, y, "rgba(18,21,27,0.18)", 1.0, 1.0);
        line_el(out, W - m - 6.0, y, W - m + 6.0, y, "rgba(18,21,27,0.18)", 1.0, 1.0);
    }
    let cam = format!("CAM 01 \u{b7} 34\u{b0} \u{b7} f 4.4 \u{b7} {:.2}s", t);
    ink(out, &cam, m + 8.0, H - m - 12.0, 15.0, "rgba(18,21,27,0.55)", "left", false, true, 1.0);
    ink(out, "X 000.00  Y 000.00  Z 000.00", W - m - 8.0, H - m - 12.0, 15.0, "rgba(18,21,27,0.55)", "right", false, true, 1.0);
}

fn hud_title(out: &mut Vec<El>, x: f64, y: f64, title: &str, sub: &str, p: f64) {
    let (w, h) = (560.0, 116.0);
    panel(out, x, y, w, h);
    ink(out, title, x + 18.0, y + 46.0, 32.0, "#12151b", "left", false, false, 1.0);
    ink(out, sub, x + 18.0, y + 72.0, 15.0, "rgba(18,21,27,0.55)", "left", false, true, 1.0);
    let mut rule = Path::new();
    rule.move_to((x + 18.0) as f32, (y + 86.0) as f32);
    rule.line_to((x + w - 18.0) as f32, (y + 86.0) as f32);
    rule.line_to((x + w - 18.0) as f32, (y + 94.0) as f32);
    rule.line_to((x + 18.0) as f32, (y + 94.0) as f32);
    rule.close();
    out.push(El::Stroke { p: rule, col: rgba("rgba(18,21,27,0.14)", 1.0), w: 1.0, dash: None });
    rect_el(out, x + 19.0, y + 87.0, ((w - 38.0) * clampf(p, 0.0, 1.0)).max(0.0), 6.0, "#2f6bd8", 1.0);
}

fn hud_live(out: &mut Vec<El>, x: f64, y: f64, frame: usize, fps: f64) {
    let (w, h) = (306.0, 116.0);
    panel(out, x, y, w, h);
    out.push(El::Fill { p: Path::circle((x + 26.0) as f32, (y + 26.0) as f32, 6.0), paint: solid("#c4342a", 1.0), rule: FillRule::NonZero });
    ink(out, "LIVE", x + 42.0, y + 32.0, 17.0, "#12151b", "left", false, true, 1.0);
    ink(out, &format!("{} FPS \u{b7} {:03}", fps as i64, frame), x + w - 18.0, y + 32.0, 15.0, "rgba(18,21,27,0.55)", "right", false, true, 1.0);
    for (i, (k, v)) in [("TEMP", "22.4 \u{b0}C"), ("PRESS", "101.3 kPa"), ("SEED", "4C2A")].iter().enumerate() {
        let yy = y + 58.0 + i as f64 * 19.0;
        ink(out, k, x + 18.0, yy, 15.0, "rgba(18,21,27,0.55)", "left", false, true, 1.0);
        ink(out, v, x + w - 18.0, yy, 15.0, "#12151b", "right", false, true, 1.0);
    }
}

fn hud_table(out: &mut Vec<El>, x: f64, y: f64, title: &str, rows: &[(&str, &str)]) {
    let w = 300.0;
    let h = 44.0 + rows.len() as f64 * 24.0;
    panel(out, x, y, w, h);
    ink(out, title, x + 14.0, y + 24.0, 14.0, "rgba(18,21,27,0.55)", "left", false, true, 1.0);
    line_el(out, x + 14.0, y + 32.0, x + w - 14.0, y + 32.0, "rgba(18,21,27,0.12)", 1.0, 1.0);
    for (i, (k, v)) in rows.iter().enumerate() {
        let yy = y + 56.0 + i as f64 * 24.0;
        ink(out, k, x + 14.0, yy, 14.0, "rgba(18,21,27,0.55)", "left", false, true, 1.0);
        ink(out, v, x + w - 14.0, yy, 14.0, "#12151b", "right", false, true, 1.0);
    }
}

fn hud_chip(out: &mut Vec<El>, at: (f64, f64), text: &str, cap: f64, alpha: f64) {
    if alpha <= 0.01 { return; }
    let w = measure_f(text, cap, false) + 44.0;
    let h = cap * 1.9;
    let (x, y) = (at.0 - w / 2.0, at.1 - h / 2.0);
    panel(out, x, y, w, h);
    rect_el(out, x, y + 6.0, 4.0, h - 12.0, "#2f6bd8", alpha);
    ink(out, text, x + w / 2.0 + 2.0, y + h / 2.0 + 1.0, cap, "#12151b", "center", true, false, alpha);
}

fn hud_callout(out: &mut Vec<El>, anchor: (f64, f64), to: (f64, f64), text: &str, value: Option<String>, align: &str, alpha: f64) {
    if alpha <= 0.01 { return; }
    let (w, h) = (176.0, if value.is_some() { 62.0 } else { 40.0 });
    let x = if align == "right" { to.0 - w } else { to.0 };
    let y = to.1;
    let mid_x = anchor.0 + if x > anchor.0 { 34.0 } else { -34.0 };
    poly_el(out, &[(anchor.0, anchor.1), (mid_x, anchor.1), (mid_x, y + h / 2.0), (x, y + h / 2.0)], "rgba(47,107,216,0.55)", 1.2, alpha, false);
    rect_el(out, anchor.0 - 3.0, anchor.1 - 3.0, 6.0, 6.0, "rgba(47,107,216,0.85)", alpha);
    panel(out, x, y, w, h);
    ink(out, text, x + 12.0, y + 24.0, 14.0, "rgba(18,21,27,0.55)", "left", false, true, alpha);
    if let Some(v) = value {
        ink(out, &v, x + 12.0, y + 50.0, 22.0, "#12151b", "left", false, false, alpha);
    }
}

fn hud_tag(out: &mut Vec<El>, at: (f64, f64), id: &str, val: &str, alpha: f64) {
    if alpha <= 0.01 { return; }
    let txt = format!("[{}] {}", id, val);
    let w = measure_f(&txt, 12.0, true) + 10.0;
    rect_el(out, at.0, at.1, w, 18.0, "rgba(255,255,255,0.82)", alpha);
    let mut p = Path::new();
    p.move_to(at.0 as f32, at.1 as f32);
    p.line_to((at.0 + w) as f32, at.1 as f32);
    p.line_to((at.0 + w) as f32, (at.1 + 18.0) as f32);
    p.line_to(at.0 as f32, (at.1 + 18.0) as f32);
    p.close();
    out.push(El::Stroke { p, col: rgba("rgba(47,107,216,0.45)", alpha), w: 1.0, dash: None });
    ink(out, &txt, at.0 + 5.0, at.1 + 10.0, 12.0, "#2f6bd8", "left", true, true, alpha);
}

fn hud_arrow(out: &mut Vec<El>, from: (f64, f64), to: (f64, f64), p: f64, alpha: f64) {
    let p = clampf(p, 0.0, 1.0);
    if alpha <= 0.01 || p <= 0.001 { return; }
    let (x0, y0) = from;
    let (x1, y1) = to;
    let (ex, ey) = (lerp(x0, x1, p), lerp(y0, y1, p));
    let ang = (y1 - y0).atan2(x1 - x0);
    line_el(out, x0, y0, ex, ey, "#2f6bd8", 2.4, alpha);
    if p > 0.92 {
        let h = 13.0;
        fill_poly(out, &[(ex, ey), (ex - h * (ang - 0.42).cos(), ey - h * (ang - 0.42).sin()), (ex - h * (ang + 0.42).cos(), ey - h * (ang + 0.42).sin())], "#2f6bd8", alpha);
    }
    let mut t = 0.12;
    while t < p {
        let (px, py) = (lerp(x0, x1, t), lerp(y0, y1, t));
        let (nx, ny) = (-ang.sin() * 5.0, ang.cos() * 5.0);
        line_el(out, px - nx, py - ny, px + nx, py + ny, "rgba(47,107,216,0.45)", 1.0, alpha);
        t += 0.16;
    }
}

fn say(out: &mut Vec<El>, lines: &[&str], y: f64, cap: f64, alpha: f64) {
    for (i, ln) in lines.iter().enumerate() {
        let yy = y + cap / 2.0 + i as f64 * cap * 1.24;
        ink(out, ln, W / 2.0 + 2.0, yy + 3.0, cap, "rgba(18,21,27,0.10)", "center", true, false, alpha);
        ink(out, ln, W / 2.0, yy, cap, "#12151b", "center", true, false, alpha);
    }
}

// ---------------------------------------------------------------- the void
fn draw_void(out: &mut Vec<El>) {
    let full = Path::rect(0.0, 0.0, W as f32, H as f32);
    // the page's own gradient: #f5f6f8 0%, #e6e8ec 62%, #d6dae1 100%
    out.push(El::Fill {
        p: full.clone(),
        paint: Paint::Linear {
            from: (0.0, 0.0),
            to: (0.0, H as f32),
            stops: vec![(0.0, rgba("#f5f6f8", 1.0)), (0.62, rgba("#e6e8ec", 1.0)), (1.0, rgba("#d6dae1", 1.0))],
        },
        rule: FillRule::NonZero,
    });
    let fy = H * 0.62;
    out.push(El::Fill {
        p: Path::rect(0.0, fy as f32, W as f32, (H - fy) as f32),
        paint: Paint::Linear {
            from: (0.0, fy as f32),
            to: (0.0, H as f32),
            stops: vec![(0.0, [120.0 / 255.0, 128.0 / 255.0, 140.0 / 255.0, 0.0]), (1.0, [120.0 / 255.0, 128.0 / 255.0, 140.0 / 255.0, 0.16])],
        },
        rule: FillRule::NonZero,
    });
    out.push(El::Fill {
        p: full,
        paint: Paint::Radial {
            at: (540.0, 844.8),
            r0: 345.6,
            r1: 1497.6,
            stops: vec![(0.0, [30.0 / 255.0, 34.0 / 255.0, 42.0 / 255.0, 0.0]), (1.0, [30.0 / 255.0, 34.0 / 255.0, 42.0 / 255.0, 0.20])],
        },
        rule: FillRule::NonZero,
    });
    // the void's grain: 2600 specks at the kit's seed and order, in one 2.5% group
    let mut specks: Vec<El> = Vec::new();
    let mut r = Rng(77);
    for _ in 0..2600 {
        let white = r.next() > 0.5;
        let (x, y) = (r.next() * W, r.next() * H);
        specks.push(El::Fill {
            p: Path::rect(x as f32, y as f32, 1.6, 1.6),
            paint: solid(if white { "#ffffff" } else { "#000000" }, 1.0),
            rule: FillRule::NonZero,
        });
    }
    out.push(El::Group { alpha: 0.025, kids: specks });
}

/// the engine's own rng (core.ts), the sequence the kit uses for its grain
struct Rng(u32);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b79f5);
        let mut t = (self.0 ^ (self.0 >> 15)).wrapping_mul(1 | self.0);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        ((t ^ (t >> 14)) as f64) / 4294967296.0
    }
}

// ---------------------------------------------------------------- the film
struct Beat { id: &'static str, start: f64, end: f64, scene: Scene }
enum Scene {
    Punch { lines: &'static [&'static str], y: f64, cap: f64 },
    /// the same beat, with its words owned: a film file supplies them at run time, which is how a
    /// cutaway film is authored from a file instead of from this plan
    FilmPunch { lines: Vec<String>, y: f64, cap: f64 },
    Therm { id: &'static str, b: [f64; 4], note: &'static str, note_at: (f64, f64), cap: f64, value: f64 },
    Label { text: &'static str, at: (f64, f64), cap: f64 },
    Hand { b: [f64; 4] },
    Arrow { from: (&'static str, &'static str), to: (&'static str, &'static str), draw_s: f64, freeze: Option<f64>, resume: f64 },
    Counter { text: &'static str, at: (f64, f64), cap: f64 },
    Bars { rows: &'static [(&'static str, &'static str)], y: f64 },
    BeforeAfter { before: &'static str, after: &'static str, y: f64, cap: f64 },
    DrawThenAnnotate { kind: &'static str, b: [f64; 4], text: &'static str, at: Option<(f64, f64)>, cap: f64 },
    Erase,
}

/// A film file's words and timing, applied to the plan: each text beat takes the caption of the shot
/// whose start is nearest, ` | ` splitting it into lines, and the shot's span. Same rule the board
/// pass uses, so a cutaway film is authored from a file exactly like a board film.
fn beats_from_shots(plan_beats: Vec<Beat>, shots: &[crate::FilmShot]) -> Vec<Beat> {
    let captioned: Vec<&crate::FilmShot> = shots.iter().filter(|s| !s.caption.is_empty()).collect();
    if captioned.is_empty() { return plan_beats; }
    // the plan's text beats are placement templates: a shot takes the y and cap of the template whose
    // start is nearest, so a title lands at the top and a closing line at the bottom, and a film with
    // more captioned shots than the plan has text beats still gets a beat for each one.
    let templates: Vec<(f64, f64, f64)> = plan_beats.iter().filter_map(|b| match b.scene {
        Scene::Punch { y, cap, .. } => Some((b.start, y, cap)),
        _ => None,
    }).collect();
    if templates.is_empty() { return plan_beats; }
    // a film file owns the words: the plan's own text beats are dropped, so the film's captions are
    // the only words on the frame. The plan keeps the drawings.
    let mut out: Vec<Beat> = plan_beats.into_iter().filter(|b| !matches!(b.scene,
        Scene::Punch { .. } | Scene::Label { .. } | Scene::Counter { .. }
        | Scene::BeforeAfter { .. } | Scene::DrawThenAnnotate { .. } | Scene::Bars { .. })).collect();
    for (i, sh) in captioned.iter().enumerate() {
        let (_, y, cap) = *templates.iter().min_by_key(|(t, _, _)| (*t - sh.start as f64).abs() as usize).unwrap();
        let lines: Vec<String> = sh.caption.split(" | ").map(|x| x.trim().to_string()).collect();
        out.push(Beat { id: ["title", "punch", "close"].get(i).copied().unwrap_or("punch"), start: sh.start as f64, end: sh.end as f64,
                          scene: Scene::FilmPunch { lines, y, cap } });
    }
    out.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// The shipped plan: the film `feelsColdCutaway`, twelve and a half seconds at 30 fps.
fn plan() -> Vec<Beat> {
    vec![
        Beat { id: "title", start: 0.0, end: 48.0, scene: Scene::Punch { lines: &["TWO THERMOMETERS.", "ONE NUMBER."], y: 180.0, cap: 44.0 } },
        Beat { id: "metal", start: 48.0, end: 102.0, scene: Scene::Therm { id: "metal", b: [140.0, 380.0, 300.0, 440.0], note: "METAL", note_at: (290.0, 300.0), cap: 48.0, value: 4.0 } },
        Beat { id: "air", start: 102.0, end: 156.0, scene: Scene::Therm { id: "air", b: [594.5, 380.0, 300.0, 440.0], note: "AIR", note_at: (744.5, 300.0), cap: 48.0, value: 4.0 } },
        Beat { id: "same", start: 156.0, end: 192.0, scene: Scene::Label { text: "SAME NUMBER", at: (540.0, 1195.0), cap: 46.0 } },
        Beat { id: "hand", start: 192.0, end: 222.0, scene: Scene::Hand { b: [340.4, 870.0, 300.0, 280.0] } },
        Beat { id: "rateA", start: 222.0, end: 270.0, scene: Scene::Arrow { from: ("hand", "fingertip:index"), to: ("metal", "bulb-bottom"), draw_s: 0.8, freeze: None, resume: 0.75 } },
        Beat { id: "rateB", start: 222.0, end: 270.0, scene: Scene::Arrow { from: ("hand", "fingertip:middle"), to: ("air", "bulb-bottom"), draw_s: 1.6, freeze: Some(0.5), resume: 0.75 } },
        Beat { id: "punch", start: 270.0, end: 375.0, scene: Scene::Punch { lines: &["COLD IS A RATE,", "NOT A NUMBER."], y: 1295.0, cap: 48.0 } },
    ]
}

/// The scenes the shipped plan leaves out: the counter, the value bars, the before/after pair, a
/// subject that gets annotated after it lands, and the erase.
fn probe_plan() -> Vec<Beat> {
    vec![
        Beat { id: "counter", start: 0.0, end: 36.0, scene: Scene::Counter { text: "9%", at: (540.0, 700.0), cap: 110.0 } },
        Beat { id: "bars", start: 36.0, end: 72.0, scene: Scene::Bars { rows: &[("COPPER", "401"), ("AIR", "0.025")], y: 200.0 } },
        Beat { id: "pair", start: 72.0, end: 108.0, scene: Scene::BeforeAfter { before: "WET", after: "DRY", y: 900.0, cap: 44.0 } },
        Beat { id: "annotate", start: 108.0, end: 140.0, scene: Scene::DrawThenAnnotate { kind: "specimen", b: [380.0, 1200.0, 300.0, 280.0], text: "RATE", at: Some((540.0, 1090.0)), cap: 46.0 } },
        Beat { id: "erase", start: 138.0, end: 200.0, scene: Scene::Erase },
        Beat { id: "after", start: 130.0, end: 200.0, scene: Scene::Therm { id: "after", b: [594.5, 380.0, 300.0, 440.0], note: "AIR", note_at: (744.5, 300.0), cap: 48.0, value: 4.0 } },
    ]
}

/// the kit's box-derived points, for a reference that names no placed object
fn from_box(b: [f64; 4], point: &str) -> (f64, f64) {
    let [bx, by, bw, bh] = b;
    match point {
        "bulb-bottom" => (bx + bw / 2.0, by + bh * 0.95),
        "top" => (bx + bw / 2.0, by),
        "fingertip:index" => (bx + bw * 0.36, by + bh * 0.04),
        "fingertip:middle" => (bx + bw * 0.62, by + bh * 0.02),
        _ => (bx + bw / 2.0, by + bh / 2.0),
    }
}

fn smooth(t: f64) -> f64 { t * t * (3.0 - 2.0 * t) }
fn open_amount(local: f64, start: f64) -> f64 { smooth(clampf((local - start) / 15.0, 0.0, 1.0)) }

fn frame_els_for(beats: &[Beat], local: f64, dur_s: f64, fps: f64, title: &str) -> Vec<El> {
    let mut out: Vec<El> = Vec::new();
    draw_void(&mut out);
    let mut items: Vec<Item> = Vec::new();
    let mut late: Vec<El> = Vec::new();
    // every object drawn so far, with the kind it was built from and the box it was placed in
    struct Placed { kind: &'static str, anchors: Vec<(String, (f64, f64))>, b: [f64; 4] }
    let mut placed: Vec<Placed> = Vec::new();
    // the kit's own boxes map: a subject can be named by its kind or by the label its note carries
    let mut boxes: Vec<(String, [f64; 4])> = Vec::new();
    for b in beats {
        match &b.scene {
            Scene::Therm { b: box4, note, .. } => {
                boxes.push(("thermometer".to_string(), *box4));
                boxes.push((note.to_lowercase(), *box4));
            }
            Scene::Hand { b: box4 } => boxes.push(("hand".to_string(), *box4)),
            _ => {}
        }
    }
    // the kit's erase beat scales the objects drawn after it, and leaves the HUD alone
    let mut obj_alpha = 1.0;
    for b in beats {
        if local < b.start { break; }
        // a text beat stops when its span ends. Drawings before it stay on the board (that is the
        // plan's look), but words that never leave pile up: the second shot of a two-shot film showed
        // the first shot's caption under its own.
        if local >= b.end && matches!(b.scene, Scene::Punch { .. } | Scene::FilmPunch { .. } | Scene::Label { .. } | Scene::Counter { .. }) { continue; }
        let at = local;
        match &b.scene {
            Scene::Therm { id, b: box4, note, note_at, cap, value } => {
                let alpha = clampf((at - b.start) / 8.0, 0.0, 1.0) * obj_alpha;
                let obj = thermometer_obj(*value, (0.0, 10.0));
                let anchors = draw_obj(&mut items, &obj, *box4, 0.52, alpha);
                let _ = (id, cap);
                placed.push(Placed { kind: "thermometer", anchors: anchors.clone(), b: *box4 });
                // the note becomes a HUD callout pointing at the object's top
                let target = anchors.iter().find(|(k, _)| k == "top").map(|(_, v)| *v).unwrap_or((box4[0] + box4[2] / 2.0, box4[1]));
                let open_a = open_amount(at, b.start);
                let align = if note_at.0 > W / 2.0 { "right" } else { "left" };
                let mut tmp: Vec<El> = Vec::new();
                hud_callout(&mut tmp, (target.0 - 18.0, target.1 - 8.0), *note_at, note, Some(format!("{:.1} \u{b0}C", value)), align, open_a);
                late.extend(tmp);
                let tag_at = (box4[0] + box4[2] * 0.08, box4[1] + box4[3] * 0.12);
                let tid = format!("{:04}", 140 + (box4[0] / 3.0).round() as i64);
                let tval = format!("{:.1}", 70.0 + (box4[1] % 30.0));
                let mut tmp2: Vec<El> = Vec::new();
                hud_tag(&mut tmp2, tag_at, &tid, &tval, open_a * 0.9);
                late.extend(tmp2);
            }
            Scene::Hand { b: box4 } => {
                let alpha = clampf((at - b.start) / 8.0, 0.0, 1.0) * obj_alpha;
                let obj = probes_obj();
                let anchors = draw_obj(&mut items, &obj, *box4, 0.52, alpha);
                placed.push(Placed { kind: "hand", anchors: anchors.clone(), b: *box4 });
                let tag_at = (box4[0] + box4[2] * 0.08, box4[1] + box4[3] * 0.12);
                let tid = format!("{:04}", 140 + (box4[0] / 3.0).round() as i64);
                let tval = format!("{:.1}", 70.0 + (box4[1] % 30.0));
                let mut tmp: Vec<El> = Vec::new();
                hud_tag(&mut tmp, tag_at, &tid, &tval, open_amount(at, b.start) * 0.9);
                late.extend(tmp);
            }
            Scene::Label { text, at: p, cap } => {
                let a = open_amount(at, b.start);
                let mut tmp: Vec<El> = Vec::new();
                hud_chip(&mut tmp, *p, text, *cap, a);
                late.extend(tmp);
            }
            Scene::Punch { lines, y, cap } => {
                let mut tmp: Vec<El> = Vec::new();
                say(&mut tmp, lines, *y, *cap, 1.0);
                late.extend(tmp);
            }
            Scene::FilmPunch { lines, y, cap } => {
                let mut tmp: Vec<El> = Vec::new();
                let refs: Vec<&str> = lines.iter().map(|x| x.as_str()).collect();
                say(&mut tmp, &refs, *y, *cap, 1.0);
                late.extend(tmp);
            }
            Scene::Counter { text, at: p, cap } => {
                let mut tmp: Vec<El> = Vec::new();
                say(&mut tmp, &[text], p.1 - cap / 2.0, *cap, 1.0);
                late.extend(tmp);
            }
            Scene::Bars { rows, y } => {
                let mut tmp: Vec<El> = Vec::new();
                hud_table(&mut tmp, 60.0, *y, "VALUES", rows);
                late.extend(tmp);
            }
            Scene::BeforeAfter { before, after, y, cap } => {
                let mut tmp: Vec<El> = Vec::new();
                hud_chip(&mut tmp, (300.0, *y), before, *cap, 1.0);
                hud_chip(&mut tmp, (780.0, *y), after, *cap, 1.0);
                // the rule between the two chips, dashed the way the kit dashes it
                let mut p = Path::new();
                p.move_to(540.0, (y - 70.0) as f32);
                p.line_to(540.0, (y + 70.0) as f32);
                tmp.push(El::Stroke { p, col: rgba("rgba(18,21,27,0.20)", 1.0), w: 2.0, dash: Some(vec![10.0, 10.0]) });
                late.extend(tmp);
            }
            Scene::DrawThenAnnotate { kind, b: box4, text, at: p, cap } => {
                let alpha = clampf((at - b.start) / 8.0, 0.0, 1.0) * obj_alpha;
                let anchors = draw_obj(&mut items, &obj_for(kind, 0.0), *box4, 0.52, alpha);
                placed.push(Placed { kind, anchors, b: *box4 });
                let chip_at = p.unwrap_or((540.0, box4[1] - 80.0));
                let mut tmp: Vec<El> = Vec::new();
                hud_chip(&mut tmp, chip_at, text, *cap, open_amount(at, b.start));
                late.extend(tmp);
            }
            Scene::Erase => {
                obj_alpha = 1.0 - smooth(clampf((at - b.start) / 15.0, 0.0, 1.0));
            }
            Scene::Arrow { from, to, draw_s, freeze, resume } => {
                // the kit resolves a subject reference by KIND only: a reference to a note label
                // ("metal", "air") matches no placed kind, so it falls through to the box map and
                // takes the box-derived point.
                let find = |key: (&str, &str)| -> Option<(f64, f64)> {
                    if let Some(pl) = placed.iter().find(|p| p.kind == key.0) {
                        if let Some((_, v)) = pl.anchors.iter().find(|(k, _)| k == key.1) {
                            return Some(*v);
                        }
                        return Some(from_box(pl.b, key.1));
                    }
                    for (name, bx) in &boxes {
                        if name == key.0 {
                            return Some(from_box(*bx, key.1));
                        }
                    }
                    None
                };
                let (f, t) = match (find(*from), find(*to)) {
                    (Some(f), Some(t)) => (f, t),
                    _ => continue,
                };
                let ds = (draw_s * 30.0).max(2.0);
                let mut p = clampf((at - b.start) / ds, 0.0, 1.0);
                if let Some(fz) = freeze {
                    let held = clampf((at - b.start) / ds, 0.0, *fz);
                    let resumed = clampf((at - (b.start + resume * 30.0)) / (ds * 0.5).max(1.0), 0.0, 1.0);
                    p = held + (1.0 - fz) * resumed;
                }
                let mut tmp: Vec<El> = Vec::new();
                hud_arrow(&mut tmp, f, t, p, 1.0);
                late.extend(tmp);
            }
        }
    }
    // the object pass, sorted far to near; each triangle is filled and stroked in its own colour
    items.sort_by(|a, b| b.z.partial_cmp(&a.z).unwrap());
    for it in &items {
        let mut p = Path::new();
        p.move_to(it.pts[0].0 as f32, it.pts[0].1 as f32);
        p.line_to(it.pts[1].0 as f32, it.pts[1].1 as f32);
        p.line_to(it.pts[2].0 as f32, it.pts[2].1 as f32);
        p.close();
        let a = it.a as f32;
        let c = [it.col[0], it.col[1], it.col[2], a];
        out.push(El::Fill { p: p.clone(), paint: Paint::solid(c), rule: FillRule::NonZero });
        out.push(El::Stroke { p, col: c, w: 0.8, dash: None });
    }
    out.extend(late);
    // the frame furniture last
    let t = local / fps;
    hud_frame(&mut out, t);
    let sub = format!("H.E.A.R.T. \u{b7} CUTAWAY \u{b7} {:.1}s \u{b7} {} FPS", dur_s, fps as i64);
    hud_title(&mut out, 44.0, 44.0, title, &sub, t / dur_s.max(0.001));
    hud_live(&mut out, W - 350.0, 44.0, local as usize, fps);
    hud_table(&mut out, W - 344.0, H - 44.0 - (44.0 + 4.0 * 24.0), "OBJECT \u{b7} DATA", &[("tracked pts", "55"), ("links", "90"), ("core plane", "82%"), ("cut", "52.0\u{b0}")]);
    out
}

// ---------------------------------------------------------------- drawing the list
fn draw_text(c: &mut Canvas, face: Face, size: f32, x: f32, y: f32, align: Align, middle: bool, s: &str, col: Rgba) {
    let t = table(face);
    let (xs, width) = pens(t, s, size);
    let left = match align {
        Align::Left => x,
        Align::Center => x - width / 2.0,
        Align::Right => x - width,
    };
    let scale = size / t.upem;
    let base = if middle { (y + (t.asc + t.desc) * 0.5 * scale).round() } else { y.round() };
    let paint = Paint::solid(col);
    for (k, ch) in s.chars().enumerate() {
        if ch == ' ' || k >= xs.len() { continue; }
        let ox = (left + xs[k]).round();
        // a tight clip per glyph: the rasteriser scans the clip box, and a glyph is a small box
        c.save();
        c.clip_rect(ox - size * 0.3, base - size * 1.0, size * 1.6, size * 1.4);
        c.text(face, size, ox, base, &ch.to_string(), &paint);
        c.restore();
    }
}

fn paint_all(c: &mut Canvas, els: &[El]) {
    for e in els {
        match e {
            El::Fill { p, paint, rule } => c.fill_rule(p, paint, *rule),
            El::Stroke { p, col, w, dash } => {
                let paint = Paint::solid(*col);
                match dash {
                    Some(d) => { c.set_dash(d, 0.0); c.stroke(p, *w, &paint); c.clear_dash(); }
                    None => c.stroke(p, *w, &paint),
                }
            }
            El::Text { face, size, x, y, align, middle, s, col } => draw_text(c, *face, *size, *x, *y, *align, *middle, s, *col),
            El::Group { alpha, kids } => {
                c.push_group(*alpha);
                paint_all(c, kids);
                c.pop_group();
            }
        }
    }
}

/// Draw one frame of the style onto a canvas of any size. `local` is the frame index.
pub fn draw(c: &mut Canvas, local: f64, dur_s: f64, fps: f64, title: &str, beats: &[Beat]) {
    let (w, _h) = c.size();
    let s = w as f32 / W as f32;
    c.save();
    c.scale(s, s);
    let els = frame_els_for(beats, local, dur_s, fps, title);
    paint_all(c, &els);
    c.restore();
}

/// The registration entry point: render the style's frames and write them next to `args[0]`.
pub fn run(args: &[String], w: usize, h: usize) {
    let out = args.first().cloned().unwrap_or_else(|| "cutaway.png".to_string());
    let probe = std::env::var("CUTE3D_CUTAWAY").map(|v| v == "probe").unwrap_or(false)
        || crate::FILM_CUTAWAY_PROBE.get().copied().unwrap_or(false);
    let (beats, dur_s, fps, title, total) = if probe {
        (probe_plan(), 200.0 / 30.0, 30.0, "probeCutaway", 200usize)
    } else {
        (plan(), 12.5, 30.0, "feelsColdCutaway", 375usize)
    };
    let frames = args
        .iter()
        .position(|a| a == "--frames")
        .and_then(|k| args.get(k + 1))
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(total)
        .min(total);
    let start = args
        .iter()
        .position(|a| a == "--start")
        .and_then(|k| args.get(k + 1))
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0)
        .min(total.saturating_sub(1));
    let frames = frames.min(total - start);
    let stem = out.strip_suffix(".png").unwrap_or(&out).to_string();
    let mut rgb = vec![255u8; w * h * 3];
    for f in start..start + frames {
        let mut c = Canvas::new(w, h);
        draw(&mut c, f as f64, dur_s, fps, title, &beats);
        for v in rgb.iter_mut() { *v = 255; }
        c.compose_into(&mut rgb);
        let path = if frames == 1 { out.clone() } else { format!("{stem}_{f:04}.png") };
        crate::write_png(&path, &rgb, w as u32, h as u32).expect("write cutaway frame");
        eprintln!("CUTAWAY {path}");
    }
}

// ---------------------------------------------------------------- a .film that cuts to cutaway
//
// `scene cutaway` in a film file makes the shots under it cutaway shots. The film path already runs
// one pass per (stage, cast, props) key, so this pass renders only the frames its own shots own, and
// writes the same files the 3D passes write: a PNG for a frame it owns alone, and the `.raw` pixels
// for a frame it shares with another stage in a cross-fade, which the parent pass blends.

/// Does the pass this process was started for render cutaway shots?
pub fn is_cutaway_pass(film: &[crate::FilmShot]) -> bool {
    let k: usize = std::env::var("CUTE3D_ONLY_KEY").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut keys: Vec<&str> = Vec::new();
    for sh in film {
        if !keys.contains(&sh.key.as_str()) { keys.push(&sh.key); }
    }
    match keys.get(k) {
        Some(key) => film.iter().any(|sh| sh.key == *key && sh.scene == "cutaway"),
        None => false,
    }
}

/// Render the frames this pass owns. A cutaway shot plays the style's own plan from the shot's first
/// frame, so the shot's length decides how much of the plan is seen.
pub fn run_film(args: &[String], w: usize, h: usize, film: &[crate::FilmShot]) {
    let out = args.first().cloned().unwrap_or_else(|| "frame.png".to_string());
    let stem = out.strip_suffix(".png").unwrap_or(&out).to_string();
    let k: usize = std::env::var("CUTE3D_ONLY_KEY").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut keys: Vec<String> = Vec::new();
    for sh in film { if !keys.contains(&sh.key) { keys.push(sh.key.clone()); } }
    let mine = match keys.get(k) { Some(x) => x.clone(), None => return };
    // `--start` / `--frames` render a span of the film, the way the board pass does: a long cutaway
    // film costs more than one shell call allows, and `--frames` counting from 0 made chunking
    // impossible. Frame numbers in the file names stay absolute, so chunks stitch.
    let end_all = film.last().map(|x| x.end).unwrap_or(0);
    let s0 = args.iter().position(|a| a == "--start").and_then(|i| args.get(i + 1)).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    let start = s0.min(end_all);
    let last = match args.iter().position(|a| a == "--frames").and_then(|i| args.get(i + 1)).and_then(|v| v.parse::<usize>().ok()) {
        Some(n) => (start + n).min(end_all),
        None => end_all,
    };
    let beats = beats_from_shots(plan(), film);
    let (dur_s, fps, title) = (12.5, 30.0, "feelsColdCutaway");
    let mut rgb = vec![255u8; w * h * 3];
    let mut gate = crate::frame_gate::Gate::new("cutaway");
    // scratch-only profiling counters, the same shape as the board pass's
    let (mut t_draw, mut t_cam, mut t_png, mut t_comp) = (0f64, 0f64, 0f64, 0f64);
    let mut n_done = 0usize;
    let t0 = std::time::Instant::now();
    for frame in start..last {
        let contrib = crate::frame_contributors(film, frame);
        if !contrib.iter().any(|(i, _)| film[*i].key == mine) { continue; }
        // the shot this pass owns at this frame says where in the plan we are
        let shot = film
            .iter()
            .find(|sh| sh.key == mine && frame >= sh.start && frame < sh.end)
            .or_else(|| film.iter().find(|sh| sh.key == mine));
        let local = shot.map(|sh| frame.saturating_sub(sh.start) as f64).unwrap_or(0.0);
        let _t_draw = std::time::Instant::now();
        let mut c = Canvas::new(w, h);
        // absolute film time, not the shot's local time: the beats carry the film's own times, so a
        // second shot must show its own words instead of replaying the plan from zero
        draw(&mut c, frame as f64, dur_s, fps, title, &beats);
        t_draw += _t_draw.elapsed().as_secs_f64() * 1000.0;
        // the shot's camera, the same machinery the board pass uses: a flat stage, so the move is a
        // frame transform, and the clamp keeps the drawing inside the frame
        let _t_cam = std::time::Instant::now();
        if let Some(sh) = shot {
            let span = (sh.end - sh.start).max(1) as f32;
            let p = (frame.saturating_sub(sh.start)) as f32 / span;
            let want = crate::style_board::shot_cam(sh, p);
            let refc = crate::style_board::shot_cam(sh, 0.0);
            let (mut lo, mut hi) = (0.0f32, 1.0f32);
            for _ in 0..14 {
                let mid = 0.5 * (lo + hi);
                if crate::style_board::content_inside(&crate::style_board::cam_lerp(&refc, &want, mid), &refc, w, h, 12.0) { lo = mid } else { hi = mid }
            }
            let cur = crate::style_board::cam_lerp(&refc, &want, lo);
            c = crate::style_board::camera_frame(&c, w, h, w, h, &cur, &refc);
        }
        t_cam += _t_cam.elapsed().as_secs_f64() * 1000.0;
        for v in rgb.iter_mut() { *v = 255; }
        c.compose_into(&mut rgb);
        // the same frame rules the board pass enforces: no text on the edge, ink on frame 0
        gate.check(&rgb, w, h, frame, None);
        // a frame shared with another stage in a cross-fade goes out as raw pixels, as the 3D passes do
        let mut distinct: Vec<&String> = Vec::new();
        for (i, _) in &contrib { if !distinct.contains(&&film[*i].key) { distinct.push(&film[*i].key); } }
        let _t_png = std::time::Instant::now();
        if distinct.len() > 1 {
            std::fs::write(format!("{stem}_x{frame:04}_k{k}.raw"), &rgb).expect("write raw");
        } else {
            crate::write_png(&format!("{stem}_{frame:04}.png"), &rgb, w as u32, h as u32).expect("write cutaway frame");
        }
        t_png += _t_png.elapsed().as_secs_f64() * 1000.0;
        n_done += 1;
    }
    gate.finish();
    if n_done > 0 {
        let n = n_done as f64;
        eprintln!("SPLIT-CUTAWAY {} frames: draw {:.1} camera {:.1} png {:.1} compose {:.1} ms/frame (other {:.1}), wall {:.1} ms/frame",
            n_done, t_draw / n, t_cam / n, t_png / n, t_comp / n,
            t0.elapsed().as_secs_f64() * 1000.0 / n - (t_draw + t_cam + t_png + t_comp) / n,
            t0.elapsed().as_secs_f64() * 1000.0 / n);
    }
}

// ---- the style contract: wants(ctx) / is_pass(shots) / run_ctx(ctx) --------
// `run` and `run_film` keep their old signatures (every style file already owns those names);
// the contract entry point is run_ctx, and it dispatches to whichever of the two applies.
pub fn wants(ctx: &crate::StyleCtx) -> bool {
    let _ = ctx;
    std::env::var("CUTE3D_CUTAWAY").is_ok()
}
pub fn is_pass(film: &[crate::FilmShot]) -> bool { is_cutaway_pass(film) }
pub fn run_ctx(ctx: &crate::StyleCtx) -> i32 {
    if ctx.shots.is_empty() { run(ctx.args, ctx.w, ctx.h) } else { run_film(ctx.args, ctx.w, ctx.h, ctx.shots) }
    0
}
