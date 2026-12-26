// TOY BRICK KIT, ported from art-engine 0.18.0 src/canvas-core/toyBrickKit.ts (123 lines).
// Studded toy bricks as geometry, rendered flat-plastic in orthographic view. Units: LDU (1 stud
// pitch = 20, plate = 8, brick = 24, stud d = 12, stud h = 4), so the 5:6 brick proportion is right
// by construction. Parts are prisms over a convex footprint (studs on every whole stud cell inside
// it) or 1x1 rounds. Painter's order is solved per frame by pairwise separating axes on the parts'
// boxes; no z-buffer. No divergence: the TypeScript binds to a bare Ctx.
use crate::canvas::{Canvas, Paint, Path, Rgba};
use crate::gallery::{clamp, hex};

pub const KIT: &str = "toybrick";
pub fn plates() -> usize { 1 }
pub fn manifest() -> &'static [(&'static str, &'static str)] {
    &[("Cam", "ortho, azimuth 45, elevation 30"), ("shade", "flat-plastic tone ramp"),
      ("studCells", "whole stud cells inside a footprint"), ("drawPart", "prism or 1x1 round"),
      ("stud", "a stud: shadow crescent, side, top, highlight"), ("cylinder", "a 1x1 round"),
      ("order", "painter's order by separating axes, Kahn sort")]
}

pub const STUD: f64 = 20.0;
pub const PLATE: f64 = 8.0;
pub const BRICK: f64 = 24.0;
pub const STUD_R: f64 = 6.0;
pub const STUD_H: f64 = 4.0;

pub struct Mat3 { pub top: String, pub left: String, pub right: String }
pub struct Part {
    pub id: usize,
    pub color: String,
    pub round: bool,
    pub foot: Vec<[f64; 2]>,
    pub y0: f64,
    pub h: f64,
    pub studs: bool,
    pub alpha: f64,
}

fn rgba_rgb(c: [f64; 3], a: f64) -> Rgba { [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, a as f32] }

/// flat-plastic tone: t >= 0 lightens toward white, t < 0 darkens toward black
pub fn shade(h: &str, t: f64) -> [f64; 3] {
    let c = hex(h);
    let f = |v: f64| if t >= 0.0 { (v + (255.0 - v) * t).round() } else { (v * (1.0 + t)).round() };
    [f(c[0]), f(c[1]), f(c[2])]
}

pub struct Cam { pub s: f64, pub ox: f64, pub oy: f64 }
impl Cam {
    pub fn p(&self, x: f64, y: f64, z: f64) -> [f64; 2] {
        [self.ox + (x - z) * 0.70711 * self.s, self.oy + (x + z) * 0.35355 * self.s - y * 0.86603 * self.s]
    }
}

pub fn aabb(p: &Part, dy: f64) -> [f64; 6] {
    let xs: Vec<f64> = p.foot.iter().map(|q| q[0] * STUD).collect();
    let zs: Vec<f64> = p.foot.iter().map(|q| q[1] * STUD).collect();
    let (x0, x1) = (xs.iter().cloned().fold(f64::INFINITY, f64::min), xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max));
    let (z0, z1) = (zs.iter().cloned().fold(f64::INFINITY, f64::min), zs.iter().cloned().fold(f64::NEG_INFINITY, f64::max));
    [x0, x1, z0, z1, p.y0 * PLATE + dy, (p.y0 + p.h) * PLATE + dy + if p.studs { STUD_H } else { 0.0 }]
}

fn inside_foot(foot: &[[f64; 2]], x: f64, z: f64) -> bool {
    for i in 0..foot.len() {
        let (ax, az) = (foot[i][0], foot[i][1]);
        let (bx, bz) = (foot[(i + 1) % foot.len()][0], foot[(i + 1) % foot.len()][1]);
        if (bx - ax) * (z - az) - (bz - az) * (x - ax) < -1e-9 { return false; }
    }
    true
}

/// stud cells: whole cells inside the footprint, back to front
pub fn stud_cells(p: &Part) -> Vec<[f64; 2]> {
    if !p.studs { return Vec::new(); }
    if p.round { return vec![[p.foot[0][0] + 0.5, p.foot[0][1] + 0.5]]; }
    let xs: Vec<f64> = p.foot.iter().map(|q| q[0]).collect();
    let zs: Vec<f64> = p.foot.iter().map(|q| q[1]).collect();
    let mut out = Vec::new();
    let mut x = xs.iter().cloned().fold(f64::INFINITY, f64::min).floor() as i64;
    let x1 = xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    while (x as f64) < x1 {
        let mut z = zs.iter().cloned().fold(f64::INFINITY, f64::min).floor() as i64;
        let z1 = zs.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        while (z as f64) < z1 {
            let fx = x as f64;
            let fz = z as f64;
            if [[fx, fz], [fx + 1.0, fz], [fx, fz + 1.0], [fx + 1.0, fz + 1.0]].iter().all(|q| inside_foot(&p.foot, q[0], q[1])) {
                out.push([fx + 0.5, fz + 0.5]);
            }
            z += 1;
        }
        x += 1;
    }
    out.sort_by(|a, b| (a[0] + a[1]).partial_cmp(&(b[0] + b[1])).unwrap());
    out
}

fn poly_path(c: &mut Canvas, pts: &[[f64; 2]], fill: Rgba) {
    let p = crate::gallery::trace(pts, true);
    c.fill(&p, &Paint::solid(fill));
}

/// an elliptical arc as the browser draws it: `ctx.ellipse(cx,cy,rx,ry,0,a0,a1,ccw)` sampled finely.
/// `push` adds the points to a path; the first point is a moveTo, the rest lineTo.
fn arc_pts(cx: f64, cy: f64, rx: f64, ry: f64, a0: f64, a1: f64, ccw: bool) -> Vec<[f64; 2]> {
    let mut span = a1 - a0;
    if ccw && span > 0.0 { span -= std::f64::consts::PI * 2.0; }
    if !ccw && span < 0.0 { span += std::f64::consts::PI * 2.0; }
    let n = (((span.abs() / std::f64::consts::PI) * 48.0).ceil() as usize).max(8);
    (0..=n).map(|i| {
        let a = a0 + span * i as f64 / n as f64;
        [cx + a.cos() * rx, cy + a.sin() * ry]
    }).collect()
}

fn ellipse(c: &mut Canvas, x: f64, y: f64, rx: f64, ry: f64, fill: Rgba) {
    let pts = arc_pts(x, y, rx, ry, 0.0, std::f64::consts::PI * 2.0, false);
    poly_path(c, &pts[..pts.len() - 1], fill);
}

/// a path assembled from the same moveTo/lineTo/arc sequence the TypeScript uses
struct Pth { path: Path, started: bool }
impl Pth {
    fn new() -> Pth { Pth { path: Path::new(), started: false } }
    fn to(&mut self, p: [f64; 2]) {
        if self.started { self.path.line_to(p[0] as f32, p[1] as f32); }
        else { self.path.move_to(p[0] as f32, p[1] as f32); self.started = true; }
    }
    fn arc(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, a0: f64, a1: f64, ccw: bool) {
        for p in arc_pts(cx, cy, rx, ry, a0, a1, ccw) { self.to(p); }
    }
    fn close(&mut self) { if self.started { self.path.close(); } }
    fn fill(&mut self, c: &mut Canvas, col: Rgba) { self.close(); c.fill(&self.path, &Paint::solid(col)); }
    fn stroke(&mut self, c: &mut Canvas, w: f64, col: Rgba) { c.stroke(&self.path, w as f32, &Paint::solid(col)); }
}

/// tone for a vertical face with outward normal (nx, nz): +Z lit side ~0, +X dark side ~-0.22
fn side_tone(nx: f64, nz: f64) -> f64 { -0.11 - 0.11 * (nx - nz) }

pub fn draw_part(c: &mut Canvas, cam: &Cam, p: &Part, dy: f64, hair: f64) {
    let y0 = p.y0 * PLATE + dy;
    let y1 = (p.y0 + p.h) * PLATE + dy;
    let s = cam.s;
    let col = p.color.clone();
    if p.round {
        let (x, z) = (p.foot[0][0], p.foot[0][1]);
        cylinder(c, cam, (x + 0.5) * STUD, y0, y1, (z + 0.5) * STUD, STUD * 0.48, &col, hair);
        if p.studs { stud(c, cam, (x + 0.5) * STUD, y1, (z + 0.5) * STUD, &col, hair); }
        return;
    }
    let f: Vec<[f64; 2]> = p.foot.iter().map(|[x, z]| [x * STUD, z * STUD]).collect();
    let n = f.len();
    let seam = shade(&col, -0.45);
    let bev = shade(&col, 0.32);
    let mut faces: Vec<(Vec<[f64; 2]>, f64, [f64; 2], [f64; 2])> = Vec::new();
    for i in 0..n {
        let a = f[i];
        let b = f[(i + 1) % n];
        let (ex, ez) = (b[0] - a[0], b[1] - a[1]);
        let l = ex.hypot(ez);
        let (nx, nz) = (ez / l, -ex / l); // CCW from above: outward = (ez, -ex)
        if nx + nz <= 1e-6 { continue; }
        faces.push((vec![cam.p(a[0], y0, a[1]), cam.p(b[0], y0, b[1]), cam.p(b[0], y1, b[1]), cam.p(a[0], y1, a[1])], side_tone(nx, nz), a, b));
    }
    for (pts, t, _, _) in &faces {
        poly_path(c, pts, rgba_rgb(shade(&col, *t), p.alpha));
    }
    let top: Vec<[f64; 2]> = f.iter().map(|[x, z]| cam.p(*x, y1, *z)).collect();
    poly_path(c, &top, rgba_rgb(shade(&col, 0.1), p.alpha));
    // bevels: a light strip along every top edge that meets a visible side, and the vertical corners
    for (_, _, a, b) in &faces {
        let pa = cam.p(a[0], y1, a[1]);
        let pb = cam.p(b[0], y1, b[1]);
        let mut path = Path::new();
        path.move_to(pa[0] as f32, (pa[1] + 0.5 * s) as f32);
        path.line_to(pb[0] as f32, (pb[1] + 0.5 * s) as f32);
        c.stroke(&path, (0.9 * s).max(1.0) as f32, &Paint::solid(rgba_rgb(bev, p.alpha)));
    }
    for i in 0..faces.len() {
        for j in 0..faces.len() {
            if i != j && faces[i].3 == faces[j].2 {
                let q0 = cam.p(faces[i].3[0], y0, faces[i].3[1]);
                let q1 = cam.p(faces[i].3[0], y1, faces[i].3[1]);
                let mut path = Path::new();
                path.move_to(q0[0] as f32, q0[1] as f32);
                path.line_to(q1[0] as f32, q1[1] as f32);
                c.stroke(&path, (0.7 * s).max(1.0) as f32, &Paint::solid(rgba_rgb(shade(&col, faces[i].1 + 0.16), p.alpha)));
            }
        }
    }
    // seams: a dark hairline round the silhouette of the side faces
    for (pts, _, _, _) in &faces {
        let mut path = Path::new();
        path.move_to(pts[0][0] as f32, pts[0][1] as f32);
        path.line_to(pts[1][0] as f32, pts[1][1] as f32);
        path.move_to(pts[3][0] as f32, pts[3][1] as f32);
        path.line_to(pts[2][0] as f32, pts[2][1] as f32);
        c.stroke(&path, hair as f32, &Paint::solid(rgba_rgb(seam, p.alpha)));
    }
    if !faces.is_empty() {
        let fl = &faces[0];
        let la = &faces[faces.len() - 1];
        let mut path = Path::new();
        path.move_to(fl.0[0][0] as f32, fl.0[0][1] as f32);
        path.line_to(fl.0[3][0] as f32, fl.0[3][1] as f32);
        path.move_to(la.0[1][0] as f32, la.0[1][1] as f32);
        path.line_to(la.0[2][0] as f32, la.0[2][1] as f32);
        c.stroke(&path, hair as f32, &Paint::solid(rgba_rgb(seam, p.alpha)));
    }
    for cell in stud_cells(p) {
        let (x, z) = (cell[0], cell[1]);
        stud(c, cam, x * STUD, y1, z * STUD, &col, hair);
    }
}

/// a stud, exactly as the TypeScript builds it: soft shadow crescent on the top it stands on, then
/// a side split into lit and dark crescents, then the top ellipse, then the highlight crescent.
pub fn stud(c: &mut Canvas, cam: &Cam, x: f64, y: f64, z: f64, col: &str, hair: f64) {
    let s = cam.s;
    let r = STUD_R * s;
    let b = cam.p(x, y, z);
    let t = cam.p(x, y + STUD_H, z);
    let pi = std::f64::consts::PI;
    ellipse(c, b[0] + r * 0.35, b[1] + r * 0.12, r * 1.02, r * 0.52, rgba_rgb(shade(col, -0.2), 0.55));
    let mut pth = Pth::new();
    pth.arc(b[0], b[1], r, r / 2.0, 0.0, pi, false);
    pth.to([t[0] - r, t[1]]);
    pth.arc(t[0], t[1], r, r / 2.0, pi, 0.0, true);
    pth.fill(c, rgba_rgb(shade(col, -0.12), 1.0));
    let mut pth = Pth::new();
    pth.arc(b[0], b[1], r, r / 2.0, pi * 0.55, pi, false);
    pth.to([t[0] - r, t[1]]);
    pth.to([t[0] - r * 0.3, t[1] + r * 0.48]);
    pth.fill(c, rgba_rgb(shade(col, 0.02), 1.0));
    let mut pth = Pth::new();
    pth.arc(b[0], b[1], r, r / 2.0, 0.0, pi * 0.3, false);
    pth.to([t[0] + r * 0.62, t[1] + r * 0.4]);
    pth.to([t[0] + r, t[1]]);
    pth.fill(c, rgba_rgb(shade(col, -0.3), 1.0));
    ellipse(c, t[0], t[1], r, r / 2.0, rgba_rgb(shade(col, 0.14), 1.0));
    let mut pth = Pth::new();
    pth.arc(t[0], t[1], r * 0.82, r * 0.4, pi * 1.08, pi * 1.62, false);
    pth.stroke(c, (0.8 * s).max(1.0), rgba_rgb(shade(col, 0.5), 1.0));
    let mut pth = Pth::new();
    pth.arc(b[0], b[1], r, r / 2.0, 0.0, pi, false);
    pth.stroke(c, hair * 0.8, rgba_rgb(shade(col, -0.45), 0.5));
}

/// a 1x1 round: a cylinder with the same tone rule as the studs
pub fn cylinder(c: &mut Canvas, cam: &Cam, x: f64, y0: f64, y1: f64, z: f64, r_world: f64, col: &str, hair: f64) {
    let s = cam.s;
    let r = r_world * s;
    let b = cam.p(x, y0, z);
    let t = cam.p(x, y1, z);
    let pi = std::f64::consts::PI;
    let mut pth = Pth::new();
    pth.arc(b[0], b[1], r, r / 2.0, 0.0, pi, false);
    pth.to([t[0] - r, t[1]]);
    pth.arc(t[0], t[1], r, r / 2.0, pi, 0.0, true);
    pth.fill(c, rgba_rgb(shade(col, -0.11), 1.0));
    let mut pth = Pth::new();
    pth.arc(b[0], b[1], r, r / 2.0, pi * 0.6, pi, false);
    pth.to([t[0] - r, t[1]]);
    pth.to([t[0] - r * 0.35, t[1]]);
    pth.to([b[0] - r * 0.35, b[1] + r * 0.47]);
    pth.fill(c, rgba_rgb(shade(col, 0.0), 1.0));
    let mut pth = Pth::new();
    pth.arc(b[0], b[1], r, r / 2.0, 0.0, pi * 0.28, false);
    pth.to([t[0] + r * 0.6, t[1] + r * 0.4]);
    pth.to([t[0] + r, t[1]]);
    pth.fill(c, rgba_rgb(shade(col, -0.26), 1.0));
    let mut pth = Pth::new();
    pth.to([b[0] - r * 0.62, b[1] + r * 0.39]);
    pth.to([t[0] - r * 0.62, t[1] + r * 0.39]);
    pth.stroke(c, (0.8 * s).max(1.0), rgba_rgb(shade(col, 0.28), 1.0));
    ellipse(c, t[0], t[1], r, r / 2.0, rgba_rgb(shade(col, 0.1), 1.0));
    let mut pth = Pth::new();
    pth.arc(t[0], t[1], r * 0.92, r * 0.44, pi * 0.95, pi * 1.7, false);
    pth.stroke(c, (0.9 * s).max(1.0), rgba_rgb(shade(col, 0.34), 1.0));
    let mut pth = Pth::new();
    pth.arc(b[0], b[1], r, r / 2.0, 0.0, pi, false);
    pth.stroke(c, hair, rgba_rgb(shade(col, -0.45), 1.0));
}

/// B must be drawn after A if B is nearer along the first axis that separates them (X, then Z, then
/// Y). Only pairs whose screen boxes overlap get an edge. Kahn's sort, ties by build order.
pub fn order(parts: &[(Part, f64)], cam: &Cam) -> Vec<usize> {
    let n = parts.len();
    let bb: Vec<[f64; 6]> = parts.iter().map(|(p, dy)| aabb(p, *dy)).collect();
    let sb: Vec<[f64; 4]> = bb.iter().map(|b| {
        let (mut x0, mut x1, mut y0, mut y1) = (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
        for x in [b[0], b[1]] { for y in [b[4], b[5]] { for z in [b[2], b[3]] {
            let q = cam.p(x, y, z);
            x0 = x0.min(q[0]); x1 = x1.max(q[0]); y0 = y0.min(q[1]); y1 = y1.max(q[1]);
        }}}
        [x0, x1, y0, y1]
    }).collect();
    let mut after: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut indeg = vec![0usize; n];
    let e = 0.01;
    for i in 0..n {
        for j in (i + 1)..n {
            let (a, b) = (sb[i], sb[j]);
            if a[1] <= b[0] || b[1] <= a[0] || a[3] <= b[2] || b[3] <= a[2] { continue; }
            let (aa, bbb) = (bb[i], bb[j]);
            let mut front: Option<usize> = None;
            if aa[1] <= bbb[0] + e { front = Some(j); }
            else if bbb[1] <= aa[0] + e { front = Some(i); }
            else if aa[3] <= bbb[2] + e { front = Some(j); }
            else if bbb[3] <= aa[2] + e { front = Some(i); }
            else if aa[5] - STUD_H * if parts[i].0.studs { 1.0 } else { 0.0 } <= bbb[4] + e { front = Some(j); }
            else if bbb[5] - STUD_H * if parts[j].0.studs { 1.0 } else { 0.0 } <= aa[4] + e { front = Some(i); }
            if let Some(f) = front {
                let back = if f == i { j } else { i };
                after[back].push(f);
                indeg[f] += 1;
            }
        }
    }
    let mut out: Vec<usize> = Vec::new();
    let mut ready: Vec<usize> = (0..n).filter(|i| indeg[*i] == 0).collect();
    while out.len() < n {
        if ready.is_empty() {
            for i in 0..n {
                if indeg[i] > 0 && !out.contains(&i) { indeg[i] = 0; ready.push(i); break; }
            }
        }
        ready.sort();
        let k = ready.remove(0);
        out.push(k);
        for m in after[k].clone() { indeg[m] -= 1; if indeg[m] == 0 { ready.push(m); } }
    }
    out
}

/// THE DRIVER PLATE: what harness/toybrick/plate.ts draws. 720x1280.
pub fn plate(w: usize, h: usize, t: f32, probe: bool) -> Vec<u8> {
    let s = w as f64 / 720.0;
    let mut c = Canvas::new(w, h);
    c.scale(s as f32, s as f32);
    let bg = Path::rect(0.0, 0.0, 720.0, 1280.0);
    c.fill(&bg, &Paint::solid(rgba_rgb([243.0, 240.0, 232.0], 1.0)));
    let cam = Cam { s: 6.5, ox: 250.0, oy: 760.0 };
    let hair = 1.1 * cam.s;
    // a 2x4 baseplate brick, a 1x2 on top of it, a 1x1 round beside, a 2x2 slab behind
    let base = Part { id: 0, color: "#c91a09".into(), round: false, foot: vec![[0.0, 0.0], [2.0, 0.0], [2.0, 4.0], [0.0, 4.0]], y0: 0.0, h: 3.0, studs: true, alpha: 1.0 };
    let small = Part { id: 1, color: "#0055bf".into(), round: false, foot: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 2.0], [0.0, 2.0]], y0: 3.0, h: 3.0, studs: true, alpha: 1.0 };
    let round = Part { id: 2, color: "#f2cd37".into(), round: true, foot: vec![[2.0, 1.0]], y0: 0.0, h: 3.0, studs: true, alpha: 1.0 };
    let slab = Part { id: 3, color: "#237841".into(), round: false, foot: vec![[3.0, 0.0], [5.0, 0.0], [5.0, 2.0], [3.0, 2.0]], y0: 0.0, h: 1.0, studs: true, alpha: 1.0 };
    let parts = vec![(base, 0.0), (small, 0.0), (round, 0.0), (slab, 0.0)];
    for i in order(&parts, &cam) {
        draw_part(&mut c, &cam, &parts[i].0, parts[i].1, hair);
    }
    let _ = (t, probe);
    let mut rgb = vec![255u8; w * h * 3];
    c.compose_into(&mut rgb);
    rgb
}
