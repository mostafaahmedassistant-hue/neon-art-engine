//! The engine's Python pre-render gates, as subcommands of the renderer.
//!
//! The Python gates (`check.py`, `visibility_gate.py`, `style_gate.py`) live in a
//! browser: they have no renderer, so they infer the frame from the DOM — hide an
//! object, screenshot the canvas twice, diff, read `getBoundingClientRect`. This
//! module owns the renderer, so it measures the frame that was actually produced:
//!
//!   visibility  actor rendered with/without, changed pixels = what a viewer sees
//!               (the same metric as `visibility_gate.py`: |diff| > 12 per channel,
//!               percent of frame, `min` default 0.5). Beside it an actor-ID buffer
//!               (each actor a flat unique colour, no lighting) gives the per-actor
//!               pixel count and separates off-frame from hidden-behind-others from
//!               partly covered.
//!   occlusion   the face zone of the subject: how much of it changes when the
//!               subject is hidden (the Python rule, >= 35%), which actor covers it,
//!               and the frame diff against the same frame rendered without that
//!               occluder — stricter than testing colours inside a rectangle.
//!   ground      each actor's lowest mesh vertex transformed to world space, reported
//!               as a millimetre gap to the ground plane, plus bbox interpenetration.
//!   loop        first vs last frame, stated threshold.
//!   style       palette checked against the rendered pixel colours of each actor's
//!               own pixels (hue/saturation, tolerance + coverage threshold), and
//!               proportions from the ID buffer's bounding boxes.
//!   text        overflow from the text crate's metrics, contrast as the mean
//!               luminance of the pixels actually behind each glyph run.
//!
//! Where a gate stays approximate it says so in its own output (`approximate`), and
//! every rule prints the number it measured, not only pass/fail.
//!
//! Usage (after the renderer's normal arguments):
//!   cute3d-render gate check                 all suites
//!   cute3d-render gate visibility occlusion  named suites
//!   ... --checks <story-dir|file.json>       engine checks.json + check_config.json
//!   ... --json                               machine-readable report
//!   ... --t <seconds>                        frame time (default: CUTE3D_T)
//!   ... --out <dir>                          write proof_sheet.png / id_frame.png
//!
//! Exit status: 0 when no error-severity rule failed, 1 otherwise.

use crate::{
    box_mesh, capsule_mesh, circle_mesh_arc, cone_mesh, cyl_mesh, lathe_mesh, orient, rbox_mesh,
    sphere_mesh, torus_mesh, Globals, Node, ObjU, Prim, Scene, Vtx, PAPER_TORSO, W, H,
};
use glam::{Mat3, Mat4, Vec3};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use wgpu::util::DeviceExt;

// ---------------------------------------------------------------- small JSON

/// Just enough JSON for `checks.json` / `check_config.json`: objects, arrays,
/// strings, numbers, bools, null. Nothing here needs the rest of the spec.
#[derive(Clone, Debug)]
enum J {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(Vec<(String, J)>),
}

impl J {
    fn get(&self, k: &str) -> Option<&J> {
        match self {
            J::Obj(m) => m.iter().find(|(key, _)| key == k).map(|(_, v)| v),
            _ => None,
        }
    }
    fn arr(&self) -> &[J] {
        match self {
            J::Arr(a) => a,
            _ => &[],
        }
    }
    fn num(&self) -> f64 {
        match self {
            J::Num(n) => *n,
            _ => 0.0,
        }
    }
    fn f(&self) -> f32 {
        self.num() as f32
    }
    fn s(&self) -> &str {
        match self {
            J::Str(s) => s,
            _ => "",
        }
    }
    fn b(&self) -> bool {
        matches!(self, J::Bool(true))
    }
    fn strings(&self) -> Vec<String> {
        self.arr().iter().map(|v| v.s().to_string()).filter(|s| !s.is_empty()).collect()
    }
}

fn jparse(src: &str) -> Result<J, String> {
    let b: Vec<char> = src.chars().collect();
    let mut i = 0usize;
    fn ws(b: &[char], i: &mut usize) {
        while *i < b.len() && (b[*i] == ' ' || b[*i] == '\n' || b[*i] == '\r' || b[*i] == '\t') {
            *i += 1;
        }
    }
    fn val(b: &[char], i: &mut usize) -> Result<J, String> {
        ws(b, i);
        if *i >= b.len() {
            return Err("unexpected end".into());
        }
        match b[*i] {
            '{' => {
                *i += 1;
                let mut m = Vec::new();
                loop {
                    ws(b, i);
                    if *i < b.len() && b[*i] == '}' {
                        *i += 1;
                        break;
                    }
                    let k = match val(b, i)? {
                        J::Str(s) => s,
                        _ => return Err("object key must be a string".into()),
                    };
                    ws(b, i);
                    if *i < b.len() && b[*i] == ':' {
                        *i += 1;
                    }
                    let v = val(b, i)?;
                    m.push((k, v));
                    ws(b, i);
                    if *i < b.len() && b[*i] == ',' {
                        *i += 1;
                    }
                }
                Ok(J::Obj(m))
            }
            '[' => {
                *i += 1;
                let mut a = Vec::new();
                loop {
                    ws(b, i);
                    if *i < b.len() && b[*i] == ']' {
                        *i += 1;
                        break;
                    }
                    a.push(val(b, i)?);
                    ws(b, i);
                    if *i < b.len() && b[*i] == ',' {
                        *i += 1;
                    }
                }
                Ok(J::Arr(a))
            }
            '"' => {
                *i += 1;
                let mut s = String::new();
                while *i < b.len() && b[*i] != '"' {
                    if b[*i] == '\\' && *i + 1 < b.len() {
                        *i += 1;
                        match b[*i] {
                            'n' => s.push('\n'),
                            't' => s.push('\t'),
                            'r' => s.push('\r'),
                            'u' => {
                                let h: String = b[*i + 1..(*i + 5).min(b.len())].iter().collect();
                                if let Ok(cp) = u32::from_str_radix(&h, 16) {
                                    if let Some(c) = char::from_u32(cp) {
                                        s.push(c);
                                    }
                                    *i += 4;
                                }
                            }
                            c => s.push(c),
                        }
                    } else {
                        s.push(b[*i]);
                    }
                    *i += 1;
                }
                *i += 1;
                Ok(J::Str(s))
            }
            't' => {
                *i += 4;
                Ok(J::Bool(true))
            }
            'f' => {
                *i += 5;
                Ok(J::Bool(false))
            }
            'n' => {
                *i += 4;
                Ok(J::Null)
            }
            _ => {
                let start = *i;
                while *i < b.len()
                    && (b[*i] == '-' || b[*i] == '+' || b[*i] == '.' || b[*i] == 'e' || b[*i] == 'E' || b[*i].is_ascii_digit())
                {
                    *i += 1;
                }
                let t: String = b[start..*i].iter().collect();
                t.parse::<f64>().map(J::Num).map_err(|_| format!("bad number {t:?}"))
            }
        }
    }
    let v = val(&b, &mut i)?;
    Ok(v)
}

// ---------------------------------------------------------------- report

#[derive(Clone, Debug)]
pub struct Rule {
    pub suite: &'static str,
    pub rule: String,
    pub subject: String,
    pub pass: bool,
    /// "error" fails the gate, "warn"/"info" are measured and reported only
    pub severity: &'static str,
    pub detail: String,
}

struct Report {
    rules: Vec<Rule>,
    approximate: Vec<String>,
    notes: Vec<String>,
}

impl Report {
    fn new() -> Report {
        Report { rules: Vec::new(), approximate: Vec::new(), notes: Vec::new() }
    }
    fn push(&mut self, suite: &'static str, rule: impl Into<String>, subject: String, pass: bool, sev: &'static str, detail: String) {
        self.rules.push(Rule { suite, rule: rule.into(), subject, pass, severity: sev, detail });
    }
    fn fails(&self) -> Vec<&Rule> {
        self.rules.iter().filter(|r| !r.pass && r.severity == "error").collect()
    }
    fn json(&self) -> String {
        let mut s = String::from("{\"pass\":");
        s.push_str(if self.fails().is_empty() { "true" } else { "false" });
        s.push_str(",\"rules\":[");
        for (i, r) in self.rules.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            let _ = write!(
                s,
                "{{\"suite\":{},\"rule\":{},\"subject\":{},\"pass\":{},\"severity\":{},\"detail\":{}}}",
                jstr(r.suite),
                jstr(&r.rule),
                jstr(&r.subject),
                r.pass,
                jstr(r.severity),
                jstr(&r.detail)
            );
        }
        s.push_str("],\"approximate\":[");
        for (i, a) in self.approximate.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            s.push_str(&jstr(a));
        }
        s.push_str("],\"notes\":[");
        for (i, a) in self.notes.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            s.push_str(&jstr(a));
        }
        s.push_str("]}");
        s
    }
}

fn jstr(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(o, "\\u{:04x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

// ---------------------------------------------------------------- style + scenes

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Style {
    Chibi,
    Paper,
    Blocky,
}

fn style() -> Style {
    if std::env::var("CUTE3D_BLOCKY").is_ok() {
        Style::Blocky
    } else if std::env::var("CUTE3D_PAPER").is_ok() {
        Style::Paper
    } else {
        Style::Chibi
    }
}

/// Rebuild the scene the way `main()` selects it, at another frame time.
/// Mirrors main()'s selection; `t` reaches the scene through the same environment
/// variables main() reads, which is the only channel the scene builders have.
fn build_scene(t: Option<f32>) -> Scene {
    if let Some(t) = t {
        std::env::set_var("CUTE3D_T", format!("{t}"));
        if std::env::var("CUTE3D_WALK").is_ok() {
            std::env::set_var("CUTE3D_WALK", format!("{t}"));
        }
    }
    let blocky = std::env::var("CUTE3D_BLOCKY").is_ok();
    let paper = std::env::var("CUTE3D_PAPER").is_ok();
    if crate::props::enabled() {
        crate::props::scene()
    } else if blocky {
        crate::blocky_scene()
    } else if paper {
        crate::paper_scene()
    } else {
        crate::test_scene()
    }
}

// ---------------------------------------------------------------- meshes

/// The renderer's shared vertex/index buffers, one draw range per node. Same mesh
/// generators and same winding fix as main(), so the gates measure the geometry the
/// production frame is built from.
fn mesh_for(node: &Node) -> (Vec<Vtx>, Vec<u32>) {
    match node.prim {
        Prim::Sphere => {
            let th = if node.params[1] > 0.0 { node.params[1] } else { std::f32::consts::PI };
            sphere_mesh(node.params[0], 24, 18, th)
        }
        Prim::Box => box_mesh(node.params[0], node.params[1], node.params[2]),
        Prim::Capsule => capsule_mesh(node.params[0], node.params[1], 6, 18),
        Prim::Cone => {
            let seg = if node.params[2] > 0.0 { node.params[2] as u32 } else { 28 };
            cone_mesh(node.params[0], node.params[1], seg)
        }
        Prim::Torus => {
            let arc = if node.params[2] > 0.0 { node.params[2] } else { 2.0 * std::f32::consts::PI };
            torus_mesh(node.params[0], node.params[1], 36, 10, arc)
        }
        Prim::RBox => rbox_mesh(node.params[0], node.params[1], node.params[2], node.params[3]),
        Prim::Cyl => cyl_mesh(node.params[0], node.params[1], node.params[2], node.params[3] as u32),
        Prim::Lathe => lathe_mesh(PAPER_TORSO, 32),
        Prim::Circle => {
            let len = if node.params[2] > 0.0 { node.params[2] } else { 2.0 * std::f32::consts::PI };
            circle_mesh_arc(node.params[0], 48, node.params[1], len)
        }
    }
}

/// The renderer's shared vertex/index buffers, one draw range per node. Same mesh
/// generators and same winding fix as main(), so the gates measure the geometry the
/// production frame is built from.
fn build_meshes(scene: &Scene) -> (Vec<Vtx>, Vec<u32>, Vec<(u32, u32, usize)>) {
    let mut verts: Vec<Vtx> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut draws: Vec<(u32, u32, usize)> = Vec::new();
    for node in &scene.nodes {
        let (v, mut i) = mesh_for(node);
        let base = verts.len() as u32;
        orient(&v, &mut i);
        let first = indices.len() as u32;
        indices.extend(i.iter().map(|x| x + base));
        draws.push((first, i.len() as u32, draws.len()));
        verts.extend(v);
    }
    (verts, indices, draws)
}

/// The renderer's light and camera uniforms, mirrored from main(). The frame-match
/// self-check below is what catches this drifting away from main().
fn globals_for(scene: &Scene, st: Style) -> Globals {
    let view = Mat4::from_rotation_z(scene.roll) * Mat4::look_at_rh(scene.cam_pos, scene.cam_look, Vec3::Y);
    let proj = Mat4::perspective_rh(scene.fov_deg.to_radians(), W as f32 / H as f32, 0.1, 120.0);
    let view_proj = proj * view;
    let blocky = st == Style::Blocky;
    let paper = st == Style::Paper;
    let sun_dir = if blocky {
        Vec3::new(3.0, 8.0, 9.0).normalize()
    } else if paper {
        Vec3::new(-4.0, 10.0, 7.0).normalize()
    } else {
        Vec3::new(5.0, 9.0, 7.0).normalize()
    };
    let light_view = Mat4::look_at_rh(sun_dir * 20.0, Vec3::ZERO, Vec3::Y);
    let raw_proj = if blocky {
        Mat4::orthographic_rh(-11.0, 11.0, -8.0, 12.0, 0.1, 45.0)
    } else {
        Mat4::orthographic_rh(-8.0, 8.0, -7.0, 9.0, 0.1, 32.0)
    };
    let zremap = Mat4::from_cols(
        glam::Vec4::new(1.0, 0.0, 0.0, 0.0),
        glam::Vec4::new(0.0, 1.0, 0.0, 0.0),
        glam::Vec4::new(0.0, 0.0, 0.5, 0.0),
        glam::Vec4::new(0.0, 0.0, 0.5, 1.0),
    );
    let light_vp = zremap * raw_proj * light_view;
    Globals {
        view_proj: view_proj.to_cols_array_2d(),
        light_view_proj: light_vp.to_cols_array_2d(),
        cam_pos: [scene.cam_pos.x, scene.cam_pos.y, scene.cam_pos.z, 1.0],
        sun_dir: [-sun_dir.x, -sun_dir.y, -sun_dir.z, 0.0],
        sun_col: if blocky {
            [1.0, 0.745, 0.437, 1.9]
        } else if paper {
            [1.0, 0.906, 0.717, 0.85]
        } else {
            [1.0, 0.888, 0.687, 2.4]
        },
        fill_dir: [6.0, -3.0, -5.0, 0.0],
        fill_col: if blocky {
            [1.0, 1.0, 1.0, 0.75]
        } else if paper {
            [0.0, 0.0, 0.0, 0.0]
        } else {
            [1.0, 0.694, 0.789, 0.55]
        },
        sky: if blocky {
            [1.0, 0.921, 0.812, 1.9]
        } else if paper {
            [2.45, 2.45, 2.45, 0.0]
        } else {
            [0.687, 0.897, 1.0, 0.0]
        },
        ground: if blocky { [0.694, 0.474, 0.318, 0.0] } else { [1.0, 0.767, 0.523, 0.0] },
        exposure: if blocky {
            1.08
        } else if paper {
            1.0
        } else {
            1.12
        },
        mode: if blocky {
            2.0
        } else if paper {
            1.0
        } else {
            0.0
        },
        _gap: [0.0; 2],
        pad: [0.0; 4],
    }
}

// ---------------------------------------------------------------- actors

/// One actor: the nodes a viewer reads as one thing. The Python gates read
/// `window.__actors` (the story declares them); a Rust scene declares none, so they
/// are inferred from the scene graph: nodes whose world-space bounds touch belong to
/// the same actor. This is stated in the gate's own output.
#[derive(Clone, Debug)]
pub struct Actor {
    pub id: u16,
    pub name: String,
    pub nodes: Vec<usize>,
    pub min: Vec3,
    pub max: Vec3,
    /// every node unlit (rough < 0): decals, signs, flat text planes
    pub unlit: bool,
}

fn node_world_bounds(node: &Node, verts: &[Vtx]) -> (Vec3, Vec3) {
    let m = node.xf.matrix();
    let mut mn = Vec3::splat(f32::INFINITY);
    let mut mx = Vec3::splat(f32::NEG_INFINITY);
    for v in verts {
        let p = m.transform_point3(Vec3::new(v.pos[0], v.pos[1], v.pos[2]));
        mn = mn.min(p);
        mx = mx.max(p);
    }
    if !mn.is_finite() || !mx.is_finite() {
        return (node.xf.t, node.xf.t);
    }
    (mn, mx)
}

fn aabb_touch(a: (Vec3, Vec3), b: (Vec3, Vec3), eps: f32) -> bool {
    (a.0.x - eps <= b.1.x && b.0.x - eps <= a.1.x)
        && (a.0.y - eps <= b.1.y && b.0.y - eps <= a.1.y)
        && (a.0.z - eps <= b.1.z && b.0.z - eps <= a.1.z)
}

/// Actors: the ground slab(s) first (top within 5 cm of the ground plane and much
/// wider than the median node), then connected clusters of everything else.
fn actors(scene: &Scene, ground_y: f32) -> (Vec<Actor>, Vec<(Vec3, Vec3)>, Vec<Vec<Vtx>>) {
    // A story that declares its actors wins over any inference: those names are what the
    // story means by "the character", and the Python gates read exactly that (`window.__actors`).
    let _declared = !scene.actor_map.is_empty();
    let mut per_node: Vec<Vec<Vtx>> = Vec::new();
    let mut bounds: Vec<(Vec3, Vec3)> = Vec::new();
    for node in &scene.nodes {
        let (mut v, mut i) = mesh_for(node);
        orient(&v, &mut i);
        bounds.push(node_world_bounds(node, &v));
        per_node.push(v);
    }
    // A story that declares its actors wins outright: those names are what the story means by
    // "the character", and the Python gates read exactly that (`window.__actors`). Any node the
    // map does not name is set dressing and is reported as ground.
    if !scene.actor_map.is_empty() {
        let mut out: Vec<Actor> = Vec::new();
        let mut claimed = vec![false; scene.nodes.len()];
        let mut id: u16 = 1;
        for (name, nodes) in &scene.actor_map {
            if nodes.is_empty() { continue; }
            let (mut mn, mut mx) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
            let mut unlit = true;
            for &i in nodes {
                if i >= bounds.len() { continue; }
                mn = mn.min(bounds[i].0);
                mx = mx.max(bounds[i].1);
                unlit &= scene.nodes[i].rough < 0.0;
                claimed[i] = true;
            }
            out.push(Actor { id, name: name.clone(), nodes: nodes.clone(), min: mn, max: mx, unlit });
            id += 1;
        }
        let rest: Vec<usize> = (0..scene.nodes.len()).filter(|i| !claimed[*i]).collect();
        if !rest.is_empty() {
            let (mut mn, mut mx) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
            for &i in &rest {
                mn = mn.min(bounds[i].0);
                mx = mx.max(bounds[i].1);
            }
            out.push(Actor { id, name: "ground".to_string(), nodes: rest, min: mn, max: mx, unlit: false });
        }
        return (out, bounds, per_node);
    }
    let area = |b: (Vec3, Vec3)| ((b.1.x - b.0.x).abs() * (b.1.z - b.0.z).abs()).max(0.0);
    let mut areas: Vec<f32> = bounds.iter().map(|b| area(*b)).collect();
    areas.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let median = areas.get(areas.len() / 2).copied().unwrap_or(0.0);
    let mut ground: Vec<usize> = Vec::new();
    for (i, b) in bounds.iter().enumerate() {
        let top = b.1.y;
        if (top - ground_y).abs() < 0.05 && area(*b) > (median * 4.0).max(1.0) {
            ground.push(i);
        }
    }
    // union-find over the non-ground nodes
    let n = scene.nodes.len();
    let mut parent: Vec<usize> = (0..n).collect();
    fn find(p: &mut Vec<usize>, x: usize) -> usize {
        let mut r = x;
        while p[r] != r {
            r = p[r];
        }
        let mut c = x;
        while p[c] != r {
            let nx = p[c];
            p[c] = r;
            c = nx;
        }
        r
    }
    let is_ground = |i: usize| ground.contains(&i);
    for i in 0..n {
        if is_ground(i) {
            continue;
        }
        for j in (i + 1)..n {
            if is_ground(j) {
                continue;
            }
            if aabb_touch(bounds[i], bounds[j], 0.02) {
                let (a, b) = (find(&mut parent, i), find(&mut parent, j));
                if a != b {
                    parent[a] = b;
                }
            }
        }
    }
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..n {
        if is_ground(i) {
            groups.insert(usize::MAX - i, vec![i]);
        } else {
            let r = find(&mut parent, i);
            groups.entry(r).or_default().push(i);
        }
    }
    let mut out: Vec<Actor> = Vec::new();
    let mut id: u16 = 1;
    for (_k, nodes) in groups {
        let mut mn = Vec3::splat(f32::INFINITY);
        let mut mx = Vec3::splat(f32::NEG_INFINITY);
        let mut unlit = true;
        for i in &nodes {
            mn = mn.min(bounds[*i].0);
            mx = mx.max(bounds[*i].1);
            unlit &= scene.nodes[*i].rough < 0.0;
        }
        let g = nodes.len() == 1 && is_ground(nodes[0]);
        out.push(Actor {
            id,
            name: if g { "ground".to_string() } else { format!("actor{id}") },
            nodes,
            min: mn,
            max: mx,
            unlit,
        });
        id += 1;
    }
    // name the actor nearest the camera's look point "subject"
    let mut best = usize::MAX;
    let mut best_d = f32::INFINITY;
    for (i, a) in out.iter().enumerate() {
        if a.name == "ground" {
            continue;
        }
        let c = (a.min + a.max) * 0.5;
        let d = c.distance(scene.cam_look);
        if d < best_d {
            best_d = d;
            best = i;
        }
    }
    if best != usize::MAX {
        out[best].name = "subject".to_string();
    }
    (out, bounds, per_node)
}

// ---------------------------------------------------------------- the gate rig

/// A second, independent renderer instance: the gates render their own frames
/// (beauty with and without each actor, an actor-ID buffer, a frame at another
/// time) through the renderer's own shader and mesh code. `frame_match` below
/// proves the gate's frame is the production frame, so this cannot drift silently.
pub struct Rig {
    device: wgpu::Device,
    queue: wgpu::Queue,
    globals_layout: wgpu::BindGroupLayout,
    uniform_only: wgpu::BindGroupLayout,
    obj_layout: wgpu::BindGroupLayout,
    id_g_layout: wgpu::BindGroupLayout,
    id_o_layout: wgpu::BindGroupLayout,
    color_pipe: wgpu::RenderPipeline,
    shadow_pipe: wgpu::RenderPipeline,
    sky_pipe: wgpu::RenderPipeline,
    id_pipe: wgpu::RenderPipeline,
}

const WGSL_ID: &str = r#"
struct IdG { view_proj: mat4x4<f32> };
@group(0) @binding(0) var<uniform> G: IdG;
struct IdO { model: mat4x4<f32>, color: vec4<f32> };
@group(1) @binding(0) var<uniform> O: IdO;

@vertex
fn vs(@location(0) pos: vec3<f32>) -> @builtin(position) vec4<f32> {
  return G.view_proj * O.model * vec4<f32>(pos, 1.0);
}

@fragment
fn fs() -> @location(0) vec4<f32> { return O.color; }
"#;

const WGSL_SKY: &str = crate::WGSL_SKY;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct IdG {
    view_proj: [[f32; 4]; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct IdO {
    model: [[f32; 4]; 4],
    color: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct SkyU {
    c0: [f32; 4],
    c1: [f32; 4],
    c2: [f32; 4],
    c3: [f32; 4],
    p: [f32; 4],
}

fn vtx_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Vtx>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &[
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
        ],
    }
}

impl Rig {
    pub fn new() -> Rig {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
            .expect("gates: no adapter");
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default(), None))
            .expect("gates: no device");

        let uniform_entry = |vis: wgpu::ShaderStages| wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: vis,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("gates-globals"),
            entries: &[
                uniform_entry(wgpu::ShaderStages::VERTEX_FRAGMENT),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        });
        let uniform_only = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("gates-globals-uniform"),
            entries: &[uniform_entry(wgpu::ShaderStages::VERTEX_FRAGMENT)],
        });
        let obj_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("gates-obj"),
            entries: &[uniform_entry(wgpu::ShaderStages::VERTEX_FRAGMENT)],
        });
        let id_g_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("gates-id-g"),
            entries: &[uniform_entry(wgpu::ShaderStages::VERTEX)],
        });
        let id_o_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("gates-id-o"),
            entries: &[uniform_entry(wgpu::ShaderStages::VERTEX_FRAGMENT)],
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("gates-beauty"),
            source: wgpu::ShaderSource::Wgsl(crate::WGSL.into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("gates-pipe-layout"),
            bind_group_layouts: &[&globals_layout, &obj_layout],
            push_constant_ranges: &[],
        });
        let color_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("gates-color"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                buffers: &[vtx_layout()],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                cull_mode: Some(wgpu::Face::Back),
                front_face: wgpu::FrontFace::Ccw,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("gates-shadow-layout"),
            bind_group_layouts: &[&uniform_only, &obj_layout],
            push_constant_ranges: &[],
        });
        let shadow_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("gates-shadow"),
            layout: Some(&shadow_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_shadow"),
                buffers: &[vtx_layout()],
                compilation_options: Default::default(),
            },
            fragment: None,
            primitive: wgpu::PrimitiveState {
                cull_mode: Some(wgpu::Face::Back),
                front_face: wgpu::FrontFace::Ccw,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: Default::default(),
                bias: wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 },
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let sky_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("gates-sky"),
            source: wgpu::ShaderSource::Wgsl(WGSL_SKY.into()),
        });
        let sky_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("gates-sky-layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let sky_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("gates-sky-pipe-layout"),
            bind_group_layouts: &[&sky_layout],
            push_constant_ranges: &[],
        });
        let sky_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("gates-sky"),
            layout: Some(&sky_pl),
            vertex: wgpu::VertexState {
                module: &sky_module,
                entry_point: Some("vs_sky"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &sky_module,
                entry_point: Some("fs_sky"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::Always,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });
        let id_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("gates-id"),
            source: wgpu::ShaderSource::Wgsl(WGSL_ID.into()),
        });
        let id_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("gates-id-layout"),
            bind_group_layouts: &[&id_g_layout, &id_o_layout],
            push_constant_ranges: &[],
        });
        let id_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("gates-id"),
            layout: Some(&id_pl),
            vertex: wgpu::VertexState {
                module: &id_module,
                entry_point: Some("vs"),
                buffers: &[vtx_layout()],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &id_module,
                entry_point: Some("fs"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                cull_mode: Some(wgpu::Face::Back),
                front_face: wgpu::FrontFace::Ccw,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        });

        Rig {
            device,
            queue,
            globals_layout,
            uniform_only,
            obj_layout,
            id_g_layout,
            id_o_layout,
            color_pipe,
            shadow_pipe,
            sky_pipe,
            id_pipe,
        }
    }

    fn readback_rgb(&self, tex: &wgpu::Texture) -> Vec<u8> {
        let bpr = ((W * 4 + 255) / 256) * 256;
        let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("gates-readback"),
            size: (bpr * H) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("gates-copy") });
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo {
                buffer: &buf,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bpr), rows_per_image: Some(H) },
            },
            wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
        );
        self.queue.submit(Some(enc.finish()));
        buf.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::Maintain::Wait);
        let data = buf.slice(..).get_mapped_range();
        let mut out = vec![0u8; (W * H * 4) as usize];
        for y in 0..H as usize {
            let s = y * bpr as usize;
            out[y * (W as usize) * 4..(y * W as usize + W as usize) * 4].copy_from_slice(&data[s..s + (W as usize) * 4]);
        }
        out
    }

    fn color_target(&self) -> (wgpu::Texture, wgpu::TextureView) {
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("gates-color"),
            size: wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        (tex, view)
    }

    fn depth_target(&self) -> wgpu::TextureView {
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("gates-depth"),
            size: wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        tex.create_view(&wgpu::TextureViewDescriptor::default())
    }

    /// The beauty frame of `scene`, 3D only (no text overlay, no post): the pixels
    /// the production renderer produced before the overlay was composited.
    pub fn beauty(&self, scene: &Scene, st: Style) -> Vec<u8> {
        let (verts, indices, draws) = build_meshes(scene);
        let vbuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("gates-verts"),
            contents: bytemuck::cast_slice(&verts),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let ibuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("gates-idx"),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        let globals = globals_for(scene, st);
        let gbuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("gates-globals"),
            contents: bytemuck::bytes_of(&globals),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let (shadow_tex, shadow_view) = {
            let tex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("gates-shadow"),
                size: wgpu::Extent3d { width: 2048, height: 2048, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let v = tex.create_view(&wgpu::TextureViewDescriptor::default());
            (tex, v)
        };
        let _ = &shadow_tex;
        let sampler = self.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("gates-shadow-smp"),
            compare: Some(wgpu::CompareFunction::LessEqual),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let globals_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("gates-globals-bg"),
            layout: &self.globals_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: gbuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&shadow_view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
            ],
        });
        let globals_bg_u = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("gates-globals-u"),
            layout: &self.uniform_only,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: gbuf.as_entire_binding() }],
        });
        let mut obj_bgs = Vec::new();
        for n in &scene.nodes {
            let m = n.xf.matrix();
            let nm = Mat3::from_mat4(m).inverse().transpose();
            let c = crate::srgb_to_linear(n.color);
            let u = ObjU {
                model: m.to_cols_array_2d(),
                normal_mat: Mat4::from_mat3(nm).to_cols_array_2d(),
                albedo: [c.x, c.y, c.z, 1.0],
                rough: n.rough,
                _pad: [0.0; 7],
            };
            let b = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("gates-obj"),
                contents: bytemuck::bytes_of(&u),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            obj_bgs.push(self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("gates-obj-bg"),
                layout: &self.obj_layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: b.as_entire_binding() }],
            }));
        }
        // sky: the same four stops main() draws
        let hex = |v: u32| {
            [
                ((v >> 16) & 255) as f32 / 255.0,
                ((v >> 8) & 255) as f32 / 255.0,
                (v & 255) as f32 / 255.0,
                1.0,
            ]
        };
        let sky_u = if st == Style::Paper {
            SkyU { c0: hex(0x80a892), c1: hex(0x80a892), c2: hex(0x80a892), c3: hex(0x80a892), p: [0.0, 0.34, 0.62, 1.0] }
        } else {
            SkyU { c0: hex(0xaee7ff), c1: hex(0xcdeffd), c2: hex(0xfff3d6), c3: hex(0xdff6ff), p: [0.0, 0.34, 0.62, 1.0] }
        };
        let sky_buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("gates-sky-u"),
            contents: bytemuck::bytes_of(&sky_u),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let sky_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("gates-sky-bg"),
            layout: &self.sky_pipe.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: sky_buf.as_entire_binding() }],
        });
        let (color_tex, color_view) = self.color_target();
        let depth_view = self.depth_target();
        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("gates-enc") });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("gates-shadow-pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &shadow_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.shadow_pipe);
            pass.set_bind_group(0, &globals_bg_u, &[]);
            pass.set_vertex_buffer(0, vbuf.slice(..));
            pass.set_index_buffer(ibuf.slice(..), wgpu::IndexFormat::Uint32);
            for (first, count, k) in &draws {
                if !scene.nodes[*k].casts {
                    continue;
                }
                pass.set_bind_group(1, &obj_bgs[*k], &[]);
                pass.draw_indexed(*first..first + count, 0, 0..1);
            }
        }
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("gates-color-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.847, g: 0.953, b: 1.0, a: 1.0 }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.sky_pipe);
            pass.set_bind_group(0, &sky_bg, &[]);
            pass.draw(0..3, 0..1);
            pass.set_pipeline(&self.color_pipe);
            pass.set_bind_group(0, &globals_bg, &[]);
            pass.set_vertex_buffer(0, vbuf.slice(..));
            pass.set_index_buffer(ibuf.slice(..), wgpu::IndexFormat::Uint32);
            for (first, count, k) in &draws {
                pass.set_bind_group(1, &obj_bgs[*k], &[]);
                pass.draw_indexed(*first..first + count, 0, 0..1);
            }
        }
        self.queue.submit(Some(enc.finish()));
        let rgba = self.readback_rgb(&color_tex);
        let mut rgb = vec![0u8; (W * H * 3) as usize];
        for i in 0..(W * H) as usize {
            rgb[i * 3] = rgba[i * 4];
            rgb[i * 3 + 1] = rgba[i * 4 + 1];
            rgb[i * 3 + 2] = rgba[i * 4 + 2];
        }
        rgb
    }

    /// The actor-ID buffer: every actor a flat unique colour, no lighting, no shadow.
    /// `actor_of[node]` is the actor id, 0 to leave a node out of the pass.
    pub fn id_buffer(&self, scene: &Scene, actor_of: &[u16]) -> Vec<u16> {
        let (verts, indices, draws) = build_meshes(scene);
        let vbuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("gates-id-verts"),
            contents: bytemuck::cast_slice(&verts),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let ibuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("gates-id-idx"),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        let g = IdG { view_proj: globals_for(scene, style()).view_proj };
        let gbuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("gates-id-g"),
            contents: bytemuck::bytes_of(&g),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let gbg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("gates-id-gbg"),
            layout: &self.id_g_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: gbuf.as_entire_binding() }],
        });
        let mut obgs = Vec::new();
        for (k, n) in scene.nodes.iter().enumerate() {
            let a = actor_of.get(k).copied().unwrap_or(0);
            let u = IdO {
                model: n.xf.matrix().to_cols_array_2d(),
                color: [((a & 0xff) as f32) / 255.0, ((a >> 8) as f32) / 255.0, 0.0, 1.0],
            };
            let b = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("gates-id-o"),
                contents: bytemuck::bytes_of(&u),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            obgs.push(self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("gates-id-obg"),
                layout: &self.id_o_layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: b.as_entire_binding() }],
            }));
        }
        let (color_tex, color_view) = self.color_target();
        let depth_view = self.depth_target();
        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("gates-id-enc") });
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("gates-id-pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_view,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.id_pipe);
            pass.set_bind_group(0, &gbg, &[]);
            pass.set_vertex_buffer(0, vbuf.slice(..));
            pass.set_index_buffer(ibuf.slice(..), wgpu::IndexFormat::Uint32);
            for (first, count, k) in &draws {
                if actor_of.get(*k).copied().unwrap_or(0) == 0 {
                    continue;
                }
                pass.set_bind_group(1, &obgs[*k], &[]);
                pass.draw_indexed(*first..first + count, 0, 0..1);
            }
        }
        self.queue.submit(Some(enc.finish()));
        let rgba = self.readback_rgb(&color_tex);
        (0..(W * H) as usize).map(|i| rgba[i * 4] as u16 | ((rgba[i * 4 + 1] as u16) << 8)).collect()
    }
}

fn copy_node(n: &Node) -> Node {
    Node { prim: n.prim, xf: n.xf, color: n.color, rough: n.rough, casts: n.casts, params: n.params }
}

fn scene_without(scene: &Scene, drop: &[bool]) -> Scene {
    Scene {
        nodes: scene.nodes.iter().enumerate().filter(|(i, _)| !drop[*i]).map(|(_, n)| copy_node(n)).collect(),
        cam_pos: scene.cam_pos,
        cam_look: scene.cam_look,
        fov_deg: scene.fov_deg,
        roll: scene.roll,
        actor_map: scene.actor_map.clone(),
        walk_limbs: Vec::new(),
    }
}

// ---------------------------------------------------------------- the frame

/// What the renderer produced at one time: the 3D frame, the frame with the text
/// overlay composited (what production writes), the node-ID buffer, and the pixels
/// the overlay actually painted.
pub struct Prod {
    pub t: f32,
    pub beauty: Vec<u8>,
    pub rgb: Vec<u8>,
    pub id: Vec<u16>,
    pub overlay: Vec<u8>,
    pub overlay_alpha: Vec<u8>,
    pub overlay_mask: Vec<bool>,
}

fn lum(rgb: [u8; 3]) -> f32 {
    let f = |v: u8| {
        let s = v as f32 / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * f(rgb[0]) + 0.7152 * f(rgb[1]) + 0.0722 * f(rgb[2])
}

fn hue_sat(rgb: [u8; 3]) -> (f32, f32, f32) {
    let (r, g, b) = (rgb[0] as f32 / 255.0, rgb[1] as f32 / 255.0, rgb[2] as f32 / 255.0);
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let d = mx - mn;
    let s = if mx <= 0.0 { 0.0 } else { d / mx };
    let h = if d <= 0.0 {
        0.0
    } else if mx == r {
        60.0 * (((g - b) / d) % 6.0)
    } else if mx == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    (if h < 0.0 { h + 360.0 } else { h }, s, mx)
}

fn hue_delta(a: f32, b: f32) -> f32 {
    let d = (a - b).abs() % 360.0;
    d.min(360.0 - d)
}

fn px3(buf: &[u8], i: usize) -> [u8; 3] {
    [buf[i * 3], buf[i * 3 + 1], buf[i * 3 + 2]]
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// The text overlay, rebuilt with the same inputs main() gives it. The overlay pass
/// lives inside main(); this reconstruction is checked against the pixels production
/// actually painted (`overlay_iou`), so a divergence is reported, not hidden.
fn overlay_frame(st: Style, t: f32, with_text: bool) -> cute3d_text::Render {
    let face = cute3d_text::Font::engine_default();
    let plain = st != Style::Chibi || crate::props::enabled();
    const WORDS: [(f32, &str, bool); 5] = [
        (0.0, "the", false),
        (0.25, "storm", true),
        (0.5, "came", false),
        (0.75, "early", true),
        (1.0, "today", false),
    ];
    let (wtext, wkey) = match crate::word_at(&WORDS, t) {
        Some(w) => w,
        None => ("", false),
    };
    let wscale = {
        let start = WORDS.iter().rev().find(|w| w.0 <= t).map(|w| w.0).unwrap_or(0.0);
        let fit = 1.0f32.min(12.0 / (wtext.chars().count().max(1) as f32));
        (0.8 + 0.2 * crate::ease_out_back(crate::seg(t, start, start + 0.12))) * fit
    };
    let words_now = (wtext, wkey, wscale);
    let hook: Vec<String> = if plain { vec![] } else { vec!["the storm came".to_string(), "early".to_string()] };
    let caption = if std::env::var("CUTE3D_WORDS").is_ok() {
        Some(words_now.0)
    } else if plain {
        Some("")
    } else {
        Some("they walked on anyway")
    };
    let mut spec = cute3d_text::cute3d_spec(&face.font, W as usize, H as usize, &hook, caption, Some("EverydayStory"), None);
    // a wrapped continuation is not a .line2 element (STATE.md gotcha 13)
    if std::env::var("CUTE3D_HOOK_LINE2").is_err() {
        let mut c = None;
        if let Some(cute3d_text::Item::Text(b)) = spec.items.first() {
            c = Some(b.style.color);
        }
        if let (Some(c), Some(cute3d_text::Item::Text(b))) = (c, spec.items.get_mut(1)) {
            b.style.color = c;
        }
    }
    if plain && std::env::var("CUTE3D_WORDS").is_err() {
        use cute3d_text::{Item, Pill, Rect, Rgba, Shadow};
        spec.items.push(Item::Pill(Pill {
            rect: Rect::new(18.0, 1280.0 - 54.0 - 28.0, 18.0 + 684.0, 1280.0 - 54.0),
            radius: 34.0,
            color: Rgba::new(1.0, 1.0, 1.0, 0.9),
            shadow: Some(Shadow { dx: 0.0, dy: 8.0, blur: 24.0, color: Rgba::new(30.0 / 255.0, 80.0 / 255.0, 120.0 / 255.0, 0.25) }),
        }));
    }
    if std::env::var("CUTE3D_WORDS").is_ok() {
        use cute3d_text::{Item, Pill, Rect, Rgba};
        for it in spec.items.iter_mut() {
            if let Item::Pill(Pill { rect, .. }) = it {
                let sc = words_now.2;
                let (cx, cy, hw, hh) = (360.0f32, 1192.5f32, 342.0f32, 33.5f32);
                *rect = Rect::new(cx - hw * sc, cy - hh * sc, cx + hw * sc, cy + hh * sc);
            }
        }
        for it in spec.items.iter_mut() {
            if let Item::Text(b) = it {
                if b.text == words_now.0 {
                    let sc = words_now.2;
                    let (cx, cy, hw) = (360.0f32, 1192.5f32, 342.0f32);
                    b.x = cx - hw * sc;
                    b.w = 2.0 * hw * sc;
                    b.y = cy - (cy - b.y) * sc;
                    b.text = words_now.0.to_string();
                    b.style.color = if words_now.1 { Rgba::new(1.0, 0.882, 0.208, 1.0) } else { Rgba::new(36.0 / 255.0, 80.0 / 255.0, 122.0 / 255.0, 1.0) };
                    b.style.size = 31.0 * words_now.2;
                }
            }
        }
    }
    if !with_text {
        spec.items.retain(|it| matches!(it, cute3d_text::Item::Pill(_)));
    }
    cute3d_text::render(&spec, &face.font)
}

/// The 3D frame with an overlay composited over it, premultiplied, the way main() does.
fn composite(beauty: &[u8], ov: &cute3d_text::Render) -> (Vec<u8>, Vec<bool>, Vec<u8>, Vec<u8>) {
    let mut rgb = beauty.to_vec();
    let mut overlay = vec![0u8; (W * H * 3) as usize];
    let mut alpha = vec![0u8; (W * H) as usize];
    let mut mask = vec![false; (W * H) as usize];
    for i in 0..(W * H) as usize {
        let s = ov.frame.px[i];
        let a = s[3].clamp(0.0, 1.0);
        if a > 0.0 {
            mask[i] = true;
            alpha[i] = (a * 255.0).round() as u8;
            for c in 0..3 {
                overlay[i * 3 + c] = (s[c].clamp(0.0, 1.0) * 255.0).round() as u8;
                let dst = rgb[i * 3 + c] as f32 / 255.0;
                rgb[i * 3 + c] = ((s[c] + dst * (1.0 - a)).clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    }
    (rgb, mask, overlay, alpha)
}

fn produce(rig: &Rig, scene: &Scene, st: Style, node_ids: &[u16], t: f32) -> Prod {
    let beauty = rig.beauty(scene, st);
    let id = rig.id_buffer(scene, node_ids);
    let ov = overlay_frame(st, t, true);
    let (rgb, mask, overlay, overlay_alpha) = composite(&beauty, &ov);
    Prod { t, beauty, rgb, id, overlay, overlay_alpha, overlay_mask: mask }
}

fn diff_stats(a: &[u8], b: &[u8], thresh: i32, zone: Option<(usize, usize, usize, usize)>) -> (usize, usize) {
    let (x0, y0, x1, y1) = zone.unwrap_or((0, 0, W as usize, H as usize));
    let mut changed = 0usize;
    let mut total = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = y * W as usize + x;
            let (p, q) = (px3(a, i), px3(b, i));
            // the Python gates diff the two RGB frames and convert the difference to L
            // (PIL's 601 luma) before thresholding, so a channel change of 30 in blue
            // counts for 3, not 30. Matching that keeps the two numbers comparable.
            let dr = (p[0] as f32 - q[0] as f32).abs();
            let dg = (p[1] as f32 - q[1] as f32).abs();
            let db = (p[2] as f32 - q[2] as f32).abs();
            let d = (0.299 * dr + 0.587 * dg + 0.114 * db).round() as i32;
            if d > thresh {
                changed += 1;
            }
            total += 1;
        }
    }
    (changed, total)
}

fn pct(n: usize, total: usize) -> f32 {
    if total == 0 {
        0.0
    } else {
        100.0 * n as f32 / total as f32
    }
}

// ---------------------------------------------------------------- suites

/// Without a story's `must` list, gate the actors a viewer is meant to see: not the
/// ground, not flat decals, and not particles or single small parts (the chibi scene
/// carries 220 snow flakes, each its own node). Everything skipped is reported.
fn gated_by_default(a: &Actor) -> bool {
    a.name != "ground" && !a.unlit && (a.max - a.min).length() >= 0.5
}

struct Cfg {
    checks: Vec<Check>,
    ground_y: f32,
    ground_exempt: Vec<String>,
    no_face: Vec<String>,
    face_actors: Vec<String>,
    loop_required: bool,
    loop_max: f32,
    duration: Option<f32>,
    tol: f32,
    min_pct: f32,
    proportions: Vec<(String, f32, f32)>,
}

#[derive(Clone)]
struct Check {
    t: f32,
    must: Vec<String>,
    min: f32,
    air: Vec<String>,
    fallen: Vec<String>,
    touch: Vec<(String, String)>,
}

impl Cfg {
    fn defaults(t: f32, actors: &[Actor]) -> Cfg {
        Cfg {
            checks: vec![Check {
                t,
                must: actors.iter().filter(|a| gated_by_default(a)).map(|a| a.name.clone()).collect(),
                min: 0.5,
                air: vec![],
                fallen: vec![],
                touch: vec![],
            }],
            ground_y: 0.0,
            ground_exempt: vec![],
            no_face: vec![],
            face_actors: vec![],
            loop_required: false,
            loop_max: 6.0,
            duration: None,
            tol: 0.35,
            min_pct: 0.5,
            proportions: vec![],
        }
    }

    /// The engine's own `checks.json` + `check_config.json`, same keys, same meanings.
    fn load(path: &str, t: f32, actors: &[Actor]) -> Result<Cfg, String> {
        let p = std::path::Path::new(path);
        let (checks_p, cfg_p) = if p.is_dir() {
            (p.join("checks.json"), Some(p.join("check_config.json")))
        } else {
            (p.to_path_buf(), p.parent().map(|d| d.join("check_config.json")))
        };
        let src = std::fs::read_to_string(&checks_p).map_err(|e| format!("{}: {e}", checks_p.display()))?;
        let v = jparse(&src)?;
        let mut checks = Vec::new();
        for c in v.arr() {
            let touch = c
                .get("touch")
                .map(|t| {
                    t.arr()
                        .iter()
                        .filter_map(|pair| {
                            let a = pair.arr();
                            if a.len() >= 2 {
                                Some((a[0].s().to_string(), a[1].s().to_string()))
                            } else {
                                None
                            }
                        })
                        .collect()
                })
                .unwrap_or_default();
            checks.push(Check {
                t: c.get("t").map(|x| x.f()).unwrap_or(t),
                must: c.get("must").map(|m| m.strings()).unwrap_or_default(),
                min: c.get("min").map(|x| x.f()).unwrap_or(0.5),
                air: c.get("air").map(|m| m.strings()).unwrap_or_default(),
                fallen: c.get("fallen").map(|m| m.strings()).unwrap_or_default(),
                touch,
            });
        }
        let mut cfg = Cfg::defaults(t, actors);
        if !checks.is_empty() {
            cfg.checks = checks;
        }
        if let Some(cp) = cfg_p {
            if let Ok(s) = std::fs::read_to_string(&cp) {
                let v = jparse(&s)?;
                if let Some(x) = v.get("groundY") {
                    cfg.ground_y = x.f();
                }
                if let Some(x) = v.get("loop") {
                    cfg.loop_required = x.b();
                }
                if let Some(x) = v.get("loopMaxDiff") {
                    cfg.loop_max = x.f();
                }
                if let Some(x) = v.get("duration") {
                    cfg.duration = Some(x.f());
                }
                if let Some(x) = v.get("groundExempt") {
                    cfg.ground_exempt = x.strings();
                }
                if let Some(x) = v.get("noFace") {
                    cfg.no_face = x.strings();
                }
                if let Some(x) = v.get("faceActors") {
                    cfg.face_actors = x.strings();
                }
                if let Some(x) = v.get("groundTol") {
                    cfg.tol = x.f();
                }
                if let Some(x) = v.get("proportions") {
                    for entry in x.arr() {
                        let J::Obj(m) = entry else { continue };
                        let name = m.iter().find(|(k, _)| k == "name").map(|(_, v)| v.s().to_string()).unwrap_or_default();
                        let (lo, hi) = m
                            .iter()
                            .find(|(k, _)| k == "heightFrac")
                            .map(|(_, v)| (v.arr().first().map(|x| x.f()).unwrap_or(0.0), v.arr().get(1).map(|x| x.f()).unwrap_or(1.0)))
                            .unwrap_or((0.0, 1.0));
                        if !name.is_empty() {
                            cfg.proportions.push((name, lo, hi));
                        }
                    }
                }
            }
        }
        Ok(cfg)
    }
}

// ---------------------------------------------------------------- pixel helpers

fn node_sel(nodes: &[usize]) -> Vec<bool> {
    let mut v = vec![false; nodes.iter().copied().max().map(|m| m + 1).unwrap_or(0)];
    for n in nodes {
        if *n >= v.len() {
            v.resize(n + 1, false);
        }
        v[*n] = true;
    }
    v
}

fn count_nodes(id: &[u16], nodes: &[usize]) -> usize {
    let sel = node_sel(nodes);
    id.iter().filter(|v| **v > 0 && sel.get((**v as usize) - 1).copied().unwrap_or(false)).count()
}

fn bbox_nodes(id: &[u16], nodes: &[usize]) -> Option<(usize, usize, usize, usize)> {
    let sel = node_sel(nodes);
    let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0usize, 0usize);
    for y in 0..H as usize {
        for x in 0..W as usize {
            let v = id[y * W as usize + x];
            if v > 0 && sel.get((v as usize) - 1).copied().unwrap_or(false) {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
    }
    if x0 == usize::MAX {
        None
    } else {
        Some((x0, y0, x1 + 1, y1 + 1))
    }
}

fn face_zone(bb: (usize, usize, usize, usize)) -> (usize, usize, usize, usize) {
    let (x0, y0, x1, y1) = bb;
    let h = (y1 - y0) as f32;
    let cx = (x0 + x1) as f32 * 0.5;
    let cy = y0 as f32 + h * 0.16;
    let r = (h * 0.16).max(14.0);
    (
        (cx - r).max(0.0) as usize,
        (cy - r).max(0.0) as usize,
        ((cx + r) as usize).min(W as usize),
        ((cy + r) as usize).min(H as usize),
    )
}

// ---------------------------------------------------------------- suites

fn suite_visibility(
    rep: &mut Report,
    rig: &Rig,
    scene: &Scene,
    st: Style,
    cfg: &Cfg,
    prod: &Prod,
    actors: &[Actor],
) {
    for c in &cfg.checks {
        for name in &c.must {
            let Some(a) = actors.iter().find(|a| &a.name == name) else {
                rep.push("visibility", "visibility", name.clone(), false, "error", format!("t={} not an actor in this scene (actors: {})", c.t, actors.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(",")));
                continue;
            };
            let drop: Vec<bool> = (0..scene.nodes.len()).map(|i| a.nodes.contains(&i)).collect();
            let without = rig.beauty(&scene_without(scene, &drop), st);
            let (changed, total) = diff_stats(&prod.beauty, &without, 12, None);
            let visible = pct(changed, total);
            let need = if c.min > 0.0 { c.min } else { cfg.min_pct };
            let mut detail = format!("t={} {:.2}% of frame changed by hiding it (need {:.2}%)", c.t, visible, need);
            // the ID buffer says why an actor reads as invisible
            let mut only = vec![0u16; scene.nodes.len()];
            for i in &a.nodes {
                only[*i] = (*i as u16) + 1;
            }
            let solo = rig.id_buffer(scene, &only);
            let unocc = solo.iter().filter(|v| **v > 0).count();
            let seen = count_nodes(&prod.id, &a.nodes);
            if seen == 0 {
                if unocc == 0 {
                    detail.push_str("; id buffer: no pixels even alone (off-frame or degenerate)");
                } else {
                    detail.push_str(&format!("; id buffer: 0 visible of {unocc} unoccluded px (hidden behind another actor)"));
                }
            } else {
                detail.push_str(&format!(
                    "; id buffer: {seen} visible of {unocc} unoccluded px ({:.0}% uncovered)",
                    pct(seen, unocc)
                ));
            }
            if let Some(bb) = bbox_nodes(&prod.id, &a.nodes) {
                detail.push_str(&format!("; bbox x{}..{} y{}..{}", bb.0, bb.2, bb.1, bb.3));
            }
            // DELIBERATE DEVIATION from check.py, see STATE.md "Deviations". check.py does
            // not apply visibility to props at all; a frame-wide floor conflates how big a
            // prop is with whether it reads. Ask instead whether hiding it changes a real
            // share of its own projected pixels, and warn separately when it is so small in
            // frame that no threshold could mean anything.
            let own = unocc.max(1);
            let own_share = pct(changed, own);
            let tiny = pct(unocc, prod.beauty.len()) < 0.02;
            if unocc == 0 {
                // an actor with no pixels of its own anywhere in the frame is not a small
                // prop, it is not in the shot: check.py fails that, and so must this rule
                rep.push("visibility", "visibility", format!("t={} {name}", c.t), false, "error", format!("{detail}; no pixels in frame at all (the actor is not in the shot)"));
            } else if own_share >= 30.0 {
                rep.push("visibility", "visibility", format!("t={} {name}", c.t), true, "error", format!("{detail}; {own_share:.0}% of its own {own} projected px changed (need 30%)"));
            } else if tiny {
                rep.push("visibility", "visibility", format!("t={} {name}", c.t), true, "warn", format!("{detail}; effectively invisible: {:.3}% of the frame, {own_share:.0}% of its own {own} projected px changed", pct(unocc, prod.beauty.len())));
            } else {
                rep.push("visibility", "visibility", format!("t={} {name}", c.t), false, "error", format!("{detail}; only {own_share:.0}% of its own {own} projected px changed (need 30%)"));
            }
        }
    }
}

fn suite_occlusion(
    rep: &mut Report,
    rig: &Rig,
    scene: &Scene,
    st: Style,
    cfg: &Cfg,
    prod: &Prod,
    actors: &[Actor],
) {
    for c in &cfg.checks {
        for name in &c.must {
            if cfg.no_face.iter().any(|n| n == name) {
                continue;
            }
            // only an actor that reads as a character has a face zone. The Python gate
            // applies this to every declared actor because a story declares only people
            // there; here actors are inferred, so a house or a table would otherwise be
            // asked to have a face. The subject is always measured.
            if name != "subject" && !cfg.face_actors.iter().any(|n| n == name) {
                continue;
            }
            let Some(a) = actors.iter().find(|a| &a.name == name) else { continue };
            // the face zone comes from the actor's own (unoccluded) extent: in the
            // combined buffer an occluder in front of the head shrinks the bbox and
            // would move the zone off the face it is meant to protect
            let mut solo_ids = vec![0u16; scene.nodes.len()];
            for i in &a.nodes {
                solo_ids[*i] = (*i as u16) + 1;
            }
            let solo = rig.id_buffer(scene, &solo_ids);
            let Some(bb) = bbox_nodes(&solo, &a.nodes) else {
                rep.push(
                    "occlusion",
                    "occlusion",
                    format!("t={} {name}", c.t),
                    false,
                    "error",
                    format!("t={} no pixels in the ID buffer, so there is no face zone to measure", c.t),
                );
                continue;
            };
            let zone = face_zone(bb);
            let drop: Vec<bool> = (0..scene.nodes.len()).map(|i| a.nodes.contains(&i)).collect();
            let without = rig.beauty(&scene_without(scene, &drop), st);
            let (changed, total) = diff_stats(&prod.beauty, &without, 12, Some(zone));
            let cover = pct(changed, total);
            rep.push(
                "occlusion",
                "face_zone",
                format!("t={} {name}", c.t),
                cover >= 35.0,
                "error",
                format!(
                    "t={} face zone {}x{} at ({},{}): {:.0}% of it changes when the actor is hidden (need 35%)",
                    c.t,
                    zone.2 - zone.0,
                    zone.3 - zone.1,
                    zone.0,
                    zone.1,
                    cover
                ),
            );
            // who is actually in front of the face: an actor with an ID in the combined
            // buffer where the subject also has one is covering it, not standing behind
            let mut per_actor: Vec<(usize, &Actor)> = Vec::new();
            for other in actors {
                if other.id == a.id {
                    continue;
                }
                let sel = node_sel(&other.nodes);
                let mut n = 0usize;
                for y in zone.1..zone.3 {
                    for x in zone.0..zone.2 {
                        let i = y * W as usize + x;
                        let v = prod.id[i];
                        if v > 0
                            && sel.get((v as usize) - 1).copied().unwrap_or(false)
                            && solo[i] != 0
                        {
                            n += 1;
                        }
                    }
                }
                if n > 0 {
                    per_actor.push((n, other));
                }
            }
            per_actor.sort_by(|x, y| y.0.cmp(&x.0));
            if let Some((n, top)) = per_actor.first() {
                let odrop: Vec<bool> = (0..scene.nodes.len()).map(|i| top.nodes.contains(&i)).collect();
                let o_without = rig.beauty(&scene_without(scene, &odrop), st);
                let (och, _) = diff_stats(&prod.beauty, &o_without, 12, Some(zone));
                rep.push(
                    "occlusion",
                    "occluder",
                    format!("t={} {name}", c.t),
                    pct(*n, total) < 25.0,
                    "error",
                    format!(
                        "t={} '{}' stands in front of {} px of the face zone ({:.0}%); rendering the frame without it changes {och} px there ({:.0}%)",
                        c.t,
                        top.name,
                        n,
                        pct(*n, total),
                        pct(och, total)
                    ),
                );
                if per_actor.len() > 1 {
                    let names: Vec<String> = per_actor.iter().take(4).map(|(n, o)| format!("{} {n}px", o.name)).collect();
                    rep.push("occlusion", "occluders", format!("t={} {name}", c.t), true, "info", format!("t={} in front of the face zone: {}", c.t, names.join(", ")));
                }
            }
            // the caption is composited over the 3D frame, so it is measured there
            let mut ov = 0usize;
            for y in zone.1..zone.3 {
                for x in zone.0..zone.2 {
                    if prod.overlay_mask[y * W as usize + x] {
                        ov += 1;
                    }
                }
            }
            rep.push(
                "occlusion",
                "caption",
                format!("t={} {name}", c.t),
                pct(ov, total) <= 25.0,
                "error",
                format!("t={} caption/tag ink covers {:.0}% of the face zone (max 25%)", c.t, pct(ov, total)),
            );
        }
    }
}

fn suite_ground(
    rep: &mut Report,
    cfg: &Cfg,
    scene: &Scene,
    actors: &[Actor],
    per_node: &[Vec<Vtx>],
) {
    for c in &cfg.checks {
        let mut boxes: Vec<(&str, Vec3, Vec3)> = Vec::new();
        for name in &c.must {
            let Some(a) = actors.iter().find(|a| &a.name == name) else { continue };
            boxes.push((a.name.as_str(), a.min, a.max));
            if a.name == "ground" {
                continue;
            }
            let exempt = cfg.ground_exempt.iter().any(|n| n == &a.name)
                || c.air.iter().any(|n| n == &a.name)
                || c.fallen.iter().any(|n| n == &a.name);
            let mut low = f32::INFINITY;
            for i in &a.nodes {
                let m = scene.nodes[*i].xf.matrix();
                for v in &per_node[*i] {
                    low = low.min(m.transform_point3(Vec3::new(v.pos[0], v.pos[1], v.pos[2])).y);
                }
            }
            if !low.is_finite() {
                continue;
            }
            // DELIBERATE DEVIATION from check.py, see STATE.md "Deviations": a prop rests on
            // whatever is under it, not on y=0. Take the highest top surface among the other
            // declared actors whose footprint contains this actor's, and measure against that.
            // A floor-standing actor finds nothing under it, so its support stays the ground
            // and its check is unchanged.
            let mut support = cfg.ground_y;
            let mut support_name = "ground";
            for other in actors {
                if other.name == a.name || other.name == "ground" {
                    continue;
                }
                let under = other.min.x <= a.min.x + cfg.tol
                    && other.max.x >= a.max.x - cfg.tol
                    && other.min.z <= a.min.z + cfg.tol
                    && other.max.z >= a.max.z - cfg.tol;
                if under && other.max.y > support && other.max.y <= a.min.y + cfg.tol {
                    support = other.max.y;
                    support_name = other.name.as_str();
                }
            }
            let gap_mm = (low - support) * 1000.0;
            let verdict = if low > support + cfg.tol {
                format!("floating {:.0} mm above {support_name}", gap_mm)
            } else if low < support - cfg.tol {
                format!("sunk {:.0} mm below {support_name}", -gap_mm)
            } else {
                format!("resting on {support_name}")
            };
            let sev = if exempt { "warn" } else { "error" };
            rep.push(
                "ground",
                "ground",
                format!("t={} {}", c.t, a.name),
                exempt || (low - support).abs() <= cfg.tol,
                sev,
                format!(
                    "t={} lowest mesh vertex y={:.4} -> {:+.0} mm from {} at y={:.4} ({verdict}, tolerance {:.0} mm){}",
                    c.t,
                    low,
                    gap_mm,
                    support_name,
                    support,
                    cfg.tol * 1000.0,
                    if exempt { " [declared air/fallen/exempt]" } else { "" }
                ),
            );
        }
        for i in 0..boxes.len() {
            for j in (i + 1)..boxes.len() {
                let (na, amin, amax) = boxes[i];
                let (nb, bmin, bmax) = boxes[j];
                // DELIBERATE DEVIATION from check.py, see STATE.md "Deviations": a whole-actor
                // volume ratio calls contact a clash - a pan resting over a plate shares a lot
                // of a flat plate's volume without either being inside the other. Measure
                // penetration depth per node pair instead and fail only on a deep one.
                let node_bounds = |a: &Actor| -> Vec<(usize, Vec3, Vec3)> {
                    let mut out = Vec::new();
                    for i in &a.nodes {
                        let m = scene.nodes[*i].xf.matrix();
                        let (mut mn, mut mx) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
                        for v in &per_node[*i] {
                            let p = m.transform_point3(Vec3::new(v.pos[0], v.pos[1], v.pos[2]));
                            mn = mn.min(p);
                            mx = mx.max(p);
                        }
                        if mn.is_finite() {
                            out.push((*i, mn, mx));
                        }
                    }
                    out
                };
                let (aa, bb) = (actors.iter().find(|a| a.name == na), actors.iter().find(|a| a.name == nb));
                let (Some(aa), Some(bb)) = (aa, bb) else { continue };
                let (na_b, nb_b) = (node_bounds(aa), node_bounds(bb));
                let mut worst = 0.0f32;
                let mut worst_pair = String::new();
                for (_, amn, amx) in &na_b {
                    for (_, bmn, bmx) in &nb_b {
                        let mut depth = f32::INFINITY;
                        for k in 0..3 {
                            let ov = amx[k].min(bmx[k]) - amn[k].max(bmn[k]);
                            if ov <= 0.0 { depth = 0.0; break; }
                            depth = depth.min(ov);
                        }
                        if !depth.is_finite() { continue; }
                        let small = (amx - amn).min(bmx - bmn);
                        let smallest = small.x.min(small.y).min(small.z).max(1e-6);
                        let rel = depth / smallest;
                        if rel > worst {
                            worst = rel;
                            worst_pair = format!("({:.3} vs {:.3} m)", depth, smallest);
                        }
                    }
                }
                // Stacked props share bbox volume by construction: a pancake's underside sits
                // inside the plate's thickness. That is contact, and an AABB cannot tell it
                // from a clash, so a pair where one rests on the other is not a penetration.
                let stacked = (amax.y - bmin.y).abs() <= cfg.tol || (bmax.y - amin.y).abs() <= cfg.tol;
                if worst > 0.05 && !stacked {
                    let declared = c.touch.iter().any(|(x, y)| (x == na && y == nb) || (x == nb && y == na));
                    rep.push(
                        "ground",
                        "interpenetration",
                        format!("t={} {na}/{nb}", c.t),
                        declared,
                        "error",
                        format!("t={} {na} and {nb} penetrate {:.0}% of the smaller node's smallest dimension {worst_pair} (max 5%)", c.t, worst * 100.0),
                    );
                }
            }
        }
    }
}

fn suite_loop(rep: &mut Report, cfg: &Cfg, prods: &BTreeMap<i64, Prod>) {
    let duration = cfg
        .duration
        .or_else(|| cfg.checks.iter().map(|c| c.t).fold(None, |a: Option<f32>, b| Some(a.map(|x| x.max(b)).unwrap_or(b))))
        .unwrap_or(1.0);
    let key = |t: f32| (t * 1000.0).round() as i64;
    let (Some(first), Some(last)) = (prods.get(&key(0.0)), prods.get(&key(duration))) else {
        rep.push("loop", "loop", "loop".into(), true, "warn", "loop: frames at t=0 and t=duration were not rendered".into());
        return;
    };
    let (changed, total) = diff_stats(&first.rgb, &last.rgb, 12, None);
    let d = pct(changed, total);
    if cfg.loop_required {
        rep.push(
            "loop",
            "loop",
            "loop".into(),
            d <= cfg.loop_max,
            "error",
            format!("first/last frame differ {:.1}% (max {:.1}% for a film designed to loop)", d, cfg.loop_max),
        );
    } else {
        rep.push(
            "loop",
            "loop",
            "loop".into(),
            true,
            "info",
            format!("loop not required by the config; first/last frame differ {:.1}% (would fail above {:.1}%)", d, cfg.loop_max),
        );
    }
}

fn suite_style(
    rep: &mut Report,
    cfg: &Cfg,
    st: Style,
    scene: &Scene,
    prod: &Prod,
    actors: &[Actor],
    gated: &[String],
) {
    let total = (W * H) as usize;
    let floor = ((total as f32) * 0.0002).max(64.0) as usize;
    let mut judged = 0usize;
    let mut by_node: BTreeMap<usize, (Vec<[u8; 3]>, usize)> = BTreeMap::new();
    for i in 0..total {
        let v = prod.id[i] as usize;
        if v == 0 {
            continue;
        }
        let c = px3(&prod.beauty, i);
        let l = lum(c);
        if (0.12..0.85).contains(&l) {
            by_node.entry(v - 1).or_insert((Vec::new(), 0)).0.push(c);
        } else {
            by_node.entry(v - 1).or_insert((Vec::new(), 0)).1 += 1;
        }
    }
    for (node, (pxs, dark)) in by_node {
        if pxs.len() < floor {
            continue;
        }
        judged += 1;
        let n = &scene.nodes[node];
        let declared = [((n.color >> 16) & 255) as u8, ((n.color >> 8) & 255) as u8, (n.color & 255) as u8];
        let mean = [
            (pxs.iter().map(|p| p[0] as u32).sum::<u32>() / pxs.len() as u32) as u8,
            (pxs.iter().map(|p| p[1] as u32).sum::<u32>() / pxs.len() as u32) as u8,
            (pxs.iter().map(|p| p[2] as u32).sum::<u32>() / pxs.len() as u32) as u8,
        ];
        let (dh, ds, _) = hue_sat(declared);
        let (mh, ms, _) = hue_sat(mean);
        // a near-grey declares no hue: the warm hemisphere light tints it, and that is
        // not a palette error. Hue is only compared for colours that carry one.
        let hd = if ds < 0.15 { 0.0 } else { hue_delta(dh, mh) };
        // unlit nodes bypass lighting entirely in blocky mode, so their colour is exact
        let unlit_exact = n.rough < 0.0 && st == Style::Blocky;
        let exact_ok = !unlit_exact
            || (0..3).all(|c| (mean[c] as i32 - declared[c] as i32).abs() <= 3);
        let palette_ok = if ds < 0.15 { ms < 0.40 } else { hd <= 25.0 } || (unlit_exact && exact_ok);
        let sev = if hd > 60.0 { "error" } else if palette_ok { "info" } else { "warn" };
        rep.push(
            "style",
            "palette",
            format!("node{node} {}", hex(declared)),
            palette_ok && exact_ok,
            sev,
            format!(
                "declared {} rendered {} (hue delta {:.0} deg, sat {:.2}->{:.2}, {} px{}); {dark} px outside the mid-luminance band",
                hex(declared),
                hex(mean),
                hd,
                ds,
                ms,
                pxs.len(),
                if unlit_exact { ", unlit exact" } else { "" }
            ),
        );
    }
    rep.push("style", "palette", "palette".into(), true, "info", format!("{judged} nodes carried enough pixels to judge their colour"));

    for a in actors {
        if a.name == "ground" || (!gated.contains(&a.name) && a.name != "subject") {
            continue;
        }
        let Some(bb) = bbox_nodes(&prod.id, &a.nodes) else { continue };
        let hf = (bb.3 - bb.1) as f32 / H as f32;
        let wf = (bb.2 - bb.0) as f32 / W as f32;
        // proportions: the subject's head band (top 16%, the same band the face zone
        // uses) against the widest row of its silhouette
        let mut band = 0usize;
        for y in bb.1..(bb.1 + ((bb.3 - bb.1) as f32 * 0.16) as usize) {
            for x in bb.0..bb.2 {
                let v = prod.id[y * W as usize + x] as usize;
                if v > 0 && a.nodes.contains(&(v - 1)) {
                    band = band.max(x + 1 - bb.0);
                }
            }
        }
        let head_ratio = band as f32 / (bb.2 - bb.0).max(1) as f32;
        let declared = cfg.proportions.iter().find(|(n, _, _)| n == &a.name);
        let pass = declared.map(|(_, lo, hi)| hf >= *lo && hf <= *hi).unwrap_or(true);
        rep.push(
            "style",
            "proportions",
            format!("{}", a.name),
            pass,
            if declared.is_some() { "error" } else { "info" },
            format!(
                "screen bbox {}x{} px: {:.0}% of frame height, {:.0}% of width; head band {:.0}% of body width{}",
                bb.2 - bb.0,
                bb.3 - bb.1,
                hf * 100.0,
                wf * 100.0,
                head_ratio * 100.0,
                match declared {
                    Some((_, lo, hi)) => format!(" (declared height fraction {:.0}%..{:.0}%)", lo * 100.0, hi * 100.0),
                    None => " (no declared expectation, reported only)".to_string(),
                }
            ),
        );
    }
}

fn suite_text(rep: &mut Report, prod: &Prod, ov: &cute3d_text::Render, boxes: &cute3d_text::Render, actors: &[Actor], behind: &[u8]) {
    let face = actors
        .iter()
        .find(|a| a.name == "subject")
        .and_then(|a| bbox_nodes(&prod.id, &a.nodes))
        .map(face_zone)
        .map(|z| cute3d_text::Rect::new(z.0 as f32, z.1 as f32, z.2 as f32, z.3 as f32));
    let safe = cute3d_text::shorts_safe_zone(W as usize, H as usize);
    let report = cute3d_text::evaluate(&ov.items, (W as usize, H as usize), Some(safe), face, &ov.unsupported);
    for r in &report.rules {
        let sev: &'static str = match r.severity {
            "error" => "error",
            "warn" => "warn",
            _ => "info",
        };
        rep.push("text", r.rule.clone(), r.subject.clone(), r.pass, sev, r.detail.clone());
    }
    // contrast: the mean luminance of the pixels actually behind each glyph run, which
    // the DOM version cannot see (it knows only the CSS colour). The fill and the
    // outline are measured apart: the engine's hook is white with a 3 px blue stroke,
    // so its legibility comes from the stroke, not from the fill.
    for it in &ov.items {
        // a container is not text: the caption pill has no glyphs of its own, and its
        // own contrast against the scene is a design choice, not a readability rule
        if it.container || it.kind != "text" {
            continue;
        }
        let Some(rect) = it.rect else { continue };
        let (x0, y0) = (rect.x0.max(0.0) as usize, rect.y0.max(0.0) as usize);
        let (x1, y1) = ((rect.x1.min(W as f32)) as usize, (rect.y1.min(H as f32)) as usize);
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        let mut bg = Vec::new();
        let mut fill: Vec<[u8; 3]> = Vec::new();
        let mut outline: Vec<(f32, [u8; 3])> = Vec::new();
        for y in y0..y1.min(H as usize) {
            for x in x0..x1.min(W as usize) {
                let i = y * W as usize + x;
                // pixels the text actually touched: the same overlay with the text
                // removed paints the container only
                let touched = (0..3).any(|c| (ov.frame.px[i][c] - boxes.frame.px[i][c]).abs() > 0.004);
                if !touched {
                    continue;
                }
                bg.push(lum(px3(behind, i)));
                let a = ov.frame.px[i][3].clamp(0.0, 1.0);
                if a > 0.2 {
                    let un = [
                        (ov.frame.px[i][0] / a).clamp(0.0, 1.0) * 255.0,
                        (ov.frame.px[i][1] / a).clamp(0.0, 1.0) * 255.0,
                        (ov.frame.px[i][2] / a).clamp(0.0, 1.0) * 255.0,
                    ];
                    let c = [un[0] as u8, un[1] as u8, un[2] as u8];
                    outline.push((lum(c), c));
                    if a >= 0.9 {
                        fill.push(c);
                    }
                }
            }
        }
        if outline.len() < 20 {
            continue;
        }
        let mean_l = |v: &[f32]| v.iter().sum::<f32>() / v.len().max(1) as f32;
        let l_bg = mean_l(&bg);
        let ratio = |c: [u8; 3]| {
            let l = lum(c);
            (l_bg.max(l) + 0.05) / (l_bg.min(l) + 0.05)
        };
        let fill_c = if fill.is_empty() {
            [0u8; 3]
        } else {
            [
                (fill.iter().map(|p| p[0] as u32).sum::<u32>() / fill.len() as u32) as u8,
                (fill.iter().map(|p| p[1] as u32).sum::<u32>() / fill.len() as u32) as u8,
                (fill.iter().map(|p| p[2] as u32).sum::<u32>() / fill.len() as u32) as u8,
            ]
        };
        outline.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let stroke_c = outline[outline.len() / 10].1;
        let r_fill = ratio(fill_c);
        let r_stroke = ratio(stroke_c);
        let best = r_fill.max(r_stroke);
        rep.push(
            "text",
            "contrast",
            it.name.clone(),
            best >= 3.0,
            if best < 2.0 { "error" } else if best < 3.0 { "warn" } else { "info" },
            format!(
                "fill {} {:.2}:1, outline {} {:.2}:1 over pixels of mean luminance {:.3} -> {:.2}:1 (floor 3.0:1 for display text)",
                hex(fill_c), r_fill, hex(stroke_c), r_stroke, l_bg, best
            ),
        );
    }
    if !ov.unsupported.is_empty() {
        rep.push(
            "text",
            "glyphs",
            "font".into(),
            false,
            "error",
            format!("no glyph in the face for {:?}", ov.unsupported),
        );
    }
}

// ---------------------------------------------------------------- injections

fn clone_scene(scene: &Scene) -> Scene {
    Scene {
        nodes: scene.nodes.iter().map(copy_node).collect(),
        cam_pos: scene.cam_pos,
        cam_look: scene.cam_look,
        fov_deg: scene.fov_deg,
        roll: scene.roll,
        actor_map: scene.actor_map.clone(),
        walk_limbs: Vec::new(),
    }
}

/// Deliberate breakage, so the gates can be shown to fire. Each one is a failure the
/// Python gate has a rule for; `gate selftest` runs them and reports whether the rule
/// caught it.
fn inject(scene: &Scene, name: &str, t: f32) -> Scene {
    let mut sc = clone_scene(scene);
    let (acts, _, _) = actors(scene, 0.0);
    let subject = acts.iter().find(|a| a.name == "subject").cloned();
    let Some(subject) = subject else { return sc };
    match name {
        "off-frame" => {
            for i in &subject.nodes {
                sc.nodes[*i].xf.t += Vec3::new(12.0, 0.0, 0.0);
            }
        }
        "floating" => {
            for i in &subject.nodes {
                sc.nodes[*i].xf.t += Vec3::new(0.0, 1.5, 0.0);
            }
        }
        "sunk" => {
            for i in &subject.nodes {
                sc.nodes[*i].xf.t += Vec3::new(0.0, -0.5, 0.0);
            }
        }
        "motion" => {
            for i in &subject.nodes {
                sc.nodes[*i].xf.t += Vec3::new(t * 2.5, 0.0, 0.0);
            }
        }
        "occluder" => {
            // a sign on a pole, standing between the camera and the face
            let h = subject.max.y - subject.min.y;
            let cx = (subject.min.x + subject.max.x) * 0.5;
            let head = subject.max.y - h * 0.16;
            let z = subject.max.z + 0.55;
            sc.nodes.push(Node {
                prim: Prim::Box,
                xf: crate::Xf::at(Vec3::new(cx, head, z)).rot(Vec3::ZERO),
                color: 0x2244aa,
                rough: 0.85,
                casts: true,
                params: [1.3, 0.9, 0.08, 0.0],
            });
            sc.nodes.push(Node {
                prim: Prim::Cyl,
                xf: crate::Xf::at(Vec3::new(cx, (head - h * 0.3) * 0.5, z)),
                color: 0x555555,
                rough: 0.85,
                casts: true,
                params: [0.05, 0.05, (head - h * 0.3).max(0.2), 12.0],
            });
        }
        "palette" => {
            // the shirt colour of the subject turned magenta
            let mut counts: BTreeMap<u32, usize> = BTreeMap::new();
            for i in &subject.nodes {
                *counts.entry(sc.nodes[*i].color).or_insert(0) += 1;
            }
            if let Some((c, _)) = counts.iter().max_by_key(|(_, n)| **n) {
                let c = *c;
                for i in &subject.nodes {
                    if sc.nodes[*i].color == c {
                        sc.nodes[*i].color = 0xff00ff;
                    }
                }
            }
        }
        _ => {}
    }
    sc
}

// ---------------------------------------------------------------- one evaluation

struct Outcome {
    report: Report,
}

fn evaluate(
    rig: &Rig,
    scene: &Scene,
    st: Style,
    t0: f32,
    cfg: &Cfg,
    suites: &[String],
    production: Option<&[u8]>,
    inject_name: Option<&str>,
    pill: Option<cute3d_text::Rect>,
) -> Outcome {
    let injected = inject_name.is_some();
    // a frame at time t: the production scene at t0, rebuilt from the scene builders at
    // any other time, with the injection applied at that time
    let frame_at = |t: f32| -> Scene {
        let base = if (t - t0).abs() < 1e-4 { clone_scene(scene) } else { build_scene(Some(t)) };
        match inject_name {
            Some(n) => inject(&base, n, t),
            None => base,
        }
    };
    let want = |n: &str| suites.iter().any(|s| s == n || s == "check" || s == "all");
    let mut rep = Report::new();
    let target = frame_at(t0);
    let scene = &target;
    let (actors, _bounds, per_node) = actors(scene, cfg.ground_y);
    let node_ids: Vec<u16> = (0..scene.nodes.len()).map(|i| (i as u16) + 1).collect();
    let gated: Vec<String> = cfg.checks.iter().flat_map(|c| c.must.clone()).collect();

    if scene.actor_map.is_empty() {
        rep.approximate.push(
            "actors are inferred from the scene graph (nodes whose world bounds touch), not declared: the Python gates read window.__actors".to_string(),
        );
    }
    if crate::props::enabled() {
        rep.notes.push(
            "this scene is GLB props: their geometry lives in props.rs and is not in this slice's ID buffer or beauty pass, so visibility, occlusion, ground and style are skipped here and only the text rules run".to_string(),
        );
        let ov = overlay_frame(st, t0, true);
        let boxes = overlay_frame(st, t0, false);
        let (behind, _, _, _) = composite(&produce(rig, scene, st, &node_ids, t0).beauty, &boxes);
        suite_text(&mut rep, &produce(rig, scene, st, &node_ids, t0), &ov, &boxes, &actors, &behind);
        return Outcome { report: rep };
    }
    if std::env::var("CUTE3D_POST").is_ok() {
        rep.approximate.push("CUTE3D_POST is set: the frame-match self-check and the caption mask are skipped, because post noise changes every pixel".to_string());
    }
    if injected {
        rep.notes.push("an injection is active: the frame measured here is not the frame production wrote".to_string());
    }
    if actors.iter().filter(|a| a.name != "ground").count() == 0 {
        rep.notes.push("no actors in this scene: nothing to gate".to_string());
    }
    let skipped: Vec<String> = actors
        .iter()
        .filter(|a| a.name != "ground" && !gated_by_default(a) && !gated.contains(&a.name))
        .map(|a| a.name.clone())
        .collect();
    if !skipped.is_empty() {
        rep.notes.push(format!(
            "{} small or flat actors are not gated ({}); name them in checks.json must to gate them",
            skipped.len(),
            skipped.iter().take(6).cloned().collect::<Vec<_>>().join(", ")
        ));
    }
    for a in &actors {
        if a.name != "subject" && a.name != "ground" && !gated.contains(&a.name) {
            continue;
        }
        rep.push(
            "frame",
            "actor",
            a.name.clone(),
            true,
            "info",
            format!(
                "{} nodes, world bbox x {:.2}..{:.2}  y {:.2}..{:.2}  z {:.2}..{:.2}{}",
                a.nodes.len(),
                a.min.x,
                a.max.x,
                a.min.y,
                a.max.y,
                a.min.z,
                a.max.z,
                if a.unlit { " (all unlit)" } else { "" }
            ),
        );
    }

    // every frame the suites need, rendered once
    let mut times: Vec<f32> = cfg.checks.iter().map(|c| c.t).collect();
    if want("loop") {
        times.push(0.0);
        let duration = cfg
            .duration
            .or_else(|| cfg.checks.iter().map(|c| c.t).fold(None, |a: Option<f32>, b| Some(a.map(|x| x.max(b)).unwrap_or(b))))
            .unwrap_or(1.0);
        times.push(duration);
    }
    times.push(t0);
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    times.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    let mut prods: BTreeMap<i64, Prod> = BTreeMap::new();
    for t in &times {
        let s = if (*t - t0).abs() < 1e-4 { None } else { Some(frame_at(*t)) };
        let s = s.as_ref().unwrap_or(scene);
        prods.insert((*t * 1000.0).round() as i64, produce(rig, s, st, &node_ids, *t));
    }
    let prod = prods.get(&((t0 * 1000.0).round() as i64)).expect("gate frame");

    // Caption placement, measured against the rect the overlay actually drew rather than against a
    // threshold on composited white pixels. The safe-zone rule measures the badge and the tag; the
    // caption is exempt by design, because the engine anchors it at bottom:54 and that is outside
    // the shorts safe zone in the engine too - it is lifted only when the film opts into the
    // shorts placement.
    if let Some(pr) = pill {
        let (w, h) = (W as usize, H as usize);
        let x0 = pr.x0.max(0.0) as usize;
        let x1 = (pr.x1 as usize).min(w.saturating_sub(1));
        let y0 = pr.y0.max(0.0) as usize;
        let y1 = (pr.y1 as usize).min(h.saturating_sub(1));
        let (mut ix0, mut iy0, mut ix1, mut iy1) = (w, h, 0usize, 0usize);
        let mut ink = 0usize;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let i = (y * w + x) * 3;
                let fr = production.unwrap_or(&[]);
                let lum = if i + 2 < fr.len() {
                    0.2126 * fr[i] as f32 + 0.7152 * fr[i + 1] as f32 + 0.0722 * fr[i + 2] as f32
                } else { 255.0 };
                if lum < 150.0 {
                    ink += 1;
                    ix0 = ix0.min(x);
                    ix1 = ix1.max(x);
                    iy0 = iy0.min(y);
                    iy1 = iy1.max(y);
                }
            }
        }
        let inside = ink > 0 && ix0 >= x0 && ix1 <= x1 && iy0 >= y0 && iy1 <= y1;
        rep.push(
            "frame",
            "caption_in_pill",
            "caption ink inside the pill".into(),
            inside,
            if inside { "info" } else { "error" },
            format!(
                "pill x{x0}..{x1} y{y0}..{y1}; caption ink x{ix0}..{ix1} y{iy0}..{iy1} ({ink} px); \
                 ink top {} px below the pill top, {} px above its bottom (engine frames: 20 / 17 one line, 20 / 24 two lines)",
                iy0.saturating_sub(y0), y1.saturating_sub(iy1)
            ),
        );
        let safe = cute3d_text::shorts_safe_zone(w, h);
        let caption_in_zone = safe.contains(&pr);
        rep.push(
            "frame",
            "pill_in_safe_zone",
            "pill inside the shorts safe zone (caption exempt by design)".into(),
            true,
            "info",
            format!(
                "caption x{x0}..{x1} y{y0}..{y1} is {} the zone x{}..{} y{}..{}; the engine anchors it at \
                 bottom:54 and the shorts placement lifts it only when the film asks for it",
                if caption_in_zone { "inside" } else { "outside" },
                safe.x0, safe.x1, safe.y0, safe.y1
            ),
        );
    }
    // the gate's frame is the production frame: same shader, same meshes, same lights,
    // and the overlay rebuilt from the same inputs
    if let Some(rgb) = production {
        // A film frame has no stored production frame to be compared against: each frame of a shot
        // is its own camera position, so the diff would report a difference for every frame and
        // teach everyone to ignore the gate. Say that it was skipped, and why.
        let film_frame = std::env::args().any(|a| a == "--film" || a == "--script");
        if film_frame {
            rep.push(
                "frame",
                "frame_match",
                "gate frame vs production frame".into(),
                true,
                "info",
                "skipped: --film renders a camera position of its own every frame, so there is no \
                 stored production frame to compare against".into(),
            );
        }
        // with an injection the scene is not the one production rendered, so there is
        // nothing to compare the frame against
        if !injected && !film_frame && std::env::var("CUTE3D_POST").is_err() {
            let (changed, total) = diff_stats(&prod.rgb, rgb, 0, None);
            let mut maxd = 0i32;
            for i in 0..(W * H) as usize {
                for c in 0..3 {
                    maxd = maxd.max((prod.rgb[i * 3 + c] as i32 - rgb[i * 3 + c] as i32).abs());
                }
            }
            rep.push(
                "frame",
                "frame_match",
                "gate frame vs production frame".into(),
                changed == 0,
                if changed == 0 { "info" } else { "error" },
                format!("{changed} of {total} pixels differ from the frame the renderer wrote (max channel delta {maxd})"),
            );
            let mut a = 0usize;
            let mut b = 0usize;
            let mut both = 0usize;
            for i in 0..(W * H) as usize {
                let prod_ink = (0..3).any(|c| (prod.beauty[i * 3 + c] as i32 - rgb[i * 3 + c] as i32).abs() > 0);
                let mine = prod.overlay_mask[i]
                    && (0..3).any(|c| (prod.beauty[i * 3 + c] as i32 - prod.rgb[i * 3 + c] as i32).abs() > 0);
                if prod_ink && mine {
                    both += 1;
                }
                if prod_ink {
                    a += 1;
                }
                if mine {
                    b += 1;
                }
            }
            let iou = if a + b == 0 { 1.0 } else { both as f32 / (a + b - both) as f32 };
            rep.push(
                "frame",
                "overlay_iou",
                "overlay reconstruction".into(),
                iou >= 0.9,
                if iou >= 0.9 { "info" } else { "warn" },
                format!("rebuilt overlay ink covers {b} px, production painted {a} px, IoU {iou:.3} (the text rules use the rebuilt spec's metrics)"),
            );
        }
    }

    if want("visibility") {
        suite_visibility(&mut rep, rig, scene, st, cfg, prod, &actors);
    }
    if want("occlusion") {
        suite_occlusion(&mut rep, rig, scene, st, cfg, prod, &actors);
    }
    if want("ground") {
        suite_ground(&mut rep, cfg, scene, &actors, &per_node);
    }
    if want("loop") {
        suite_loop(&mut rep, cfg, &prods);
    }
    if want("style") {
        suite_style(&mut rep, cfg, st, scene, prod, &actors, &gated);
    }
    if want("text") {
        let ov = overlay_frame(st, t0, true);
        let boxes = overlay_frame(st, t0, false);
        let (behind, _, _, _) = composite(&prod.beauty, &boxes);
        suite_text(&mut rep, prod, &ov, &boxes, &actors, &behind);
    }
    Outcome { report: rep }
}

// ---------------------------------------------------------------- entry point

const USAGE: &str = "usage: cute3d-render <out.png> gate [suites] [--checks PATH] [--json] [--t SECONDS] [--out DIR] [--inject NAME]
  suites: visibility occlusion ground loop style text check(all)   (default: check)
  --inject off-frame|floating|sunk|occluder|palette|motion   deliberate breakage
  gate selftest   run the injections and report whether each gate fired";

pub fn run(args: &[String], scene: &Scene, rgb: &[u8], pill: Option<cute3d_text::Rect>) -> Option<i32> {
    let start = args.iter().position(|a| a == "gate")?;
    let mut i = start + 1;
    let mut suites: Vec<String> = Vec::new();
    let mut checks_path: Option<String> = None;
    let mut json = false;
    let mut t_flag: Option<f32> = None;
    let mut out_dir: Option<String> = None;
    let mut inject_name: Option<String> = None;
    let mut selftest = false;
    while i < args.len() {
        let a = &args[i];
        match a.as_str() {
            "--checks" => {
                i += 1;
                checks_path = args.get(i).cloned();
            }
            "--t" => {
                i += 1;
                t_flag = args.get(i).and_then(|v| v.parse().ok());
            }
            "--out" => {
                i += 1;
                out_dir = args.get(i).cloned();
            }
            "--inject" => {
                i += 1;
                inject_name = args.get(i).cloned();
            }
            "--json" => json = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                return Some(0);
            }
            s if s.starts_with("--") => {
                eprintln!("gates: unknown flag {s}\n{USAGE}");
                return Some(2);
            }
            s => {
                if s == "selftest" {
                    selftest = true;
                }
                suites.push(s.to_string());
            }
        }
        i += 1;
    }
    if suites.is_empty() {
        suites.push("check".into());
    }
    let st = style();
    let t0 = t_flag
        .or_else(|| std::env::var("CUTE3D_T").ok().and_then(|v| v.parse().ok()))
        .unwrap_or(0.0);
    let rig = Rig::new();

    let base_cfg = |actors_for_defaults: &[Actor]| match &checks_path {
        Some(p) => Cfg::load(p, t0, actors_for_defaults),
        None => Ok(Cfg::defaults(t0, actors_for_defaults)),
    };
    let probe = actors(scene, 0.0).0;
    let mut cfg = match base_cfg(&probe) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("gates: {e}");
            return Some(2);
        }
    };
    if inject_name.is_some() {
        cfg.checks = vec![Check {
            t: t0,
            must: actors(scene, cfg.ground_y).0.iter().filter(|a| gated_by_default(a)).map(|a| a.name.clone()).collect(),
            min: 0.5,
            air: vec![],
            fallen: vec![],
            touch: vec![],
        }];
        if inject_name.as_deref() == Some("motion") {
            cfg.loop_required = true;
            cfg.duration = Some(1.0);
        }
    }

    if selftest {
        return Some(selftest_run(&rig, scene, st, t0, &cfg));
    }

    let out = evaluate(&rig, scene, st, t0, &cfg, &suites, Some(rgb), inject_name.as_deref(), pill);
    let rep = out.report;

    if let Some(dir) = &out_dir {
        let _ = std::fs::create_dir_all(dir);
        let target = match &inject_name {
            Some(n) => inject(scene, n, t0),
            None => clone_scene(scene),
        };
        let node_ids: Vec<u16> = (0..target.nodes.len()).map(|i| (i as u16) + 1).collect();
        let prod = produce(&rig, &target, st, &node_ids, t0);
        let _ = crate::write_png(&format!("{dir}/gate_beauty.png"), &prod.beauty, W, H);
        let _ = crate::write_png(&format!("{dir}/gate_frame.png"), &prod.rgb, W, H);
        let mut idimg = vec![0u8; (W * H * 3) as usize];
        for i in 0..(W * H) as usize {
            let v = prod.id[i] as u32;
            if v > 0 {
                idimg[i * 3] = ((v * 71) % 200 + 55) as u8;
                idimg[i * 3 + 1] = ((v * 137) % 200 + 55) as u8;
                idimg[i * 3 + 2] = ((v * 197) % 200 + 55) as u8;
            }
        }
        let _ = crate::write_png(&format!("{dir}/gate_ids.png"), &idimg, W, H);
    }

    if json {
        println!("{}", rep.json());
    } else {
        for r in &rep.rules {
            let tag = match (r.pass, r.severity) {
                (true, _) => "PASS",
                (false, "error") => "FAIL",
                (false, "warn") => "WARN",
                (false, _) => "INFO",
            };
            println!("{tag} {} {}: {}", r.rule, r.subject, r.detail);
        }
        for n in &rep.notes {
            println!("NOTE {n}");
        }
        for a in &rep.approximate {
            println!("APPROXIMATE {a}");
        }
        let fails = rep.fails();
        if fails.is_empty() {
            println!("CHECK PASS ({} rules)", rep.rules.len());
        } else {
            let list: Vec<String> = fails.iter().take(8).map(|r| format!("{} {}", r.rule, r.subject)).collect();
            println!("CHECK FAIL ({}) : {}", fails.len(), list.join("; "));
        }
    }
    Some(if rep.fails().is_empty() { 0 } else { 1 })
}

/// Each case breaks the scene one way and names the rule that has to fire.
fn selftest_run(rig: &Rig, scene: &Scene, st: Style, t0: f32, base: &Cfg) -> i32 {
    // The palette rule is not here on purpose: it compares a node's rendered pixels with
    // its declared colour, and a scene's declared colour is the render input, so no
    // rearrangement of a scene can make it fire. It fires on a shading or colour-space
    // error, which needs a change in the renderer to inject.
    let cases: [(&str, &str, &str, &[&str]); 6] = [
        ("baseline", "", "none", &["check"]),
        ("off-frame", "off-frame", "visibility", &["visibility"]),
        ("floating", "floating", "ground", &["ground"]),
        ("sunk", "sunk", "ground", &["ground"]),
        ("occluder", "occluder", "occluder", &["occlusion"]),
        ("motion", "motion", "loop", &["loop"]),
    ];
    let mut failed = 0;
    for (label, inj, expect, suites) in cases {
        let suites: Vec<String> = suites.iter().map(|s| s.to_string()).collect();
        let mut cfg = Cfg {
            checks: base.checks.clone(),
            ground_y: base.ground_y,
            ground_exempt: base.ground_exempt.clone(),
            no_face: base.no_face.clone(),
            face_actors: base.face_actors.clone(),
            loop_required: base.loop_required,
            loop_max: base.loop_max,
            duration: base.duration,
            tol: base.tol,
            min_pct: base.min_pct,
            proportions: base.proportions.clone(),
        };
        if inj == "motion" {
            cfg.loop_required = true;
            cfg.duration = Some(1.0);
        }
        let target = if inj.is_empty() { clone_scene(scene) } else { inject(scene, inj, t0) };
        // the subject's name is the same after injection; the must list is rebuilt so a
        // moved actor is still the one gated
        cfg.checks = vec![Check {
            t: t0,
            must: actors(&target, cfg.ground_y).0.iter().filter(|a| gated_by_default(a)).map(|a| a.name.clone()).collect(),
            min: 0.5,
            air: vec![],
            fallen: vec![],
            touch: vec![],
        }];
        let inj_opt = if inj.is_empty() { None } else { Some(inj) };
        let out = evaluate(rig, scene, st, t0, &cfg, &suites, None, inj_opt, None);
        let hit = out.report.rules.iter().any(|r| !r.pass && r.severity == "error" && (expect == "none" || r.rule == expect));
        let ok = if expect == "none" { out.report.fails().is_empty() } else { hit };
        if !ok {
            failed += 1;
        }
        let detail = out
            .report
            .rules
            .iter()
            .filter(|r| !r.pass && r.severity == "error")
            .take(2)
            .map(|r| format!("{} {}", r.rule, r.subject))
            .collect::<Vec<_>>()
            .join("; ");
        println!(
            "{} selftest {label}: {}",
            if ok { "PASS" } else { "FAIL" },
            if expect == "none" {
                if detail.is_empty() { "clean scene reports no failure".to_string() } else { format!("expected no failure, got {detail}") }
            } else if hit {
                format!("{expect} fired: {detail}")
            } else {
                format!("{expect} did NOT fire (failures seen: {})", if detail.is_empty() { "none".to_string() } else { detail })
            }
        );
    }
    let verdict = if failed == 0 { "PASS".to_string() } else { format!("FAIL ({failed})") };
    println!("SELFTEST {verdict}");
    if failed == 0 {
        0
    } else {
        1
    }
}
