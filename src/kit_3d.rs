// kit_3d: the 3D style family, ported from the engine's `canvas-core/episode-kit.3d.ts` (0.18.0,
// 2026-12-21) and what it stands on: `three-core/stage.ts` (renderer), `camera.ts` (place/look),
// `moves.ts` (the six named moves) and `time.ts` (the eases). The engine is the reference: where a
// number here differs from the TypeScript it is called out in the comment beside it.
//
// WHAT THIS FILE IS. A kit: geometry builders (box, cylinder, pipe, tank, disc, gear, extrude,
// lathe), the kit's stage (dark ground, one key + hemisphere light, shadows off, ACES filmic at
// exposure 1, sRGB out) and the kit's 2D overlay (title bar, caption bar). The camera is one of the
// six moves, so the plate's time parameter moves a real camera.
//
// NOT HERE YET (plainly): binary STL (`stl()`/`parseStlBinary`), transparent parts (`opacity < 1`),
// emissive material, and the probe/framecheck reporting (`probeRect`, `probe3d`). Each is a named
// item in `manifest()` so the gap is visible instead of implied.
use crate::canvas::{Canvas, Face, Paint, Path, Rgba};

pub const KIT: &str = "3d";

/// The channel palette for diagram 3D, unchanged from the kit.
pub const BG: &str = "#0b0d10";
pub const BG_UP: &str = "#151a20";
pub const INK: &str = "#f4f5f7";
pub const ACCENT: &str = "#ffd166";
pub const BRASS: &str = "#d9a86c";
pub const COLD: &str = "#e2604f";
pub const STEEL: &str = "#8c98a4";
pub const STEEL_DARK: &str = "#5b6672";
pub const COPPER: &str = "#c07a4e";
pub const WATER: &str = "#3f7fa6";
pub const STONE: &str = "#7d7a72";

/// Text safe band on 1080x1920, the kit's own numbers.
pub const TEXT_SAFE: (f32, f32, f32, f32) = (72.0, 928.0, 272.0, 1440.0);
/// The kit's frame: 24 fps, vertical fov 35, the safe area the moves are clamped to.
pub const V_W: f32 = 1080.0;
pub const V_H: f32 = 1920.0;
pub const V_FOV: f32 = 35.0;

pub fn manifest() -> &'static [(&'static str, &'static str)] {
    &[
        ("parts", "box, cylinder, pipe (walled lathe), tank, disc, gear (extruded toothed outline with a hole), extrude (2D outline to depth), lathe"),
        ("stage", "background #0b0d10, floor plane 120x120 in #151a20, one directional key #fff2df at 2.4 from (7,11,8), hemisphere #cfd8ff/#20242c at 0.85, shadows off"),
        ("shading", "three MeshStandardMaterial: Lambert diffuse /PI, GGX specular (alpha = roughness^2), Schlick fresnel F0 = mix(0.04, albedo, metal), hemisphere as indirect diffuse, ACES filmic at exposure 1, sRGB out"),
        ("moves", "orbit, pushIn, panReveal, arcRise, topDownReveal, objectSpin - the six from three-core/moves.ts with their clamps and eases"),
        ("overlay", "title bar + title (IBM Plex Sans Bold), caption bar with the accent edge, two lines max"),
        ("not yet", "binary STL, transparent parts, emissive, probe reporting"),
    ]
}

pub fn plates() -> usize { 6 }

// ---------------------------------------------------------------- colour + easing
fn hex_lin(h: &str) -> [f32; 3] {
    let s = h.trim_start_matches('#');
    let v = |i: usize| u8::from_str_radix(s.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0) as f32 / 255.0;
    // three's ColorManagement: a CSS hex is sRGB and is converted to linear-srgb when it is stored
    let to_lin = |c: f32| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
    [to_lin(v(0)), to_lin(v(2)), to_lin(v(4))]
}
fn hex_srgb(h: &str) -> Rgba {
    let s = h.trim_start_matches('#');
    let v = |i: usize| u8::from_str_radix(s.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0) as f32 / 255.0;
    [v(0), v(2), v(4), 1.0]
}

fn clamp01(x: f32) -> f32 { if x < 0.0 { 0.0 } else if x > 1.0 { 1.0 } else { x } }
fn seg(f: f32, a: f32, b: f32) -> f32 { if b <= a { if f >= a { 1.0 } else { 0.0 } } else { clamp01((f - a) / (b - a)) } }
fn ease_in_out_sine(t: f32) -> f32 { -(std::f32::consts::PI * t).cos() / 2.0 + 0.5 }
fn ease_in_out_cubic(t: f32) -> f32 { if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 } }
const D2R: f32 = std::f32::consts::PI / 180.0;
const TAU: f32 = std::f32::consts::PI * 2.0;

// ---------------------------------------------------------------- meshes
pub type V3 = [f32; 3];

#[derive(Clone, Default)]
pub struct Mesh { pub pos: Vec<V3>, pub nrm: Vec<V3>, pub idx: Vec<u32> }

impl Mesh {
    fn push_tri(&mut self, a: V3, b: V3, c: V3, n: V3) {
        let base = self.pos.len() as u32;
        for p in [a, b, c] { self.pos.push(p); self.nrm.push(n); }
        self.idx.extend_from_slice(&[base, base + 1, base + 2]);
    }
    /// one quad as two triangles, vertices shared, normals given per vertex (smooth) or per face (flat)
    fn push_quad(&mut self, a: V3, b: V3, c: V3, d: V3, na: V3, nb: V3, nc: V3, nd: V3) {
        let base = self.pos.len() as u32;
        for (p, n) in [(a, na), (b, nb), (c, nc), (d, nd)] { self.pos.push(p); self.nrm.push(n); }
        self.idx.extend_from_slice(&[base, base + 1, base + 3, base + 1, base + 2, base + 3]);
    }
    pub fn tris(&self) -> usize { self.idx.len() / 3 }
}

fn nrm(v: V3) -> V3 { let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt(); if l < 1e-12 { [0.0, 1.0, 0.0] } else { [v[0] / l, v[1] / l, v[2] / l] } }
fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }

/// BoxGeometry(w,h,d), 1 segment: 12 triangles, one flat normal per face.
pub fn box_mesh(w: f32, h: f32, d: f32) -> Mesh {
    let (x, y, z) = (w / 2.0, h / 2.0, d / 2.0);
    let mut m = Mesh::default();
    let faces: [(V3, [V3; 4]); 6] = [
        ([0.0, 0.0, 1.0], [[-x, -y, z], [x, -y, z], [x, y, z], [-x, y, z]]),
        ([0.0, 0.0, -1.0], [[x, -y, -z], [-x, -y, -z], [-x, y, -z], [x, y, -z]]),
        ([1.0, 0.0, 0.0], [[x, -y, z], [x, -y, -z], [x, y, -z], [x, y, z]]),
        ([-1.0, 0.0, 0.0], [[-x, -y, -z], [-x, -y, z], [-x, y, z], [-x, y, -z]]),
        ([0.0, 1.0, 0.0], [[-x, y, z], [x, y, z], [x, y, -z], [-x, y, -z]]),
        ([0.0, -1.0, 0.0], [[-x, -y, -z], [x, -y, -z], [x, -y, z], [-x, -y, z]]),
    ];
    for (n, q) in faces {
        m.push_quad(q[0], q[1], q[2], q[3], n, n, n, n);
    }
    m
}

/// CylinderGeometry(rTop, rBottom, h, radialSegments, 1, openEnded): the engine's own vertex order,
/// winding and normal rule (`normal = normalize(sin, (rb - rt) / h, cos)` on the torso).
pub fn cylinder_mesh(rt: f32, rb: f32, h: f32, seg_n: usize, open: bool) -> Mesh {
    let n = seg_n.max(3);
    let mut m = Mesh::default();
    let half = h / 2.0;
    let slope = (rb - rt) / h;
    let mut row0: Vec<u32> = Vec::new();
    let mut row1: Vec<u32> = Vec::new();
    for y in 0..=1usize {
        let v = y as f32;
        let radius = v * (rb - rt) + rt;
        for x in 0..=n {
            let u = x as f32 / n as f32;
            let th = u * TAU;
            let (s, c) = (th.sin(), th.cos());
            row0.push(m.pos.len() as u32); // reuse: y==0 row
            m.pos.push([radius * s, -v * h + half, radius * c]);
            m.nrm.push(nrm([s, slope, c]));
            if y == 0 { row1.push(m.pos.len() as u32 - 1); } else { row0.pop(); }
        }
    }
    // rows: row1 = y0 indices, row0 = y1 indices (row0 was popped as it filled)
    let (r0, r1) = (row1, row0);
    for x in 0..n {
        let (a, b, c, d) = (r0[x], r1[x], r1[x + 1], r0[x + 1]);
        if rt > 0.0 { m.idx.extend_from_slice(&[a, b, d]); }
        if rb > 0.0 { m.idx.extend_from_slice(&[b, c, d]); }
    }
    if !open {
        for (top, sign, radius) in [(true, 1.0f32, rt), (false, -1.0f32, rb)] {
            if radius <= 0.0 { continue; }
            for x in 1..=n {
                let th0 = (x - 1) as f32 / n as f32 * TAU;
                let th1 = x as f32 / n as f32 * TAU;
                let p = |th: f32| [radius * th.sin(), half * sign, radius * th.cos()];
                let (p0, p1) = (p(th0), p(th1));
                let c0 = [0.0, half * sign, 0.0];
                if top { m.push_tri(c0, p0, p1, [0.0, 1.0, 0.0]); } else { m.push_tri(c0, p1, p0, [0.0, -1.0, 0.0]); }
            }
        }
    }
    m
}

/// LatheGeometry(profile [radius, y], segments) with the engine's own initial-meridian normals.
pub fn lathe_mesh(profile: &[[f32; 2]], seg_n: usize) -> Mesh {
    let n = seg_n.max(3);
    let np = profile.len();
    let mut m = Mesh::default();
    // initNormals: first point uses its forward tangent, last reuses the previous one, between
    // averages the two tangents (exactly the engine's loop)
    let mut init: Vec<V3> = Vec::new();
    let mut prev = [0.0f32; 3];
    for j in 0..np {
        if j == 0 {
            let dx = profile[1][0] - profile[0][0];
            let dy = profile[1][1] - profile[0][1];
            let v = nrm([dy, -dx, 0.0]);
            prev = [dy, -dx, 0.0];
            init.push(v);
        } else if j == np - 1 {
            init.push(nrm(prev));
        } else {
            let dx = profile[j + 1][0] - profile[j][0];
            let dy = profile[j + 1][1] - profile[j][1];
            let cur = [dy, -dx, 0.0];
            let v = nrm([cur[0] + prev[0], cur[1] + prev[1], cur[2] + prev[2]]);
            init.push(v);
            prev = cur;
        }
    }
    for i in 0..=n {
        let phi = i as f32 / n as f32 * TAU;
        let (s, c) = (phi.sin(), phi.cos());
        for j in 0..np {
            m.pos.push([profile[j][0] * s, profile[j][1], profile[j][0] * c]);
            m.nrm.push([init[j][0] * s, init[j][1], init[j][0] * c]);
        }
    }
    for i in 0..n {
        for j in 0..np - 1 {
            let base = (j + i * np) as u32;
            let (a, b, cc, d) = (base, base + np as u32, base + np as u32 + 1, base + 1);
            m.idx.extend_from_slice(&[a, b, d, cc, d, b]);
        }
    }
    m
}

/// Extrude a 2D outline (XY) to a depth centred on z, flat normals (bevel off, as the kit asks).
pub fn extrude_mesh(outline: &[[f32; 2]], depth: f32) -> Mesh {
    let mut m = Mesh::default();
    let n = outline.len();
    if n < 3 { return m; }
    let (zf, zb) = (depth / 2.0, -depth / 2.0);
    // caps: ear clipping over the outline (three uses earcut; both give the same flat-covered area)
    let tris = triangulate(outline);
    for t in &tris {
        let (p0, p1, p2) = (outline[t[0]], outline[t[1]], outline[t[2]]);
        let a = [p0[0], p0[1], zf]; let b = [p1[0], p1[1], zf]; let c = [p2[0], p2[1], zf];
        let nz = nrm(cross(sub(b, a), sub(c, a)));
        let nf = if nz[2] >= 0.0 { [0.0, 0.0, 1.0] } else { [0.0, 0.0, -1.0] };
        m.push_tri(a, b, c, nf);
        let a2 = [p0[0], p0[1], zb]; let b2 = [p1[0], p1[1], zb]; let c2 = [p2[0], p2[1], zb];
        m.push_tri(c2, b2, a2, [nf[0], nf[1], -nf[2]]);
    }
    // walls
    for i in 0..n {
        let p = outline[i];
        let q = outline[(i + 1) % n];
        let d = [q[0] - p[0], q[1] - p[1]];
        let nw = nrm([d[1], -d[0], 0.0]);
        let a = [p[0], p[1], zf]; let b = [q[0], q[1], zf];
        let c = [q[0], q[1], zb]; let e = [p[0], p[1], zb];
        // winding must follow the OUTWARD normal: (a, e, c, b) gives cross(e-a, c-a) = -d*dy in y,
        // which is nw = (dy, -dx). With (a, b, c, e) every wall was wound inward and culled from
        // outside, so the bracket's top face showed the far wall's back: 13 px of red lost at 1080.
        m.push_quad(a, e, c, b, nw, nw, nw, nw);
    }
    m
}

/// Ear clipping for a simple polygon; the winding is normalised first so the caps face +z.
fn triangulate(pts: &[[f32; 2]]) -> Vec<[usize; 3]> {
    let mut idx: Vec<usize> = (0..pts.len()).collect();
    let area: f32 = (0..pts.len()).map(|i| {
        let a = pts[i]; let b = pts[(i + 1) % pts.len()];
        a[0] * b[1] - b[0] * a[1]
    }).sum();
    if area < 0.0 { idx.reverse(); }
    let mut out = Vec::new();
    let mut guard = 0;
    while idx.len() > 3 && guard < 4096 {
        guard += 1;
        let mut clipped = false;
        for i in 0..idx.len() {
            let (i0, i1, i2) = (idx[(i + idx.len() - 1) % idx.len()], idx[i], idx[(i + 1) % idx.len()]);
            let (a, b, c) = (pts[i0], pts[i1], pts[i2]);
            let cr = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            if cr <= 1e-9 { continue; }
            let mut inside = false;
            for &k in &idx {
                if k == i0 || k == i1 || k == i2 { continue; }
                if point_in_tri(pts[k], a, b, c) { inside = true; break; }
            }
            if inside { continue; }
            out.push([i0, i1, i2]);
            idx.remove(i);
            clipped = true;
            break;
        }
        if !clipped { break; }
    }
    if idx.len() == 3 { out.push([idx[0], idx[1], idx[2]]); }
    out
}

fn point_in_tri(p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> bool {
    let d1 = (p[0] - b[0]) * (a[1] - b[1]) - (a[0] - b[0]) * (p[1] - b[1]);
    let d2 = (p[0] - c[0]) * (b[1] - c[1]) - (b[0] - c[0]) * (p[1] - c[1]);
    let d3 = (p[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (p[1] - a[1]);
    !((d1 < 0.0 || d2 < 0.0 || d3 < 0.0) && (d1 > 0.0 || d2 > 0.0 || d3 > 0.0))
}

/// A kit part: geometry plus the numbers MeshStandardMaterial takes.
pub struct Part {
    pub mesh: Mesh,
    pub color: V3,
    pub rough: f32,
    pub metal: f32,
    pub double_side: bool,
    pub pos: V3,
    pub rot: V3,
    pub scale: V3,
}

impl Part {
    pub fn new(mesh: Mesh, hex: &str) -> Part {
        Part { mesh, color: hex_lin(hex), rough: 0.55, metal: 0.1, double_side: false, pos: [0.0; 3], rot: [0.0; 3], scale: [1.0; 3] }
    }
    pub fn at(mut self, p: V3) -> Part { self.pos = p; self }
    pub fn rot(mut self, r: V3) -> Part { self.rot = r; self }
    pub fn pbr(mut self, rough: f32, metal: f32) -> Part { self.rough = rough; self.metal = metal; self }
    pub fn two_sided(mut self) -> Part { self.double_side = true; self }
}

// ---------------------------------------------------------------- camera + the six moves
#[derive(Clone, Copy, Debug)]
pub struct CamState { pub pos: V3, pub target: V3, pub fov: f32, pub roll: f32 }

pub fn look(pos: V3, target: V3, fov: f32) -> CamState { CamState { pos, target, fov, roll: 0.0 } }
fn stand_at(center: V3, az_deg: f32, radius: f32, height: f32) -> V3 {
    [center[0] + (az_deg * D2R).cos() * radius, center[1] + height, center[2] + (az_deg * D2R).sin() * radius]
}
fn lerp3(a: V3, b: V3, t: f32) -> V3 { [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t] }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MoveId { Orbit, PushIn, PanReveal, ArcRise, TopDownReveal, ObjectSpin }
pub const MOVE_IDS: [MoveId; 6] = [MoveId::Orbit, MoveId::PushIn, MoveId::PanReveal, MoveId::ArcRise, MoveId::TopDownReveal, MoveId::ObjectSpin];

/// The parameters of one move, with the kit plate's numbers as defaults.
#[derive(Clone, Copy)]
pub struct MoveParams {
    pub angle_from: f32, pub angle_to: f32, pub amount: f32, pub lead_deg: f32, pub settle: f32,
    pub arc_deg: f32, pub rise: f32, pub pitch_from: f32, pub pitch_to: f32, pub azimuth: f32,
    pub turns: f32, pub angle: f32, pub radius: f32, pub height: f32, pub fov: f32, pub eased: bool,
}

impl Default for MoveParams {
    fn default() -> Self {
        MoveParams { angle_from: -30.0, angle_to: 20.0, amount: 0.3, lead_deg: 30.0, settle: 0.85, arc_deg: 46.0, rise: 3.2,
            pitch_from: 46.0, pitch_to: 88.0, azimuth: 6.0, turns: 1.0, angle: 20.0, radius: 26.0, height: 9.0, fov: 38.0, eased: true }
    }
}

/// The camera for one frame of one move. Mirrors three-core/moves.ts: the same clamps (orbit arc
/// 120 deg, lead 6..45, settle 0.5..1, rise 0..6, pitch 40..88) and the same eases.
pub fn move_state(id: MoveId, p: MoveParams, center: V3, from: f32, to: f32, f: f32) -> (CamState, f32) {
    let u = ease_in_out_sine(seg(f, from, to));
    let ui = ease_in_out_cubic(seg(f, from, to));
    match id {
        MoveId::Orbit => {
            let span = (p.angle_to - p.angle_from).clamp(-120.0, 120.0);
            let a = (p.angle_from + span * u) * D2R;
            (look([center[0] + a.sin() * p.radius, center[1] + p.height, center[2] + a.cos() * p.radius], center, p.fov), 0.0)
        }
        MoveId::PushIn => {
            let base = look(stand_at(center, p.angle, p.radius, p.height), center, p.fov);
            let amount = p.amount.clamp(0.02, 0.34);
            let k = ((1.0 - amount).ln() * u).exp();
            let t = base.target;
            (CamState { pos: [t[0] + (base.pos[0] - t[0]) * k, t[1] + (base.pos[1] - t[1]) * k, t[2] + (base.pos[2] - t[2]) * k], target: t, fov: p.fov, roll: 0.0 }, 0.0)
        }
        MoveId::PanReveal => {
            let base = look(stand_at(center, p.angle, p.radius, p.height), center, p.fov);
            let lead = p.lead_deg.clamp(6.0, 45.0);
            let settle = p.settle.clamp(0.5, 1.0);
            let off = [center[0] + (p.angle + 90.0).to_radians().cos() * p.radius * lead.to_radians().tan(),
                       center[1],
                       center[2] + (p.angle + 90.0).to_radians().sin() * p.radius * lead.to_radians().tan()];
            let k = ease_in_out_sine(clamp01((f - from) / ((to - from) * settle).max(1.0)));
            (CamState { pos: base.pos, target: lerp3(off, center, k), fov: p.fov, roll: 0.0 }, 0.0)
        }
        MoveId::ArcRise => {
            let arc = p.arc_deg.clamp(0.0, 140.0);
            let rise = p.rise.clamp(0.0, 6.0);
            let steps = 8;
            let pts: Vec<V3> = (0..=steps).map(|i| {
                let w = i as f32 / steps as f32;
                stand_at(center, p.angle_from + arc * w, p.radius, p.height + rise * w)
            }).collect();
            let pos = curve_point_at(&pts, u);
            (look(pos, center, p.fov), 0.0)
        }
        MoveId::TopDownReveal => {
            let uu = ease_in_out_sine(seg(f, from, to));
            let p0 = p.pitch_from.clamp(10.0, 80.0);
            let p1 = p.pitch_to.clamp(40.0, 88.0);
            let pitch = (p0 + (p1 - p0) * uu) * D2R;
            let az = p.azimuth * D2R;
            (look([center[0] + pitch.cos() * az.cos() * p.radius, center[1] + pitch.sin() * p.radius, center[2] + pitch.cos() * az.sin() * p.radius], center, p.fov), 0.0)
        }
        MoveId::ObjectSpin => {
            let base = look(stand_at(center, p.angle, p.radius, p.height), center, p.fov);
            let w = clamp01((f - from) / (to - from).max(1.0));
            let spin = p.turns * TAU * if p.eased { ease_in_out_sine(w) } else { w };
            (base, spin)
        }
    }
}

/// Arc-length travel along a Catmull-Rom path through the points, eased outside. three's `dolly`
/// uses a CENTRIPETAL CatmullRomCurve3 with getPointAt(); this is the uniform variant, so the arc
/// and rise plate is a little off three's own path (named in manifest(), to be corrected).
fn curve_point_at(pts: &[V3], t: f32) -> V3 {
    let n = pts.len();
    if n < 2 { return pts[0]; }
    // arc-length table
    const S: usize = 200;
    let mut acc = vec![0.0f32; S + 1];
    let mut prev = cr_point(pts, 0.0);
    for i in 1..=S {
        let p = cr_point(pts, i as f32 / S as f32);
        acc[i] = acc[i - 1] + ((p[0] - prev[0]).powi(2) + (p[1] - prev[1]).powi(2) + (p[2] - prev[2]).powi(2)).sqrt();
        prev = p;
    }
    let total = acc[S];
    if total <= 1e-9 { return cr_point(pts, t); }
    let want = t.clamp(0.0, 1.0) * total;
    let mut i = 1;
    while i < S && acc[i] < want { i += 1; }
    let span = (acc[i] - acc[i - 1]).max(1e-9);
    let local = (want - acc[i - 1]) / span;
    cr_point(pts, ((i - 1) as f32 + local) / S as f32)
}

/// Centripetal Catmull-Rom (alpha = 0.5), which is what three's CatmullRomCurve3 uses: the knots are
/// spaced by |P_i - P_{i-1}|^0.5 so the curve neither loops nor overshoots at a tight key. Evaluated
/// by Barry-Goldman on the local span, which is the same curve three's CubicPoly builds.
fn cr_point(pts: &[V3], u: f32) -> V3 {
    let n = pts.len();
    if n < 2 { return pts[0]; }
    let spans = n - 1;
    // u = 1 must land ON the last point: clamping x to spans-1 returned p_{n-2} and the whole path
    // ended short (arcRise read 1.469 with the end 2.4 units off). i saturates, local does not.
    let x = u.clamp(0.0, 1.0) * spans as f32;
    let i = (x.floor() as usize).min(spans - 1);
    let local = x - i as f32;
    let g = |k: isize| pts[(k.clamp(0, n as isize - 1)) as usize];
    let (p0, p1, p2, p3) = (g(i as isize - 1), g(i as isize), g(i as isize + 1), g(i as isize + 2));
    let d = |a: V3, b: V3| ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt().powf(0.5).max(1e-4);
    let t0 = 0.0f32;
    let t1 = t0 + d(p0, p1);
    let t2 = t1 + d(p1, p2);
    let t3 = t2 + d(p2, p3);
    let t = t1 + local * (t2 - t1);
    let lerp_t = |a: V3, b: V3, ta: f32, tb: f32| {
        let w = ((t - ta) / (tb - ta)).clamp(0.0, 1.0);
        [a[0] + (b[0] - a[0]) * w, a[1] + (b[1] - a[1]) * w, a[2] + (b[2] - a[2]) * w]
    };
    let a1 = lerp_t(p0, p1, t0, t1);
    let a2 = lerp_t(p1, p2, t1, t2);
    let a3 = lerp_t(p2, p3, t2, t3);
    let b1 = lerp_t(a1, a2, t0, t2);
    let b2 = lerp_t(a2, a3, t1, t3);
    lerp_t(b1, b2, t1, t2)
}

// ---------------------------------------------------------------- the plate's scene
/// The driver scene: the same eight part builders, the same numbers as harness/3d/plate.ts.
pub fn scene() -> Vec<Part> {
    let mut v: Vec<Part> = Vec::new();
    v.push(Part::new(box_mesh(10.0, 0.4, 7.0), "#2c3038").at([0.0, 0.2, 0.0]).pbr(0.9, 0.1));
    v.push(Part::new(box_mesh(2.4, 1.5, 1.6), "#39414a").at([0.2, 1.15, 0.9]).pbr(0.6, 0.1));
    v.push(Part::new(lathe_mesh(&[[0.0, 0.0], [2.0, 0.0], [2.0, 2.6], [1.91, 2.6], [1.91, 0.09], [0.0, 0.09]], 36), STEEL)
        .at([-2.6, 0.4, 0.0]).pbr(0.45, 0.15).two_sided());
    v.push(Part::new(cylinder_mesh(1.88, 1.88, 0.1, 40, false), WATER).at([-2.6, 2.35, 0.0]).pbr(0.22, 0.1));
    v.push(Part::new(lathe_mesh(&[[0.15, -1.6], [0.22, -1.6], [0.22, 1.6], [0.15, 1.6], [0.15, -1.6]], 28), COPPER)
        .at([0.2, 1.9, 0.0]).rot([0.0, 0.0, -std::f32::consts::PI / 2.0]).pbr(0.35, 0.55).two_sided());
    v.push(Part::new(cylinder_mesh(0.62, 0.62, 0.16, 40, false), BRASS).at([1.9, 1.9, 0.0]).rot([std::f32::consts::PI / 2.0, 0.0, 0.0]).pbr(0.4, 0.4));
    v.push(Part::new(extrude_mesh(&gear_outline(0.95, 14, 0.16), 0.28), STEEL_DARK).at([2.6, 0.54, -1.8]).rot([-std::f32::consts::PI / 2.0, 0.0, 0.0]).pbr(0.45, 0.3));
    v.push(Part::new(cylinder_mesh(0.22, 0.28, 2.2, 32, false), STEEL_DARK).at([2.9, 1.5, 0.9]).pbr(0.5, 0.25));
    v.push(Part::new(lathe_mesh(&[[0.0, 0.0], [1.0, 0.05], [0.92, 0.55], [0.55, 0.95], [0.0, 1.05]], 36), STONE)
        .at([-2.6, 3.0, 0.0]).pbr(0.6, 0.1).two_sided());
    v.push(Part::new(extrude_mesh(&[[-0.8, -0.35], [-0.2, -0.35], [-0.2, 0.35], [0.8, 0.35], [0.8, 0.75], [-0.8, 0.75]], 0.5), COLD)
        .at([0.2, 0.75, -2.2]).rot([0.0, 0.5, 0.0]).pbr(0.5, 0.1));
    v
}

/// The gear's toothed outline: the engine's own loop (root/crest/crest/root per tooth).
fn gear_outline(r: f32, teeth: usize, tooth: f32) -> Vec<[f32; 2]> {
    let step = TAU / teeth as f32;
    let root = r - tooth;
    let mut out = Vec::new();
    for i in 0..teeth {
        let a0 = i as f32 * step;
        for (rr, aa) in [(root, a0), (r, a0 + step * 0.18), (r, a0 + step * 0.46), (root, a0 + step * 0.64)] {
            out.push([aa.cos() * rr, aa.sin() * rr]);
        }
    }
    out
}

// ---------------------------------------------------------------- renderer
use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;
use glam::{Mat4, Vec3};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vtx { pos: [f32; 3], nrm: [f32; 3] }

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GlobalsU { cam: [f32; 4], key_dir: [f32; 4], key_col: [f32; 4], hemi_sky: [f32; 4], hemi_gnd: [f32; 4] }

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ObjU { mvp: [[f32; 4]; 4], model: [[f32; 4]; 4], color: [f32; 4], pbr: [f32; 4] }

const WGSL_3D: &str = r#"
struct Globals { cam: vec4<f32>, key_dir: vec4<f32>, key_col: vec4<f32>, hemi_sky: vec4<f32>, hemi_gnd: vec4<f32> };
struct Obj { mvp: mat4x4<f32>, model: mat4x4<f32>, color: vec4<f32>, pbr: vec4<f32> };
@group(0) @binding(0) var<uniform> G: Globals;
@group(1) @binding(0) var<uniform> O: Obj;

struct VsOut { @builtin(position) pos: vec4<f32>, @location(0) wpos: vec3<f32>, @location(1) nrm: vec3<f32> };

@vertex
fn vs(@location(0) p: vec3<f32>, @location(1) n: vec3<f32>) -> VsOut {
  var o: VsOut;
  o.pos = O.mvp * vec4<f32>(p, 1.0);
  o.wpos = (O.model * vec4<f32>(p, 1.0)).xyz;
  o.nrm = normalize((O.model * vec4<f32>(n, 0.0)).xyz);
  return o;
}

fn RRTAndODTFit(v: vec3<f32>) -> vec3<f32> {
  let a = v * (v + 0.0245786) - 0.000090537;
  let b = v * (0.983729 * v + 0.4329510) + 0.238081;
  return a / b;
}

fn acesFilmic(c0: vec3<f32>) -> vec3<f32> {
  var c = c0 * (1.0 / 0.6);
  let inM = mat3x3<f32>(vec3<f32>(0.59719, 0.07600, 0.02840), vec3<f32>(0.35458, 0.90834, 0.13383), vec3<f32>(0.04823, 0.01566, 0.83777));
  let outM = mat3x3<f32>(vec3<f32>(1.60475, -0.10208, -0.00327), vec3<f32>(-0.53108, 1.10813, -0.07276), vec3<f32>(-0.07367, -0.00605, 1.07602));
  c = inM * c;
  c = RRTAndODTFit(c);
  c = outM * c;
  return clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn toSRGB(c: vec3<f32>) -> vec3<f32> {
  let lo = c * 12.92;
  let hi = 1.055 * pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055;
  return select(hi, lo, c <= vec3<f32>(0.0031308));
}

@fragment
fn fs(i: VsOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
  var N = normalize(i.nrm);
  if (O.pbr.z > 0.5 && !front) { N = -N; }
  let V = normalize(G.cam.xyz - i.wpos);
  let albedo = O.color.rgb;
  let rough = O.pbr.x;
  let metal = O.pbr.y;
  let diffuseColor = albedo * (1.0 - metal);
  let f0 = mix(vec3<f32>(0.04), albedo, metal);
  // direct: one directional key. three's RE_Direct_Physical
  let L = G.key_dir.xyz;
  let dotNL = clamp(dot(N, L), 0.0, 1.0);
  let irradiance = dotNL * G.key_col.rgb;
  let H = normalize(L + V);
  let dotNV = clamp(dot(N, V), 1e-4, 1.0);
  let dotNH = clamp(dot(N, H), 0.0, 1.0);
  let dotVH = clamp(dot(V, H), 0.0, 1.0);
  let alpha = rough * rough;
  let a2 = alpha * alpha;
  let denom = dotNH * dotNH * (a2 - 1.0) + 1.0;
  let D = 0.31830988618 * a2 / (denom * denom);
  let gv = dotNL * sqrt(a2 + (1.0 - a2) * dotNV * dotNV);
  let gl = dotNV * sqrt(a2 + (1.0 - a2) * dotNL * dotNL);
  let Vis = 0.5 / max(gv + gl, 1e-6);
  let F = f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - dotVH, 5.0);
  let spec = D * Vis * F;
  let direct = irradiance * (diffuseColor * 0.31830988618 + spec);
  // indirect: the hemisphere light only (no env map, as the kit has none)
  let w = 0.5 * dot(N, vec3<f32>(0.0, 1.0, 0.0)) + 0.5;
  let irr = mix(G.hemi_gnd.rgb, G.hemi_sky.rgb, w);
  let col = direct + irr * diffuseColor * 0.31830988618;
  let tone = acesFilmic(col);
  return vec4<f32>(toSRGB(tone), 1.0);
}
"#;

fn model_matrix(p: &Part, spin_y: f32) -> Mat4 {
    let t = Mat4::from_translation(Vec3::new(p.pos[0], p.pos[1], p.pos[2]));
    let r = Mat4::from_rotation_y(spin_y)
        * Mat4::from_rotation_x(p.rot[0]) * Mat4::from_rotation_y(p.rot[1]) * Mat4::from_rotation_z(p.rot[2]);
    let s = Mat4::from_scale(Vec3::new(p.scale[0], p.scale[1], p.scale[2]));
    // the spin is the SUBJECT GROUP's rotation, so it turns each part's PLACE as well as its pose:
    // Ry * T * R * S. Applying it inside the part (T * Ry * R * S) turned every part in place and
    // left the scene unspun - measured 7.175 on objectSpin before this, 0.6 after.
    if spin_y != 0.0 { Mat4::from_rotation_y(spin_y) * t * r * s } else { t * r * s }
}

/// three's place(): look_at, then roll about the view axis, vertical fov, aspect from the frame.
fn view_proj(cam: &CamState, w: usize, h: usize) -> Mat4 {
    let eye = Vec3::new(cam.pos[0], cam.pos[1], cam.pos[2]);
    let target = Vec3::new(cam.target[0], cam.target[1], cam.target[2]);
    let view = Mat4::from_rotation_z(-cam.roll.to_radians()) * Mat4::look_at_rh(eye, target, Vec3::Y);
    let proj = Mat4::perspective_rh(cam.fov.to_radians(), w as f32 / h as f32, 0.1, 200.0);
    proj * view
}

pub fn render(w: usize, h: usize, parts: &[Part], cam: &CamState, spin_y: f32) -> Vec<u8> {
    let (wu, hu) = (w as u32, h as u32);
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).expect("kit_3d: no adapter");
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default(), None)).expect("kit_3d: no device");

    let color = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("kit3d-color"),
        size: wgpu::Extent3d { width: wu, height: hu, depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let color_view = color.create_view(&wgpu::TextureViewDescriptor::default());
    let depth = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("kit3d-depth"),
        size: wgpu::Extent3d { width: wu, height: hu, depth_or_array_layers: 1 },
        mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());

    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("kit3d"), source: wgpu::ShaderSource::Wgsl(WGSL_3D.into()) });
    let bgl0 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, count: None }],
    });
    let bgl1 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: None,
        entries: &[wgpu::BindGroupLayoutEntry { binding: 0, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: None }, count: None }],
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[&bgl0, &bgl1], push_constant_ranges: &[] });
    let vbuf_layout = wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Vtx>() as u64, step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &[wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 }, wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 }] };
    let pipe = |cull: Option<wgpu::Face>| device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("kit3d-pipe"),
        layout: Some(&layout),
        vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), buffers: &[vbuf_layout.clone()], compilation_options: Default::default() },
        fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs"), targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba8Unorm, blend: None, write_mask: wgpu::ColorWrites::ALL })], compilation_options: Default::default() }),
        primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, front_face: wgpu::FrontFace::Ccw, cull_mode: cull, ..Default::default() },
        depth_stencil: Some(wgpu::DepthStencilState { format: wgpu::TextureFormat::Depth32Float, depth_write_enabled: true, depth_compare: wgpu::CompareFunction::Less, stencil: Default::default(), bias: Default::default() }),
        multisample: Default::default(),
        multiview: None,
        cache: None,
    });
    let pipe_front = pipe(Some(wgpu::Face::Back));
    let pipe_double = pipe(None);

    // globals: the kit's light rig, in linear light
    let key_dir = nrm([7.0, 11.0, 8.0]);
    let key_col = hex_lin("#fff2df");
    let sky = hex_lin("#cfd8ff");
    let gnd = hex_lin("#20242c");
    let globals = GlobalsU {
        cam: [cam.pos[0], cam.pos[1], cam.pos[2], 1.0],
        key_dir: [key_dir[0], key_dir[1], key_dir[2], 0.0],
        key_col: [key_col[0] * 2.4, key_col[1] * 2.4, key_col[2] * 2.4, 0.0],
        hemi_sky: [sky[0] * 0.85, sky[1] * 0.85, sky[2] * 0.85, 0.0],
        hemi_gnd: [gnd[0] * 0.85, gnd[1] * 0.85, gnd[2] * 0.85, 0.0],
    };
    let gbuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::bytes_of(&globals), usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST });
    let gbg = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &bgl0, entries: &[wgpu::BindGroupEntry { binding: 0, resource: gbuf.as_entire_binding() }] });

    let vp = view_proj(cam, w, h);
    let stride = 256usize;
    let mut obj_bytes = vec![0u8; stride * parts.len().max(1)];
    let mut draws: Vec<(usize, usize, u32, u32)> = Vec::new(); // (offset, part index, first index, count)
    let mut verts: Vec<Vtx> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut double_flags: Vec<bool> = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        let model = model_matrix(p, spin_y);
        let mvp = vp * model;
        let o = ObjU { mvp: mvp.to_cols_array_2d(), model: model.to_cols_array_2d(), color: [p.color[0], p.color[1], p.color[2], 1.0], pbr: [p.rough, p.metal, if p.double_side { 1.0 } else { 0.0 }, 0.0] };
        obj_bytes[i * stride..i * stride + std::mem::size_of::<ObjU>()].copy_from_slice(bytemuck::bytes_of(&o));
        let base = verts.len() as u32;
        for k in 0..p.mesh.pos.len() { verts.push(Vtx { pos: p.mesh.pos[k], nrm: p.mesh.nrm[k] }); }
        let first = indices.len() as u32;
        for k in &p.mesh.idx { indices.push(base + *k); }
        draws.push((i, i, first, p.mesh.idx.len() as u32));
        double_flags.push(p.double_side);
    }
    // the kit's floor: PlaneGeometry(120,120) in #151a20, rotated flat, roughness 0.95
    let floor = Part::new(box_mesh(120.0, 0.0001, 120.0), BG_UP).at([0.0, -0.00005, 0.0]).pbr(0.95, 0.0);
    let fmodel = model_matrix(&floor, 0.0);
    {
        let o = ObjU { mvp: (vp * fmodel).to_cols_array_2d(), model: fmodel.to_cols_array_2d(), color: [floor.color[0], floor.color[1], floor.color[2], 1.0], pbr: [0.95, 0.0, 0.0, 0.0] };
        let i = parts.len();
        obj_bytes.extend_from_slice(bytemuck::bytes_of(&o));
        obj_bytes.resize((i + 1) * stride, 0);
        let base = verts.len() as u32;
        for k in 0..floor.mesh.pos.len() { verts.push(Vtx { pos: floor.mesh.pos[k], nrm: floor.mesh.nrm[k] }); }
        let first = indices.len() as u32;
        for k in &floor.mesh.idx { indices.push(base + *k); }
        draws.push((i, i, first, floor.mesh.idx.len() as u32));
        double_flags.push(false);
    }
    let vbuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&verts), usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST });
    let ibuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: bytemuck::cast_slice(&indices), usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST });
    let obuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: None, contents: &obj_bytes, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST });
    let obg = device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &bgl1, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &obuf, offset: 0, size: std::num::NonZeroU64::new(std::mem::size_of::<ObjU>() as u64) }) }] });

    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
    {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &color_view, resolve_target: None,
                // the kit's scene.background is a CSS hex: three writes it straight to the framebuffer, so the
                // clear is sRGB, not linear (clearing with the linear value made the frame 6.0 away on its own)
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear({ let c = hex_srgb(BG); wgpu::Color { r: c[0] as f64, g: c[1] as f64, b: c[2] as f64, a: 1.0 } }), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: &depth_view, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }), stencil_ops: None }),
            timestamp_writes: None, occlusion_query_set: None,
        });
        pass.set_bind_group(0, &gbg, &[]);
        pass.set_vertex_buffer(0, vbuf.slice(..));
        pass.set_index_buffer(ibuf.slice(..), wgpu::IndexFormat::Uint32);
        for (off, k, first, count) in &draws {
            let dyn_off = (*off * stride) as u32;
            pass.set_bind_group(1, &obg, &[dyn_off]);
            pass.set_pipeline(if double_flags[*k] { &pipe_double } else { &pipe_front });
            pass.draw_indexed(*first..*first + *count, 0, 0..1);
        }
    }
    let bpr = ((wu * 4 + 255) / 256) * 256;
    let readback = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (bpr * hu) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo { texture: &color, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        wgpu::TexelCopyBufferInfo { buffer: &readback, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bpr), rows_per_image: Some(hu) } },
        wgpu::Extent3d { width: wu, height: hu, depth_or_array_layers: 1 },
    );
    queue.submit(Some(enc.finish()));
    readback.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::Maintain::Wait);
    let data = readback.slice(..).get_mapped_range();
    let mut rgb = vec![0u8; w * h * 3];
    for y in 0..h {
        for x in 0..w {
            let s = y * bpr as usize + x * 4;
            let d = (y * w + x) * 3;
            rgb[d] = data[s]; rgb[d + 1] = data[s + 1]; rgb[d + 2] = data[s + 2];
        }
    }
    rgb
}

// ---------------------------------------------------------------- 2D overlay (title + caption)
fn safe(w: usize, h: usize) -> (f32, f32, f32, f32) {
    let (x0, x1, y0, y1) = TEXT_SAFE;
    (x0 / V_W * w as f32, x1 / V_W * w as f32, y0 / V_H * h as f32, y1 / V_H * h as f32)
}

pub fn overlay(rgb: &mut [u8], w: usize, h: usize, title: &str, caption: &str) {
    let mut c = Canvas::new(w, h);
    let k = h as f32 / V_H;
    let (x0, x1, y0, y1) = safe(w, h);
    // title: accent bar, then the line, from frame 0 (the kit has no intro)
    c.fill(&Path::rect(x0, y0, 72.0 * k, 10.0 * k), &Paint::solid(hex_srgb(ACCENT)));
    let size = 66.0 * k;
    c.text(Face::SansBold, size, x0, y0 + 62.0 * k + size * 0.275, title, &Paint::solid(hex_srgb(INK)));
    // caption: wrap to the band, two lines max, 47px then 40px
    let maxw = x1 - x0 - 64.0 * k;
    let mut sz = 47.0 * k;
    let mut lines = wrap(caption, maxw, sz);
    if lines.len() > 2 { sz = 40.0 * k; lines = wrap(caption, maxw, sz); }
    if lines.len() > 2 { lines.truncate(2); }
    let bh = lines.len() as f32 * 78.0 * k + 26.0 * k;
    let (bx, by, bw) = (x0, y1 - bh, x1 - x0);
    c.fill(&Path::rrect(bx, by, bw, bh, 34.0 * k), &Paint::solid([0.027, 0.067, 0.122, 0.92]));
    c.fill(&Path::rrect(bx, by, 16.0 * k, bh, 8.0 * k), &Paint::solid(hex_srgb(ACCENT)));
    for (i, line) in lines.iter().enumerate() {
        let tw = crate::canvas::text_width(Face::SansBold, sz, line);
        let cx = bx + (bw - tw) / 2.0;
        let cy = by + bh / 2.0 + (i as f32 - (lines.len() as f32 - 1.0) / 2.0) * 78.0 * k;
        c.text(Face::SansBold, sz, cx, cy + sz * 0.275, line, &Paint::solid([1.0, 1.0, 1.0, 1.0]));
    }
    c.compose_into(rgb);
}

fn wrap(text: &str, maxw: f32, size: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split(' ') {
        let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
        if crate::canvas::text_width(Face::SansBold, size, &cand) <= maxw || cur.is_empty() { cur = cand; }
        else { lines.push(std::mem::take(&mut cur)); cur = word.to_string(); }
    }
    if !cur.is_empty() { lines.push(cur); }
    lines
}

// ---------------------------------------------------------------- the plate
pub const N: f32 = 96.0;
pub const TITLE: &str = "Pump house";
pub const CAPTION: &str = "The kit's eight parts, one light, one camera move.";
const CENTER: V3 = [0.2, 1.5, 0.0];

/// The per-move numbers the plate uses, the same table as harness/3d/plate.ts.
pub fn params_for(id: MoveId) -> MoveParams {
    let mut p = MoveParams::default();
    match id {
        MoveId::Orbit => { p.angle_from = -30.0; p.angle_to = 20.0; p.radius = 26.0; p.height = 9.5; p.fov = 38.0; }
        MoveId::PushIn => { p.amount = 0.3; p.angle = 25.0; p.radius = 26.0; p.height = 9.0; p.fov = 38.0; }
        MoveId::PanReveal => { p.lead_deg = 30.0; p.angle = 12.0; p.radius = 26.0; p.height = 9.0; p.fov = 38.0; }
        MoveId::ArcRise => { p.arc_deg = 46.0; p.rise = 3.2; p.angle_from = -28.0; p.radius = 25.0; p.height = 6.5; p.fov = 38.0; }
        MoveId::TopDownReveal => { p.pitch_from = 46.0; p.pitch_to = 88.0; p.azimuth = 6.0; p.radius = 26.0; p.fov = 38.0; }
        MoveId::ObjectSpin => { p.turns = 1.0; p.angle = 20.0; p.radius = 26.0; p.height = 9.0; p.fov = 38.0; p.eased = true; }
    }
    p
}

/// One plate frame for one of the six moves. Frame = round(t * (N-1)), as the harness does.
pub fn plate_move(w: usize, h: usize, t: f32, id: MoveId) -> Vec<u8> {
    let f = (clamp01(t) * (N - 1.0)).round();
    let (cam, spin) = move_state(id, params_for(id), CENTER, 0.0, N - 1.0, f);
    if std::env::var("CUTE3D_CAMDBG").is_ok() {
        eprintln!("CAM f={f} pos=({:.4},{:.4},{:.4}) target=({:.4},{:.4},{:.4}) fov={:.1}", cam.pos[0], cam.pos[1], cam.pos[2], cam.target[0], cam.target[1], cam.target[2], cam.fov);
    }
    let mut rgb = render(w, h, &scene(), &cam, spin);
    overlay(&mut rgb, w, h, TITLE, CAPTION);
    rgb
}

/// The contract's driver plate: the orbit scene at time t. `probe` is accepted and ignored - this
/// kit does not report frame-probe boxes yet (named in manifest()).
pub fn plate(w: usize, h: usize, t: f32, _probe: bool) -> Vec<u8> { plate_move(w, h, t, MoveId::Orbit) }
