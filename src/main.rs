//! cute3d-render: the cute3d look rendered by wgpu, in Rust.
//!
//! Stage one: a scene of cute3d primitives (sphere, box, capsule, cone, torus,
//! circle), the chibi character built the way the JS engine builds it, the
//! engine's lights (hemisphere + two directionals, one casting shadows), ACES
//! tone mapping at the engine's exposure, rendered offscreen to a PNG.
//!
//! The bar is visual: a frame here has to read the same as the engine's frame.
//! Software rasterisers differ in rounding, so the comparison is a measured
//! image difference plus the eye, never a byte comparison.

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;
use glam::{Mat3, Mat4, Quat, Vec3, Vec4};
use std::f32::consts::PI;

mod props;
mod openfx; // OpenFX attack effects (MIT) sprite-sheet slash, hand-anchored
#[cfg(feature = "csg-props")]
mod props_csg; // csgrs CSG props -> GLB, feature csg-props
mod textures;
mod canvas;
mod texpass;
mod gallery;
mod gates;
mod frame_gate;
mod probe;
mod filmcheck; // film_checks.py as a subcommand: same rules, same lines, no Python
mod authoring;
mod verify;
mod ledger; // facts.json / facts.mjs as a subcommand: same rules, same bytes, no Node
mod captions; // captions.mjs as a subcommand: the same .srt and .vtt bytes, no Node
mod cues; // cues.mjs as a subcommand: the same cue sheet bytes, no Node
mod soundcheck; // track.mjs check: the delivered file's loudness, peak and shape, no Node
mod sidecar; // sidecar.mjs read half + render.mjs's writer, and the encode that makes it honest
mod lock; // not ported on purpose: approved-shot shas are the page's frames, not this renderer's
mod cut; // track.mjs cut and analyze as subcommands: the music bed cut to the film, no Node
mod lipsync; // the voice drives the mouth: LPC formants to five shapes, one per frame
mod mix; // track.mjs mix as a subcommand: the cue sheet's effects over a music bed, one wav + mix.json
mod phys; // baked physics: the table reader and the draw pass, no solver
#[cfg(feature = "physics")]
mod phys_bake; // the Rapier bake (feature physics) that writes the table `phys` reads
// style_data is a support module: build.rs already registers every src/style_*.rs, so it needs no
// `mod` line here - adding one collides with the generated registry.

/// One actor from the film file: a name for the error messages, where it stands, and how.

#[derive(Clone)]
struct ActorCue { name: String, x: f32, z: f32, pose: u8, mood: u8, yaw: f32, gesture: u8 }
/// Every actor the file describes, set while parsing and read while the characters are built.
static FILM_ACTORS: std::sync::OnceLock<Vec<ActorCue>> = std::sync::OnceLock::new();
/// Props the film names, with their place: (model, x, z, yaw). Empty means "the default grid".
pub static FILM_PROPS: std::sync::OnceLock<Vec<(String, f32, f32, f32, Option<(usize, usize)>)>> = std::sync::OnceLock::new();
/// The stage a film file names for itself: blocky, paper, props, textures, test.
pub static FILM_SCENE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
include!(concat!(env!("OUT_DIR"), "/registry.rs"));
/// `plan <path> <name>` in a film: the plan a style shot runs. Film-wide when unindented, one shot's
/// when indented, exactly like `actor` and `prop`. A style asks per frame, so one film can run two.
pub static FILM_PLANS: std::sync::OnceLock<Vec<(usize, usize, String, String)>> = std::sync::OnceLock::new();
/// `cutaway probe` in a film: the equivalent of CUTE3D_CUTAWAY=probe, so a file does not need env.
pub static FILM_CUTAWAY_PROBE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

/// The plan named for this frame, if the film names one.
pub fn plan_for_frame(f: usize) -> Option<(String, String)> {
    let v = FILM_PLANS.get()?;
    v.iter().find(|(a, b, _, _)| f >= *a && f < *b).map(|(_, _, p, n)| (p.clone(), n.clone()))
}

pub const FILM_SCENES: [&str; 9] = ["blocky", "paper", "props", "textures", "test", "cutaway", "board", "sticker", "2d"];

/// The style contract. A style file implements wants(ctx), is_pass(shots) and run_ctx(ctx);
/// build.rs emits STYLE_ENTRIES over every file that does, and main makes exactly one pass over it.
/// A pass is selected by the style id the film names (ctx.style_id); a CLI style by ctx.args.
pub struct PlanRef<'a> { pub path: &'a str, pub name: &'a str }
pub struct StyleCtx<'a> {
    pub args: &'a [String],
    pub w: usize,
    pub h: usize,
    pub shots: &'a [FilmShot],
    pub plan: Option<PlanRef<'a>>,
    pub style_id: Option<&'a str>,
}
pub struct StyleEntry {
    pub name: &'static str,
    pub wants: fn(&StyleCtx) -> bool,
    pub is_pass: fn(&[FilmShot]) -> bool,
    pub run: fn(&StyleCtx) -> i32,
}
/// Exactly one entry may claim a run. Two claimants is a loud stop, never a silent first-wins:
/// a generated table where the order decides is the same failure as a match arm going dark.
fn style_dispatch(ctx: &StyleCtx, by_pass: bool) -> Option<i32> {
    let mut hit: Option<&StyleEntry> = None;
    for e in STYLE_ENTRIES {
        let claims = if by_pass { (e.is_pass)(ctx.shots) } else { (e.wants)(ctx) };
        if claims {
            if let Some(prev) = hit {
                eprintln!("STYLE COLLISION: {} and {} both claim this run (pass={})", prev.name, e.name, by_pass);
                std::process::exit(2);
            }
            hit = Some(e);
        }
    }
    hit.map(|e| (e.run)(ctx))
}
/// The frame a kit belongs in, read from its own reference still.
fn ref_size(name: &str) -> Option<(usize, usize)> {
    let b = std::fs::read(std::path::Path::new("harness").join(name).join("engine-reference.png")).ok()?;
    if b.len() < 24 || &b[1..4] != b"PNG" { return None; }
    let w = u32::from_be_bytes([b[16], b[17], b[18], b[19]]) as usize;
    let h = u32::from_be_bytes([b[20], b[21], b[22], b[23]]) as usize;
    if w == 0 || h == 0 { None } else { Some((w, h)) }
}

fn list_kits() -> i32 {
    println!("PLATE t={} probe={} (build.rs)", PLATE_T, PLATE_PROBE);
    for (name, _) in KITS {
        let still = std::path::Path::new("harness").join(name).join("engine-reference.png");
        let last = std::path::Path::new("harness").join(name).join("last-compare.txt");
        let measured = std::fs::read_to_string(&last).map(|v| v.trim().to_string()).unwrap_or_else(|_| "unmeasured".to_string());
        let size = match ref_size(name) {
            Some((w, h)) => format!("{w}x{h} (reference)"),
            None => format!("{}x{} (default, no reference)", W, H),
        };
        println!("{:<16} still: {:<3} size: {:<24} last: {}", name, if still.exists() { "yes" } else { "no" }, size, measured);
    }
    println!("{} kits, {} styles, {} unconverted ({}), {} support modules", KITS.len(), STYLES.len(), STYLES_UNCONVERTED.len(), STYLES_UNCONVERTED.join(", "), STYLE_MODULES.len());
    println!("styles with a dispatch entry: {}", STYLE_ENTRIES.iter().map(|e| e.name).collect::<Vec<_>>().join(", "));
    0
}

/// `--kit <name>`: render one kit's driver plate at the suite's own point.
fn run_kit(args: &[String]) -> i32 {
    let name = match args.iter().position(|a| a == "--kit").and_then(|k| args.get(k + 1)) {
        Some(n) => n.clone(),
        None => { eprintln!("usage: --kit <name> <out.png> [--size WxH] [--t sec] [--probe]"); return 2; }
    };
    let out = args.first().cloned().unwrap_or_else(|| format!("{name}.png"));
    let (mut w, mut h) = ref_size(&name).unwrap_or((W as usize, H as usize));
    if let Some(k) = args.iter().position(|a| a == "--size") {
        if let Some(v) = args.get(k + 1).and_then(|v| v.split_once('x')) {
            if let (Ok(a), Ok(b)) = (v.0.parse(), v.1.parse()) { w = a; h = b; }
        }
    }
    let t = args.iter().position(|a| a == "--t").and_then(|k| args.get(k + 1)).and_then(|v| v.parse().ok()).unwrap_or(PLATE_T);
    let probe = args.iter().any(|a| a == "--probe") || PLATE_PROBE;
    match KITS.iter().find(|(n, _)| *n == name) {
        Some((_, plate)) => { let rgb = plate(w, h, t, probe); write_png(&out, &rgb, w as u32, h as u32).expect("write kit plate"); println!("KIT {name} t={t} probe={probe} -> {out}"); 0 }
        None => { eprintln!("no kit named {name} (have: {})", KITS.iter().map(|(n, _)| *n).collect::<Vec<_>>().join(", ")); 2 }
    }
}

/// The film's soundtrack, named by `audio <path>`.
pub static FILM_AUDIO: std::sync::OnceLock<String> = std::sync::OnceLock::new();
/// Frames per second the file declares; audio cues are placed by frame and written in seconds.
pub static FILM_FPS: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
/// Caption placement the film asks for: true is the engine's, false is the Shorts-safe lift.
pub static FILM_CAPTION_ENGINE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();

/// MSAA sample count for the colour pass (CUTE3D_MSAA, default 4). Without it every
/// saturated edge crawls/shimmers as the camera moves (Backward Town v3 defect).
pub fn msaa_count() -> u32 {
    match std::env::var("CUTE3D_MSAA").ok().and_then(|v| v.parse::<u32>().ok()) {
        Some(n @ (1 | 2 | 4 | 8)) => n,
        _ => 4,
    }
}
const W: u32 = 720;
const H: u32 = 1280;

/// The size a film asks for: its own `size` line, or `--size WxH` on the command line, which wins.
/// Absent, the frame is W x H, exactly as it has always been, so no existing film changes.
pub static FILM_SIZE: std::sync::OnceLock<(u32, u32)> = std::sync::OnceLock::new();
pub fn frame_size() -> (u32, u32) {
    *FILM_SIZE.get().unwrap_or(&(W, H))
}

// ---------------------------------------------------------------- scene data

#[derive(Clone, Copy, PartialEq)]
enum Prim {
    Sphere,
    Box,
    Capsule,
    Cone,
    Torus,
    Circle,
    Cyl,
    Lathe,
    RBox,
}

#[derive(Clone, Copy)]
struct Xf {
    t: Vec3,
    q: Quat, // rotation as a quaternion, so group rotations compose instead of summing Euler angles
    s: Vec3,
}

impl Xf {
    fn at(t: Vec3) -> Xf {
        Xf { t, q: Quat::IDENTITY, s: Vec3::ONE }
    }
    fn rot(mut self, r: Vec3) -> Xf {
        self.q = Quat::from_euler(glam::EulerRot::XYZ, r.x, r.y, r.z);
        self
    }
    fn scale(mut self, s: Vec3) -> Xf {
        self.s = s;
        self
    }
    fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.s, self.q, self.t)
    }
}

struct Node {
    prim: Prim,
    xf: Xf,
    color: u32,
    rough: f32,
    casts: bool,
    params: [f32; 4], // prim-specific: sphere r / box w,h,d / capsule r,len / cone r,h / torus R,r
}

struct Scene {
    nodes: Vec<Node>,
    cam_pos: Vec3,
    cam_look: Vec3,
    fov_deg: f32,
    /// dutch angle: camera.rotation.z after lookAt, in radians
    roll: f32,
    /// Named actors: (name, node indices). A story declares its own actors here so the gates
    /// measure what the story means by "the character" instead of guessing from the graph.
    actor_map: Vec<(String, Vec<usize>)>,
    /// Walking limbs for film actors: (actor, node, world pivot, swing factor, phase).
    /// Animated per frame in the render loop so walkers stride instead of gliding.
    walk_limbs: Vec<(String, usize, Vec3, f32, f32, u8)>, // + mode: 0 stride 1 wave
}

fn srgb_to_linear(c: u32) -> Vec3 {
    let f = |v: u8| {
        let s = v as f32 / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    Vec3::new(
        f(((c >> 16) & 0xff) as u8),
        f(((c >> 8) & 0xff) as u8),
        f((c & 0xff) as u8),
    )
}

// ---------------------------------------------------------------- the builders
// Same recipes as cute3d.js: sphere(r, 24, 18), capsule(r, len, 6, 18),
// box(w,h,d), cone(r, h, 28), torus(R, r, 10, 28), circle(r, 48).

struct Builder {
    nodes: Vec<Node>,
}

impl Builder {
    fn new() -> Builder {
        Builder { nodes: Vec::new() }
    }
    fn push(&mut self, prim: Prim, xf: Xf, color: u32, params: [f32; 4]) {
        self.nodes.push(Node { prim, xf, color, rough: 0.85, casts: true, params });
    }
    fn sphere(&mut self, r: f32, color: u32, t: Vec3) {
        self.push(Prim::Sphere, Xf::at(t), color, [r, 0.0, 0.0, 0.0]);
    }
    fn sphere_part(&mut self, r: f32, color: u32, t: Vec3, rot: Vec3, theta: f32) {
        self.push(Prim::Sphere, Xf::at(t).rot(rot), color, [r, theta, 0.0, 0.0]);
    }
    fn sphere_s(&mut self, r: f32, color: u32, t: Vec3, s: Vec3) {
        self.push(Prim::Sphere, Xf::at(t).scale(s), color, [r, 0.0, 0.0, 0.0]);
    }
    fn capsule(&mut self, r: f32, len: f32, color: u32, t: Vec3) -> usize {
        self.push(Prim::Capsule, Xf::at(t), color, [r, len, 0.0, 0.0]);
        self.nodes.len() - 1
    }
    fn capsule_s(&mut self, r: f32, len: f32, color: u32, t: Vec3, s: Vec3) -> usize {
        self.push(Prim::Capsule, Xf::at(t).scale(s), color, [r, len, 0.0, 0.0]);
        self.nodes.len() - 1
    }
    fn boxp(&mut self, w: f32, h: f32, d: f32, color: u32, t: Vec3) {
        self.push(Prim::Box, Xf::at(t), color, [w, h, d, 0.0]);
    }
    fn cone(&mut self, r: f32, h: f32, color: u32, t: Vec3) {
        self.push(Prim::Cone, Xf::at(t), color, [r, h, 0.0, 0.0]);
    }
    fn torus(&mut self, big: f32, small: f32, color: u32, t: Vec3, rot: Vec3) {
        self.push(Prim::Torus, Xf::at(t).rot(rot), color, [big, small, 0.0, 0.0]);
    }
    fn push_rot(&mut self, prim: Prim, xf: Xf, color: u32, params: [f32; 4]) {
        self.push(prim, xf, color, params);
    }
    fn rbox(&mut self, w: f32, h: f32, d: f32, color: u32, t: Vec3, r: f32) {
        self.push(Prim::RBox, Xf::at(t), color, [w, h, d, r]);
    }
    fn rbox_unlit(&mut self, w: f32, h: f32, d: f32, color: u32, t: Vec3, r: f32) {
        let n = self.nodes.len();
        self.push(Prim::RBox, Xf::at(t), color, [w, h, d, r]);
        self.nodes[n].rough = -1.0;
    }
    fn decal_circle(&mut self, r: f32, color: u32, t: Vec3) {
        let n = self.nodes.len();
        self.push(Prim::Circle, Xf::at(t), color, [r, 0.0, 0.0, 0.0]);
        self.nodes[n].rough = -1.0;
    }
    fn decal_sector(&mut self, r: f32, a0: f32, len: f32, color: u32, t: Vec3) {
        let n = self.nodes.len();
        self.push(Prim::Circle, Xf::at(t), color, [r, a0, len, 0.0]);
        self.nodes[n].rough = -1.0;
    }
    fn ncast(&mut self) {
        if let Some(n) = self.nodes.last_mut() { n.casts = false; }
    }
    fn decal_arc(&mut self, r: f32, tube: f32, color: u32, t: Vec3, rot: Vec3, arc: f32) {
        let n = self.nodes.len();
        self.push(Prim::Torus, Xf::at(t).rot(rot), color, [r, tube, arc, 0.0]);
        self.nodes[n].rough = -1.0;
    }
    fn decal_plane(&mut self, w: f32, h: f32, color: u32, t: Vec3, rot: Vec3) {
        let n = self.nodes.len();
        self.push(Prim::Box, Xf::at(t).rot(rot), color, [w, h, 0.001, 0.0]);
        self.nodes[n].rough = -1.0;
    }
    fn cone_n(&mut self, r: f32, h: f32, color: u32, t: Vec3, seg: f32) {
        self.push(Prim::Cone, Xf::at(t), color, [r, h, seg, 0.0]);
    }
    fn cyln(&mut self, r: f32, h: f32, color: u32, t: Vec3, seg: f32) {
        self.push(Prim::Cyl, Xf::at(t), color, [r, r, h, seg]);
    }
    fn cyl(&mut self, r0: f32, r1: f32, h: f32, color: u32, t: Vec3) {
        self.push(Prim::Cyl, Xf::at(t), color, [r0, r1, h, 32.0]);
    }
    fn lathe(&mut self, profile: usize, color: u32, t: Vec3, sc: Vec3) {
        self.push(Prim::Lathe, Xf::at(t).scale(sc), color, [profile as f32, 0.0, 0.0, 0.0]);
    }
    fn torus_arc(&mut self, big: f32, small: f32, color: u32, t: Vec3, rot: Vec3, arc: f32) {
        self.push(Prim::Torus, Xf::at(t).rot(rot), color, [big, small, arc, 0.0]);
    }
    fn circle(&mut self, r: f32, color: u32, t: Vec3, rot: Vec3) {
        self.push(Prim::Circle, Xf::at(t).rot(rot), color, [r, 0.0, 0.0, 0.0]);
    }
    fn set_rot(&mut self, i: usize, r: Vec3) {
        self.nodes[i].xf.q = Quat::from_euler(glam::EulerRot::XYZ, r.x, r.y, r.z);
    }
    fn set_scale(&mut self, i: usize, s: Vec3) {
        self.nodes[i].xf.s = s;
    }
    fn set_pos(&mut self, i: usize, t: Vec3) {
        self.nodes[i].xf.t = t;
    }
}

struct ChibiOpts {
    skin: u32,
    coat: u32,
    pants: u32,
    hat: u32,
    hair: u32,
    scarf: Option<u32>,
    backpack: Option<u32>,
}

impl Default for ChibiOpts {
    fn default() -> Self {
        ChibiOpts {
            skin: 0xffd9b3,
            coat: 0xff7b3d,
            pants: 0x2b4c8c,
            hat: 0xff5d5d,
            hair: 0x6b4429,
            scarf: None,
            backpack: None,
        }
    }
}

/// cute3d's chibi(), node for node, at the group's origin.
fn chibi(b: &mut Builder, o: &ChibiOpts) {
    for sx in [-1.0f32, 1.0] {
        b.capsule(0.13, 0.24, o.pants, Vec3::new(sx * 0.19, 0.52 - 0.2, 0.0));
        b.sphere_s(0.16, 0x4a3421, Vec3::new(sx * 0.19, 0.52 - 0.44, 0.09), Vec3::new(1.0, 0.62, 1.45));
    }
    b.sphere_s(0.44, o.pants, Vec3::new(0.0, 0.6, 0.0), Vec3::new(1.0, 0.72, 0.88));
    b.capsule_s(0.42, 0.36, o.coat, Vec3::new(0.0, 0.96, 0.0), Vec3::new(1.0, 1.0, 0.88));
    b.sphere_s(0.3, o.coat, Vec3::new(0.0, 0.78, 0.3), Vec3::new(1.1, 0.8, 0.55));
    if let Some(pack) = o.backpack {
        b.capsule_s(0.3, 0.34, pack, Vec3::new(0.0, 1.0, -0.42), Vec3::new(1.0, 1.0, 0.62));
        b.sphere(0.13, 0xffd93d, Vec3::new(0.0, 1.38, -0.44));
    }
    if let Some(scarf) = o.scarf {
        b.torus(0.28, 0.1, scarf, Vec3::new(0.0, 1.26, 0.04), Vec3::new(PI / 2.25, 0.0, 0.0));
        let i = b.capsule_s(0.09, 0.22, scarf, Vec3::new(0.12, 0.94, 0.38), Vec3::new(1.0, 1.0, 0.55));
        b.set_rot(i, Vec3::new(0.0, 0.0, -0.25));
    }
    for side in [-1.0f32, 1.0] {
        b.sphere(0.18, o.coat, Vec3::new(side * 0.44, 1.14 - 0.02, 0.0));
        b.capsule(0.11, 0.3, o.coat, Vec3::new(side * 0.44 + side * 0.05, 1.14 - 0.3, 0.0));
        b.sphere(0.135, o.skin, Vec3::new(side * 0.44 + side * 0.08, 1.14 - 0.58, 0.0));
    }
    // head group at y = 1.82
    let hy = 1.82f32;
    b.sphere(0.63, o.skin, Vec3::new(0.0, hy, 0.0));
    for sx in [-1.0f32, 1.0] {
        b.sphere_s(0.14, o.skin, Vec3::new(sx * 0.62, hy - 0.05, 0.0), Vec3::new(0.55, 1.0, 0.8));
    }
    // winter hat: dome + brim + pompom, group at (0, 0.42, -0.03), rotation.x -0.1
    // hair cap: partial sphere over the skull, tilted forward so the fringe shows
    b.sphere_part(0.66, o.hair, Vec3::new(0.0, hy + 0.07, -0.05), Vec3::new(-0.38, 0.0, 0.0), PI * 0.52);
    // hat group: dome + brim + pompom, at head-local (0, 0.42, -0.03) pitched -0.1 rad
    let hat_y = hy + 0.42;
    let hat_start = b.nodes.len();
    b.sphere_s(0.58, o.hat, Vec3::new(0.0, hat_y + 0.08, -0.03), Vec3::new(1.0, 0.72, 1.0));
    b.torus(0.55, 0.11, 0xffffff, Vec3::new(0.0, hat_y - 0.02, -0.03), Vec3::new(PI / 2.0, 0.0, 0.0));
    b.sphere(0.16, 0xffffff, Vec3::new(0.0, hat_y + 0.52, -0.03));
    pitch(b, hat_start, Vec3::new(0.0, hat_y, -0.03), -0.1);
    for sx in [-1.0f32, 1.0] {
        b.sphere_s(0.082, 0x2b2118, Vec3::new(sx * 0.23, hy + 0.02, 0.57), Vec3::new(1.0, 1.35, 0.55));
        b.sphere(0.03, 0xffffff, Vec3::new(sx * 0.23 - 0.028, hy + 0.075, 0.625));
        let i = b.capsule(0.028, 0.1, o.hair, Vec3::new(sx * 0.24, hy + 0.24, 0.56));
        b.set_rot(i, Vec3::new(0.0, 0.0, PI / 2.0 + sx * 0.18));
        b.sphere_s(0.13, 0xffa8b8, Vec3::new(sx * 0.4, hy - 0.17, 0.47), Vec3::new(1.0, 0.68, 0.42));
    }
    b.sphere(0.055, 0xf2b98a, Vec3::new(0.0, hy - 0.09, 0.62));
    b.torus_arc(0.1, 0.026, 0x9c4a2f, Vec3::new(0.0, hy - 0.2, 0.58), Vec3::new(0.0, 0.0, PI), PI);
}

// Rotate a range of nodes about X through `pivot` (a group's rotation, applied to its children).
fn pitch(b: &mut Builder, from: usize, pivot: Vec3, ang: f32) {
    let (s, c) = ang.sin_cos();
    for n in b.nodes[from..].iter_mut() {
        let p = n.xf.t - pivot;
        n.xf.t = pivot + Vec3::new(p.x, p.y * c - p.z * s, p.y * s + p.z * c);
        n.xf.q = Quat::from_rotation_x(ang) * n.xf.q;
    }
}

fn translate(b: &mut Builder, from: usize, by: Vec3, yaw: f32) {
    let (s, c) = yaw.sin_cos();
    for n in b.nodes[from..].iter_mut() {
        let p = n.xf.t;
        n.xf.t = Vec3::new(by.x + p.x * c + p.z * s, by.y + p.y, by.z - p.x * s + p.z * c);
        n.xf.q = Quat::from_rotation_y(yaw) * n.xf.q;
    }
}

// ---------------------------------------------------------------- test scene

// snowfall(), as the engine seeds and updates it: count flakes over an area x height
// volume, falling at per-flake speed with a sine sway and a wind drift.
fn snow(b: &mut Builder, count: u32, area: f32, height: f32, t: f32, wind: f32) {
    for i in 0..count {
        let fi = i as f32;
        let x0 = (fi * 37.7) % area - area / 2.0;
        let y0 = (fi * 53.3) % height;
        let z = (fi * 29.1) % 7.0 - 3.5;
        let sp = 0.55 + ((fi * 13.0) % 10.0) / 14.0;
        let y = height - ((y0 + t * sp * 1.6) % height) - 3.4;
        let x = x0 + (t * 1.3 + fi).sin() * 0.22 + wind * ((t * sp) % 2.2);
        let n = b.nodes.len();
        b.sphere(0.014, 0xffffff, Vec3::new(x, y, z));
        b.nodes[n].casts = false;
    }
}


// paper.js person(): slim limbs, lathe torso, Lambert colours.
fn paper_person(b: &mut Builder, top: u32, pants: u32, hair: u32, skin: u32) {
    for s in [-1.0f32, 1.0] {
        // hip -> thigh -> knee -> shin -> shoe
        b.sphere(0.115, pants, Vec3::new(s * 0.135, 1.15, 0.0));
        b.cyl(0.115, 0.11, 0.52, pants, Vec3::new(s * 0.135, 1.15 - 0.26, 0.0));
        b.sphere(0.11, pants, Vec3::new(s * 0.135, 1.15 - 0.52, 0.0));
        b.cyl(0.11, 0.08, 0.52, pants, Vec3::new(s * 0.135, 0.63 - 0.26, 0.0));
        b.sphere(0.08, pants, Vec3::new(s * 0.135, 0.63 - 0.52, 0.0));
        b.sphere_s(0.12, 0x34302f, Vec3::new(s * 0.135, 0.06, 0.07), Vec3::new(1.0, 0.6, 1.6));
    }
    b.lathe(0, top, Vec3::new(0.0, 1.08, 0.0), Vec3::new(1.0, 1.0, 0.68));
    b.sphere_s(0.24, pants, Vec3::new(0.0, 1.11, 0.0), Vec3::new(1.0, 0.42, 0.62));
    for s in [-1.0f32, 1.0] {
        // shoulder -> upper arm -> elbow -> forearm -> hand + thumb
        b.sphere(0.105, top, Vec3::new(s * 0.3, 1.82, 0.0));
        b.cyl(0.105, 0.08, 0.4, top, Vec3::new(s * 0.3, 1.82 - 0.2, 0.0));
        b.sphere(0.08, top, Vec3::new(s * 0.3, 1.42, 0.0));
        b.cyl(0.08, 0.055, 0.38, top, Vec3::new(s * 0.3, 1.42 - 0.19, 0.0));
        b.sphere(0.055, top, Vec3::new(s * 0.3, 1.42 - 0.38, 0.0));
        b.sphere_s(0.085, skin, Vec3::new(s * 0.3, 0.95, 0.0), Vec3::new(0.8, 1.15, 0.55));
        b.sphere_s(0.035, skin, Vec3::new(s * 0.3 - s * 0.065, 0.99, 0.02), Vec3::new(1.0, 1.7, 1.0));
    }
    b.cyl(0.09, 0.1, 0.2, skin, Vec3::new(0.0, 2.02, 0.0));
    // head
    let hy = 2.34;
    b.sphere_s(0.3, skin, Vec3::new(0.0, hy, 0.0), Vec3::new(0.95, 1.08, 0.93));
    for s in [-1.0f32, 1.0] {
        b.sphere_s(0.07, skin, Vec3::new(s * 0.285, hy - 0.02, 0.0), Vec3::new(0.6, 1.0, 0.7));
        b.push_rot(Prim::Box, Xf::at(Vec3::new(s * 0.11, hy + 0.09, 0.283)).rot(Vec3::new(0.0, 0.0, -s * 0.08)), hair, [0.085, 0.018, 0.02, 0.0]);
        b.sphere_s(0.028, 0x222020, Vec3::new(s * 0.11, hy + 0.02, 0.272), Vec3::new(1.0, 1.3, 0.6));
    }
    b.sphere_s(0.04, 0xc98f6a, Vec3::new(0.0, hy - 0.06, 0.285), Vec3::new(0.8, 1.2, 1.0));
    b.sphere_s(0.045, 0x8a3f37, Vec3::new(0.0, hy - 0.16, 0.265), Vec3::new(1.2, 0.3, 0.4));
    b.sphere_part(0.325, hair, Vec3::new(0.0, hy + 0.03, -0.025), Vec3::new(-0.5, 0.0, 0.0), 1.45);
    for (x, y, r, a) in [(-0.14f32, 0.22f32, 0.13f32, 0.5f32), (0.02, 0.25, 0.14, -0.3), (0.17, 0.2, 0.11, -0.6)] {
        b.push_rot(Prim::Sphere, Xf::at(Vec3::new(x, hy + y, 0.17)).rot(Vec3::new(0.0, 0.0, a)).scale(Vec3::new(1.2, 0.55, 0.7)), hair, [r, 0.0, 0.0, 0.0]);
    }
}

fn paper_scene() -> Scene {
    let mut b = Builder::new();
    // floor + wall, as paper's set builders do
    b.push_rot(Prim::Box, Xf::at(Vec3::new(0.0, -0.1, 0.0)), 0xecd19d, [30.0, 0.2, 30.0, 0.0]);
    b.push_rot(Prim::Box, Xf::at(Vec3::new(0.0, 6.0, -3.4)), 0x4d7a69, [30.0, 12.0, 0.4, 0.0]);
    paper_person(&mut b, 0xb95a50, 0x486078, 0x46302b, 0xdca77f);
    Scene { nodes: b.nodes, cam_pos: Vec3::new(0.0, 2.2, 6.4), cam_look: Vec3::new(0.0, 1.55, 0.0), fov_deg: 24.0, roll: 0.0, actor_map: Vec::new(), walk_limbs: Vec::new() }
}


// blocky.js blockyChar() with the default mood (happy) and flat hair.
#[derive(Clone, Copy)]
struct BlockyOpts {
    shirt: u32,
    pants: u32,
    skin: u32,
    hair_color: u32,
    brows: u32,
    hair: u8,   // 0 flat 1 spiky 2 cap 3 bun 4 bald 5 curly 6 pigtails
    pose: u8,   // 0 stand 1 sit 2 walk - the file's word, so pose is data rather than an env switch
    walk_t: f32, // phase for pose 2
    mood: u8,   // index into BLOCKY_FACES
    glasses: bool,
    freckles: bool,
    lashes: bool,
    tie: Option<u32>,
    apron: Option<u32>,
    bowtie: Option<u32>,
    stripes: Option<u32>,
    earrings: Option<u32>,
    bag: Option<u32>,
    mustache: Option<u32>,
    gesture: u8, // 0 none 1 wave 2 grab 3 hug 4 reach 5 reach_left
}
impl Default for BlockyOpts {
    fn default() -> Self {
        BlockyOpts {
            shirt: 0xf4f4f2, pants: 0x23232a, skin: 0xe8b48a, hair_color: 0x17120f, brows: 0x17120f,
            hair: 0, mood: 1, pose: 0, walk_t: 0.0, glasses: false, freckles: false, lashes: false,
            tie: None, apron: None, bowtie: None, stripes: None, earrings: None, bag: None, mustache: None, gesture: 0,
        }
    }
}

// [eyeScale, happyEyes, browY, browTilt, mouth, blush, sweat] - blocky.js FACES
const BLOCKY_FACES: [(f32, bool, f32, f32, u8, bool, bool); 8] = [
    (1.0, false, 0.14, 0.0, 4, false, false),   // neutral: flat mouth
    (1.0, false, 0.15, -0.08, 0, false, false), // happy: smile
    (1.0, true, 0.16, -0.12, 2, true, false),   // joy: happy eyes, open mouth, blush
    (1.45, false, 0.19, 0.0, 3, false, false),  // surprised: oh
    (1.3, false, 0.17, -0.4, 3, false, true),   // scared
    (0.9, false, 0.15, -0.35, 1, false, true),  // worried: frown
    (0.7, false, 0.11, 0.4, 4, false, false),   // stern
    (0.55, false, 0.13, 0.15, 0, false, false), // smug
];

fn blocky_char(b: &mut Builder, o: &BlockyOpts) -> Vec<(usize, Vec3, f32, u8)> {
    let (shirt, pants, skin, hc) = (o.shirt, o.pants, o.skin, o.hair_color);
    // legs
    let mut leg_idx = [0usize; 2];
    for (i, s) in [-1.0f32, 1.0].iter().enumerate() {
        leg_idx[i] = b.nodes.len();
        b.rbox(0.47, 1.0, 0.5, pants, Vec3::new(s * 0.25, 0.5, 0.0), 0.04);
    }
    let body_start = b.nodes.len();
    // body (group at y=1.0, box centred at +0.5 -> absolute 1.5)
    b.rbox(1.0, 1.0, 0.52, shirt, Vec3::new(0.0, 1.5, 0.0), 0.07);
    if let Some(c) = o.stripes {
        for y in [1.22f32, 1.5, 1.78] {
            b.rbox(1.02, 0.1, 0.54, c, Vec3::new(0.0, y, 0.0), 0.03);
            b.ncast();
        }
    }
    if let Some(c) = o.tie {
        if o.apron.is_none() && o.bowtie.is_none() {
            b.rbox(0.13, 0.1, 0.03, c, Vec3::new(0.0, 1.9, 0.29), 0.0);
            b.ncast();
            b.rbox(0.15, 0.6, 0.02, c, Vec3::new(0.0, 1.55, 0.285), 0.0);
            b.ncast();
        }
    }
    if let Some(c) = o.apron {
        b.rbox(0.7, 0.72, 0.04, c, Vec3::new(0.0, 1.3, 0.29), 0.0);
        b.ncast();
        b.rbox(0.3, 0.2, 0.03, 0xffffff, Vec3::new(0.0, 1.3, 0.32), 0.0);
        b.ncast();
    }
    if let Some(c) = o.bowtie {
        for k in [-1.0f32, 1.0] {
            b.rbox(0.16, 0.13, 0.05, c, Vec3::new(k * 0.1, 1.9, 0.29), 0.0);
            b.ncast();
        }
    }
    // arms: group at body-local (+-0.7, 0.86) -> absolute y 1.86; sleeve centred -0.24, forearm -0.72
    let mut arm_idx = [(0usize, 0usize); 2];
    for (i, s) in [-1.0f32, 1.0].iter().enumerate() {
        arm_idx[i].0 = b.nodes.len();
        b.rbox(0.38, 0.72, 0.45, shirt, Vec3::new(s * 0.7, 1.62, 0.0), 0.07);
        arm_idx[i].1 = b.nodes.len();
        b.rbox(0.37, 0.3, 0.44, skin, Vec3::new(s * 0.7, 1.14, 0.0), 0.07);
    }
    // head: group at body-local (0, 1.34) -> absolute 2.34
    let hy = 2.34f32;
    b.rbox(0.68, 0.64, 0.62, skin, Vec3::new(0.0, hy, 0.0), 0.19);
    if let Some(c) = o.bag {
        b.rbox(0.4, 0.34, 0.2, c, Vec3::new(-0.7, 0.86, 0.0), 0.0);
    }

    // face decals, head-local y added to hy, z at the face plane
    let f = BLOCKY_FACES[o.mood as usize];
    let (es, happy, by, tilt, mouth, blush, sweat) = f;
    for k in [-1.0f32, 1.0] {
        if happy {
            b.decal_arc(0.045, 0.015, 0x17120f, Vec3::new(k * 0.13, hy + 0.025, 0.318), Vec3::ZERO, PI);
        } else {
            b.decal_circle(0.042 * es, 0x17120f, Vec3::new(k * 0.13, hy + 0.04, 0.318));
            b.decal_circle(0.013, 0xffffff, Vec3::new(k * 0.13 + 0.012, hy + 0.054, 0.320));
            if o.lashes {
                for d in [0.5f32, 0.95] {
                    b.decal_plane(0.05, 0.012, 0x17120f, Vec3::new(k * (0.13 + d.cos() * 0.056), hy + 0.04 + d.sin() * 0.056, 0.318), Vec3::new(0.0, 0.0, k * d));
                }
            }
        }
        b.decal_plane(0.13, 0.028, o.brows, Vec3::new(k * 0.135, hy + by, 0.32), Vec3::new(0.0, 0.0, k * tilt));
        if blush {
            b.decal_circle(0.05, 0xf0837a, Vec3::new(k * 0.23, hy - 0.06, 0.317));
        }
        if o.freckles {
            for (x, y) in [(0.19f32, -0.04f32), (0.24, -0.02), (0.23, -0.08)] {
                b.decal_circle(0.011, 0x9a5530, Vec3::new(k * x, hy + y, 0.319));
            }
        }
    }
    match mouth {
        0 => b.decal_arc(0.1, 0.015, 0x3a1d12, Vec3::new(0.0, hy - 0.07, 0.318), Vec3::new(0.0, 0.0, PI * 1.1), PI * 0.8),
        1 => b.decal_arc(0.08, 0.015, 0x3a1d12, Vec3::new(0.0, hy - 0.19, 0.318), Vec3::new(0.0, 0.0, PI * 0.15), PI * 0.7),
        2 => b.decal_sector(0.1, PI, PI, 0x4a1410, Vec3::new(0.0, hy - 0.09, 0.318)),
        3 => b.decal_circle(0.055, 0x4a1410, Vec3::new(0.0, hy - 0.14, 0.318)),
        _ => b.decal_plane(0.13, 0.022, 0x3a1d12, Vec3::new(0.0, hy - 0.13, 0.318), Vec3::ZERO),
    }
    if sweat {
        b.sphere_s(0.06, 0x8fd4ff, Vec3::new(0.37, hy - 0.06, 0.24), Vec3::new(1.0, 1.5, 1.0));
        b.ncast();
    }
    if let Some(c) = o.mustache {
        b.rbox(0.3, 0.055, 0.05, c, Vec3::new(0.0, hy - 0.045, 0.32), 0.0);
        b.ncast();
    }
    if o.glasses {
        for s in [-1.0f32, 1.0] {
            for (w, h, d, x, y, z) in [
                (0.26f32, 0.035f32, 0.03f32, s * 0.14, 0.125f32, 0.335f32),
                (0.26, 0.035, 0.03, s * 0.14, -0.045, 0.335),
                (0.035, 0.2, 0.03, s * 0.26, 0.04, 0.335),
                (0.035, 0.2, 0.03, s * 0.02, 0.04, 0.335),
                (0.03, 0.03, 0.3, s * 0.3, 0.1, 0.18),
            ] {
                b.rbox(w, h, d, 0x2a2320, Vec3::new(x, hy + y, z), 0.0);
                b.ncast();
            }
        }
        b.rbox(0.08, 0.03, 0.03, 0x2a2320, Vec3::new(0.0, hy + 0.1, 0.335), 0.0);
        b.ncast();
    }
    // hair
    match o.hair {
        1 => {
            b.rbox(0.73, 0.22, 0.66, hc, Vec3::new(0.0, hy + 0.32, -0.03), 0.1);
            for i in 0..9 {
                let x = -0.27 + (i % 3) as f32 * 0.27;
                let z = -0.2 + (i / 3) as f32 * 0.18;
                b.push_rot(Prim::Cone, Xf::at(Vec3::new(x, hy + 0.5 + ((i * 7) % 3) as f32 * 0.03, z)).rot(Vec3::new(z * 0.6, i as f32, -x * 0.9)), hc, [0.16, 0.34, 5.0, 0.0]);
                b.ncast();
            }
        }
        2 => {
            for (i, c) in [0xe5383b, 0xffc93c, 0x2a9d4b, 0x2766d6].iter().enumerate() {
                b.sphere_part(0.42, *c, Vec3::new(0.0, hy + 0.2, 0.0), Vec3::new(0.0, i as f32 * PI / 2.0, 0.0), PI / 2.0);
                b.ncast();
            }
            b.rbox(0.44, 0.06, 0.3, 0x2a9d4b, Vec3::new(0.0, hy + 0.23, 0.42), 0.0);
            b.ncast();
            b.cyl(0.025, 0.025, 0.14, 0x333333, Vec3::new(0.0, hy + 0.67, 0.0));
            b.ncast();
            b.rbox(0.5, 0.02, 0.08, 0x2766d6, Vec3::new(0.0, hy + 0.74, 0.0), 0.0);
            b.ncast();
        }
        4 => {
            for k in [-1.0f32, 1.0] {
                b.rbox(0.08, 0.22, 0.4, hc, Vec3::new(k * 0.34, hy, -0.08), 0.04);
                b.ncast();
            }
        }
        5 => {
            for i in 0..16 {
                let a = i as f32 * 2.4;
                b.sphere(0.17, hc, Vec3::new(a.cos() * (0.12 + (i % 4) as f32 * 0.08), hy + 0.32 + (i % 3) as f32 * 0.07, a.sin() * 0.24 - 0.1));
                b.ncast();
            }
        }
        6 => {
            b.rbox(0.74, 0.22, 0.68, hc, Vec3::new(0.0, hy + 0.32, -0.04), 0.1);
            for k in [-1.0f32, 1.0] {
                b.sphere(0.19, hc, Vec3::new(k * 0.48, hy + 0.12, -0.06));
                b.ncast();
                b.rbox(0.09, 0.09, 0.09, 0xff5d8f, Vec3::new(k * 0.38, hy + 0.22, -0.04), 0.0);
                b.ncast();
            }
        }
        _ => {
            b.rbox(0.74, 0.22, 0.68, hc, Vec3::new(0.0, hy + 0.32, -0.04), 0.11);
            b.rbox(0.72, 0.5, 0.2, hc, Vec3::new(0.0, hy + 0.02, -0.3), 0.09);
            if o.hair == 3 {
                b.sphere(0.22, hc, Vec3::new(0.0, hy + 0.42, -0.3));
                b.ncast();
            }
        }
    }
    if let Some(c) = o.earrings {
        for k in [-1.0f32, 1.0] {
            b.torus(0.07, 0.02, c, Vec3::new(k * 0.37, hy - 0.14, 0.05), Vec3::ZERO);
            b.ncast();
        }
    }

    // pose: blocky.js `walk(t, amp, rate, phase)`. Legs and arms rotate about the hip and
    // shoulder pivots (not their own centres), and the body rides up with |cos|.
    let walk_env = std::env::var("CUTE3D_WALK").ok();
    let sit = std::env::var("CUTE3D_SIT").is_ok() || o.pose == 1;
    let walking = walk_env.is_some() || o.pose == 2 || o.pose == 3;
    if walking || sit {
        let t: f32 = walk_env.as_deref().and_then(|v| v.parse().ok()).unwrap_or(o.walk_t);
        let (amp, rate, phase) = if o.pose == 3 { (0.68f32, 10.0f32, 0.0f32) } else { (0.42f32, 7.0f32, 0.0f32) };
        // sit(): both legs to -PI/2 about the hip, body unmoved. stand(): back to rest.
        // sit(seat = 0): the hips drop to 0.25 + seat, so the character sits on the ground
        // instead of floating 750 mm. The legs still rotate -PI/2 about the hip.
        let (a, dy) = if sit { (0.0f32, 0.25 - 1.0) } else { ((t * rate + phase).sin() * amp, (t * rate + phase).cos().abs() * 0.04) };
        for n in b.nodes.iter_mut().skip(body_start) { n.xf.t.y += dy; }
        // legs: pivot at the hip, box centred 0.5 below it
        for (i, &n) in leg_idx.iter().enumerate() {
            let ang = if sit { -PI / 2.0 } else if i == 0 { a } else { -a };
            let hip = Vec3::new(b.nodes[n].xf.t.x, 1.0 + dy, 0.0);
            let d = Vec3::new(0.0, -0.5, 0.0);
            let r = Vec3::new(ang, 0.0, 0.0);
            let q = glam::Quat::from_euler(glam::EulerRot::XYZ, ang, 0.0, 0.0);
            b.nodes[n].xf.t = hip + q * d;
            b.nodes[n].xf.q = glam::Quat::from_euler(glam::EulerRot::XYZ, r.x, r.y, r.z);
        }
        // arms: pivot at the shoulder (body-local +-0.7, 0.86)
        for (i, &(sleeve, fore)) in arm_idx.iter().enumerate() {
            let k = if i == 0 { -1.0f32 } else { 1.0 };
            let ang = -k * a * 0.7;
            let q = glam::Quat::from_euler(glam::EulerRot::XYZ, ang, 0.0, 0.0);
            let sh = Vec3::new(k * 0.7, 1.86 + dy, 0.0);
            b.nodes[sleeve].xf.t = sh + q * Vec3::new(0.0, -0.24, 0.0);
            b.nodes[sleeve].xf.q = q;
            b.nodes[fore].xf.t = sh + q * Vec3::new(0.0, -0.72, 0.0);
            b.nodes[fore].xf.q = q;
        }
    }
    // gestures override the arms: wave (right arm up), grab/reach (arms forward),
    // hug (both arms forward and inward, around whoever stands in front)
    let mut limbs: Vec<(usize, Vec3, f32, u8)> = vec![
        (leg_idx[0], Vec3::new(-0.25, 1.0, 0.0), 1.0, 0),
        (leg_idx[1], Vec3::new(0.25, 1.0, 0.0), -1.0, 0),
        (arm_idx[0].0, Vec3::new(-0.7, 1.86, 0.0), 0.7, 0),
        (arm_idx[0].1, Vec3::new(-0.7, 1.86, 0.0), 0.7, 0),
        (arm_idx[1].0, Vec3::new(0.7, 1.86, 0.0), -0.7, 0),
        (arm_idx[1].1, Vec3::new(0.7, 1.86, 0.0), -0.7, 0),
    ];
    if o.gesture != 0 {
        let dy = 0.0;
        let place = |b: &mut Builder, idx: (usize, usize), side: f32, q: Quat| {
            let sh = Vec3::new(side * 0.7, 1.86 + dy, 0.0);
            b.nodes[idx.0].xf.t = sh + q * Vec3::new(0.0, -0.24, 0.0);
            b.nodes[idx.0].xf.q = q;
            b.nodes[idx.1].xf.t = sh + q * Vec3::new(0.0, -0.72, 0.0);
            b.nodes[idx.1].xf.q = q;
        };
        match o.gesture {
            1 => {
                let q = Quat::from_euler(glam::EulerRot::XYZ, 0.0, 0.0, 2.75);
                place(b, arm_idx[1], 1.0, q);
                limbs[4].3 = 1; limbs[5].3 = 1;
            }
            2 => {
                let q = Quat::from_euler(glam::EulerRot::XYZ, -PI / 2.0, 0.0, 0.0);
                place(b, arm_idx[0], -1.0, q);
                place(b, arm_idx[1], 1.0, q);
                limbs.truncate(2);
            }
            3 => {
                for (i, side) in [-1.0f32, 1.0].iter().enumerate() {
                    let q = Quat::from_euler(glam::EulerRot::XYZ, -1.35, 0.0, -side * 0.55);
                    place(b, arm_idx[i], *side, q);
                }
                limbs.truncate(2);
            }
            5 => {
                // reach_left: left arm forward (hand-hold with the partner on the left)
                let q = Quat::from_euler(glam::EulerRot::XYZ, -PI / 2.0, 0.0, 0.0);
                place(b, arm_idx[0], -1.0, q);
                limbs.remove(3); limbs.remove(2);
            }
            _ => {
                let q = Quat::from_euler(glam::EulerRot::XYZ, -PI / 2.0, 0.0, 0.0);
                place(b, arm_idx[1], 1.0, q);
                limbs.remove(5); limbs.remove(4);
            }
        }
    }
    limbs
}


// Set helpers, transcribed from blocky.js. Positions are the helper's own local space;
// callers offset the group, which here means adding the same offset to each part.
fn blk_tree(b: &mut Builder, at: Vec3, s: f32) {
    b.cyln(0.18 * s, 1.2 * s, 0x7a5030, at + Vec3::new(0.0, 0.6 * s, 0.0), 7.0);
    for i in 0..4 {
        let r = (1.2 - i as f32 * 0.22) * s;
        b.cone_n(r, 1.3 * s, if i % 2 == 1 { 0x3f6b2a } else { 0x4c7d31 }, at + Vec3::new(0.0, (1.6 + i as f32 * 0.6) * s, 0.0), 7.0);
    }
}
fn blk_house(b: &mut Builder, at: Vec3, wall: u32) {
    b.rbox(3.6, 4.0, 2.0, wall, at + Vec3::new(0.0, 2.0, 0.0), 0.04);
    let n = b.nodes.len();
    b.push_rot(Prim::Cone, Xf::at(at + Vec3::new(0.0, 4.7, 0.0)).rot(Vec3::new(0.0, PI / 4.0, 0.0)).scale(Vec3::new(1.0, 1.0, 0.6)), 0x5b3a33, [2.7, 1.5, 4.0, 0.0]);
    let _ = n;
    for x in [-0.95f32, 0.95] {
        for y in [1.3f32, 2.9] {
            b.rbox(0.82, 1.02, 0.06, 0xf6efe4, at + Vec3::new(x, y, 1.02), 0.0);
            b.ncast();
            b.rbox(0.64, 0.84, 0.06, 0x8fb3c9, at + Vec3::new(x, y, 1.05), 0.0);
            b.ncast();
        }
    }
}
fn blk_table(b: &mut Builder, at: Vec3) {
    b.rbox(3.0, 0.16, 1.7, 0xd9822f, at + Vec3::new(0.0, 1.3, 0.0), 0.05);
    for x in [-1.3f32, 1.3] {
        for z in [-0.68f32, 0.68] {
            b.rbox(0.16, 1.24, 0.16, 0xb5651f, at + Vec3::new(x, 0.62, z), 0.04);
        }
    }
}
fn blk_pancakes(b: &mut Builder, at: Vec3) {
    for i in 0..4 {
        b.cyln(0.21, 0.055, if i % 2 == 1 { 0xe8a23f } else { 0xf3b957 }, at + Vec3::new(0.0, i as f32 * 0.058, 0.0), 18.0);
    }
    b.cyln(0.15, 0.02, 0xa9501c, at + Vec3::new(0.0, 0.23, 0.0), 18.0);
    b.rbox(0.09, 0.05, 0.09, 0xffe680, at + Vec3::new(0.0, 0.26, 0.0), 0.0);
}
fn blk_pan(b: &mut Builder, at: Vec3) {
    b.cyln(0.3, 0.07, 0x26262b, at, 18.0);
    b.rbox(0.55, 0.06, 0.1, 0x26262b, at + Vec3::new(0.52, 0.02, 0.0), 0.0);
}
fn blk_plate(b: &mut Builder, at: Vec3) {
    b.cyln(0.3, 0.04, 0xfaf7f0, at, 18.0);
}


// wordCaptions: the engine's timing function. Words are [start, text, isKey]; the current
// word is the last one whose start is <= t, and it clears once past its hold.
fn word_at<'a>(words: &[(f32, &'a str, bool)], t: f32) -> Option<(&'a str, bool)> {
    let mut cur: Option<(f32, &'a str, bool)> = None;
    for &w in words {
        if w.0 <= t && cur.map_or(true, |c| w.0 >= c.0) {
            cur = Some(w);
        }
    }
    cur.map(|c| (c.1, c.2))
}
fn seg(t: f32, a: f32, b: f32) -> f32 {
    if b <= a { return if t >= b { 1.0 } else { 0.0 }; }
    ((t - a) / (b - a)).clamp(0.0, 1.0)
}
fn ease_out_back(x: f32) -> f32 {
    let c1 = 1.70158f32;
    let c3 = c1 + 1.0;
    let u = x - 1.0;
    1.0 + c3 * u * u * u + c1 * u * u
}

// extras.js camera kit
/// A camera preset supplies the angle and the height of the move. It does not supply the subject
/// distance or the roll: those are the shot's, so a shot that asks to sit 2.2 from the subject
/// sits 2.2 from the subject and the preset cannot quietly pull it back to 7.
#[derive(Clone, Copy)]
struct CamPreset {
    name: &'static str,
    /// lens pair used by the default (non-film) scene path
    lens: [f32; 2],
    /// roll used by the default scene path; a film shot's own roll always wins
    roll: f32,
}
const CAM_PRESETS: [CamPreset; 5] = [
    CamPreset { name: "dutch-push-in",  lens: [24.0, 35.0], roll: 0.14 },
    CamPreset { name: "dolly-zoom",     lens: [38.0, 58.0], roll: 0.0 },
    CamPreset { name: "crane-pull-back",lens: [32.0, 24.0], roll: 0.0 },
    CamPreset { name: "orbit-crane",    lens: [24.0, 32.0], roll: 0.05 },
    CamPreset { name: "tracking",       lens: [35.0, 50.0], roll: 0.0 },
];
/// A subject drawn in a shot: what the sticker (and later other) styles place on the table. `kind` is
/// the style's own vocabulary, and the numbers are the box it occupies in the style's logical stage.
#[derive(Clone, Debug)]
pub struct Subj { pub kind: String, pub x: f32, pub y: f32, pub w: f32, pub h: f32, pub value: f32, pub range: (f32, f32) }

pub struct FilmShot { pub start: usize, pub end: usize, pub preset: usize, pub lens_a: f32, pub lens_b: f32, pub roll: f32, pub dist: f32, pub dist_b: f32, pub look_y: f32, pub caption: String, pub scene: String, fade_in: usize, fade_out: usize,
    actors: Vec<ActorCue>, props: Vec<(String, f32, f32, f32, Option<(usize, usize)>)>, key: String,
    pub height: Option<(f32, f32)>, cross: bool, fade_on: bool,
    trans: String, trans_len: usize, caption_engine: Option<u8>, cam: Option<(f32, f32, f32, f32, f32)>,
    moves: Vec<(String, f32, f32, f32, f32)>,
    pub sounds: Vec<SoundCue>,
    pub subjects: Vec<Subj> }

/// One `sound` line: a cue placed by frame. `level` is the linear multiplier this format has always
/// carried. The optional `key=value` tokens carry the engine's own cue vocabulary, so a `.film` can
/// say what a TypeScript film's cue objects say. A field the line does not state stays `None`, never
/// a default: absent and false are different claims, and a sheet must not invent either.
#[derive(Clone, Debug)]
pub struct SoundCue {
    pub frame: usize,
    pub path: String,
    pub level: f32,
    pub kind: Option<String>,
    pub variant: Option<String>,
    pub gaindb: Option<f32>,
    pub x: Option<f32>,
    pub role: Option<String>,
    pub label: Option<String>,
}

pub const SOUND_KEYS: [&str; 6] = ["kind", "variant", "gaindb", "x", "role", "label"];

/// `sound <frame> <path> [level] [kind=] [variant=] [gaindb=] [x=] [role=] [label=<rest of line>]`.
/// The third token, when it is a bare number, is still `level` exactly as it always was; `label=`
/// takes the rest of the line because the engine's own labels contain spaces and quotes (`key " "`),
/// so it must come last and needs no escaping. An unknown key is an error with the file and the line.
pub fn parse_sound_line(rest: &str, at: &str) -> Result<SoundCue, String> {
    let (head, label) = match rest.find("label=") {
        Some(i) => (rest[..i].trim_end(), Some(rest[i + 6..].trim().to_string())),
        None => (rest, None),
    };
    let f: Vec<&str> = head.split_whitespace().collect();
    let needs = || format!("{at}: sound needs <frame> <path> [level] [kind=] [variant=] [gaindb=] [x=] [role=] [label=]");
    let frame: usize = f.first().and_then(|v| v.parse().ok()).ok_or_else(needs)?;
    let path = f.get(1).ok_or_else(needs)?.to_string();
    let mut level = 1.0f32;
    let (mut kind, mut variant, mut gaindb, mut x, mut role) = (None, None, None, None, None);
    for (i, t) in f[2..].iter().enumerate() {
        match t.split_once('=') {
            Some((k, v)) => match k {
                "kind" => kind = Some(v.to_string()),
                "variant" => variant = Some(v.to_string()),
                "gaindb" => gaindb = Some(v.parse().map_err(|_| format!("{at}: gaindb wants a number, got {v:?}"))?),
                "x" => x = Some(v.parse().map_err(|_| format!("{at}: x wants a number, got {v:?}"))?),
                "role" => role = Some(v.to_string()),
                "label" => {}
                other => return Err(format!("{at}: unknown sound key {other:?} (have: {})", SOUND_KEYS.join(", "))),
            },
            None => {
                // only the token right after the path can be the bare level; a second bare number
                // is a mistake worth saying out loud rather than silently overwriting the first
                if i != 0 {
                    return Err(format!("{at}: expected key=value after the level, got {t:?} (keys: {})", SOUND_KEYS.join(", ")));
                }
                level = t.parse().map_err(|_| format!("{at}: level wants a number, got {t:?}"))?;
            }
        }
    }
    Ok(SoundCue { frame, path, level, kind, variant, gaindb, x, role, label })
}

/// `claim "<exact text>" [where=on-screen|narrated]`. The text is quoted because the exact
/// punctuation is what the ledger matches; `where` is the only other key the ledger knows.
pub fn parse_claim_line(rest: &str, at: &str) -> Result<String, String> {
    let q0 = rest.find('"').ok_or_else(|| format!("{at}: claim needs a quoted text"))?;
    let q1 = rest.rfind('"').unwrap_or(q0);
    if q1 <= q0 {
        return Err(format!("{at}: claim needs a quoted text"));
    }
    for t in rest[q1 + 1..].split_whitespace() {
        match t.split_once('=') {
            Some(("where", "on-screen")) | Some(("where", "narrated")) => {}
            Some(("where", v)) => return Err(format!("{at}: where wants on-screen or narrated, got {v:?}")),
            _ => return Err(format!("{at}: unknown claim key {t:?} (have: where)")),
        }
    }
    let text = rest[q0 + 1..q1].to_string();
    if text.trim().is_empty() {
        return Err(format!("{at}: claim has an empty text"));
    }
    Ok(text)
}

/// A film described in a file. One `shot` line per caption span:
///
///   shot <start> <end> <preset> <lens_in> <lens_out> <roll> <dist> <look> "caption"
///
/// `<dist>` is one number for a shot that holds its distance, or `start:end` for one that travels,
/// e.g. `11:8.8` closes to 8.8 by the end of the shot. Both numbers are the author's: nothing in
/// the camera multiplies them.
///
/// and one optional `actor` line per span, which the loader will use once actor placement lands:
///
///   actor <span> <x> <z> <pose> <mood>
///
/// `#` starts a comment, blank lines are ignored, and `title:` / `fps:` are read but not required.
/// The shots that contribute to one frame. During a cross-fade two shots do, and the weights say
/// how much of each. Everywhere else it is one shot at full weight.
fn frame_contributors(f: &[FilmShot], frame: usize) -> Vec<(usize, f32)> {
    // Every shot whose window covers this frame contributes, and the weights are normalised, so a
    // frame can belong to two stages or three (a short shot inside a cross between two others).
    let mut out: Vec<(usize, f32)> = Vec::new();
    for (i, sh) in f.iter().enumerate() {
        if !sh.cross { continue; }
        let hin = sh.fade_in;
        let hout = sh.fade_out;
        let lo = sh.start.saturating_sub(hin);
        let hi = sh.end + hout;
        if frame < lo || frame >= hi { continue; }
        let w = if frame < sh.start {
            (frame - lo + 1) as f32 / (hin + 1) as f32
        } else if frame >= sh.end {
            (hi - frame) as f32 / (hout + 1) as f32
        } else {
            1.0
        };
        if w > 0.0 { out.push((i, w)); }
    }
    if out.is_empty() {
        let owner = f.iter().position(|x| frame >= x.start && frame < x.end).unwrap_or(f.len().saturating_sub(1));
        return vec![(owner, 1.0)];
    }
    let total: f32 = out.iter().map(|(_, w)| *w).sum();
    if total > 0.0 { for e in out.iter_mut() { e.1 /= total; } }
    out
}

fn load_script(path: &str) -> Vec<FilmShot> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("film script {path}: {e}"));
    let mut out = Vec::new();
    let mut actors: Vec<ActorCue> = Vec::new();
    let mut props: Vec<(String, f32, f32, f32, Option<(usize, usize)>)> = Vec::new();
    let mut textures: Vec<usize> = Vec::new();
    let mut scenes: Vec<String> = Vec::new();
    // a `scene <name>` line applies to every shot after it, so a file can be written in sections
    let mut cur_scene = String::from("blocky");
    // an indented actor/prop line belongs to the shot above it; an unindented one is the film's
    // cast or set, exactly as before, so every existing file renders identically
    let mut scoped = false;
    // `transition fade <frames>` fades each shot boundary; `cut` (the default) does nothing
    let mut trans: (String, usize) = (String::from("cut"), 0);
    let mut caption_default: Option<u8> = None;
    // `plan <path> <name>`: film-wide, or scoped to the shot above an indented line
    let mut film_plan: Option<(String, String)> = None;
    let mut scoped_plans: Vec<(usize, String, String)> = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        scoped = raw.starts_with(' ') || raw.starts_with('\t');
        let (head, rest) = match line.split_once(' ') {
            Some((h, r)) => (h, r.trim()),
            None => continue,
        };
        // `title: ...` and friends carry a colon; the keyword is the same either way
        let head = head.trim_end_matches(':');
        match head {
            "shot" => {
                // the caption is the quoted tail; everything before it is fixed-width fields. In a
                // 2D film the caption is optional - a shot can be carried by the picture and the
                // voice - so a shot line with no quotes is a shot with no caption, not a parse error.
                let q0 = match rest.find('"') {
                    Some(i) => i,
                    None if cur_scene == "2d" => rest.len(),
                    None => panic!("{}:{}: shot line has no quoted caption", path, n + 1),
                };
                let q1 = rest.rfind('"').unwrap_or(q0);
                let caption = if q1 > q0 { rest[q0 + 1..q1].to_string() } else { String::new() };
                let fields: Vec<&str> = rest[..q0].split_whitespace().collect();
                if fields.len() != 8 {
                    panic!("{}:{}: shot needs 8 fields before the caption (start end preset lens_in lens_out roll dist look), found {}", path, n + 1, fields.len());
                }
                let start: usize = fields[0].parse().unwrap_or_else(|_| panic!("{}:{}: bad start frame {:?}", path, n + 1, fields[0]));
                let end: usize = fields[1].parse().unwrap_or_else(|_| panic!("{}:{}: bad end frame {:?}", path, n + 1, fields[1]));
                // a 2D film carries the preset token only because the line has eight fields; the 2D
                // camera comes from its own `cam` lines, so any word is legal there and only the
                // 3D path has to recognise it
                let preset = CAM_PRESETS
                    .iter()
                    .position(|p| p.name == fields[2])
                    .unwrap_or_else(|| {
                        if cur_scene == "2d" { 0 } else {
                            panic!("{}:{}: unknown camera preset {:?} (have dutch-push-in, dolly-zoom, crane-pull-back, orbit-crane, tracking)", path, n + 1, fields[2])
                        }
                    });
                let lens_a: f32 = fields[3].parse().unwrap_or_else(|_| panic!("{}:{}: bad lens_in", path, n + 1));
                let lens_b: f32 = fields[4].parse().unwrap_or_else(|_| panic!("{}:{}: bad lens_out", path, n + 1));
                let roll: f32 = fields[5].parse().unwrap_or_else(|_| panic!("{}:{}: bad roll", path, n + 1));
                // dist is one number (the shot holds that distance) or `start:end` (it travels)
                let (dist, dist_b) = match fields[6].split_once(':') {
                    Some((a, b)) => (
                        a.parse().unwrap_or_else(|_| panic!("{}:{}: bad dist start {:?}", path, n + 1, a)),
                        b.parse().unwrap_or_else(|_| panic!("{}:{}: bad dist end {:?}", path, n + 1, b)),
                    ),
                    None => {
                        let d: f32 = fields[6].parse().unwrap_or_else(|_| panic!("{}:{}: bad dist", path, n + 1));
                        (d, d)
                    }
                };
                let look_y: f32 = fields[7].parse().unwrap_or_else(|_| panic!("{}:{}: bad look", path, n + 1));
                if end <= start { panic!("{}:{}: end frame {end} is not after start frame {start}", path, n + 1); }
                out.push(FilmShot { start, end, preset, lens_a, lens_b, roll, dist, dist_b, look_y, caption, scene: cur_scene.clone(), fade_in: 0, fade_out: 0, trans: trans.0.clone(), trans_len: trans.1, caption_engine: None, cam: None, moves: Vec::new(), actors: Vec::new(), props: Vec::new(), key: String::new(), height: None, cross: false, fade_on: false, sounds: Vec::new(), subjects: Vec::new() });
            }
            "actor" => {
                // actor <name> <x> <z> [pose] [mood] - one line per actor, any number of them
                let f: Vec<&str> = rest.split_whitespace().collect();
                if f.len() < 3 {
                    panic!("{}:{}: actor needs <name> <x> <z> [pose] [mood]", path, n + 1);
                }
                let x: f32 = f[1].parse().unwrap_or_else(|_| panic!("{}:{}: bad actor x {:?}", path, n + 1, f[1]));
                let z: f32 = f[2].parse().unwrap_or_else(|_| panic!("{}:{}: bad actor z {:?}", path, n + 1, f[2]));
                let mut pose_v = 0u8;
                let mut mood_v = 1u8;
                if let Some(pose) = f.get(3) {
                    let p = match *pose {
                        "stand" => 0u8,
                        "sit" => 1,
                        "walk" => 2,
                        "run" => 3,
                        other => panic!("{}:{}: unknown pose {other:?} (stand, sit, walk, run)", path, n + 1),
                    };
                    pose_v = p;
                }
                if let Some(mood) = f.get(4) {
                    let m = match *mood {
                        "calm" => 0u8,
                        "happy" => 1,
                        "sad" => 2,
                        "angry" => 3,
                        "joy" => 2,
                        "surprised" => 3,
                        "scared" => 4,
                        "worried" => 5,
                        "stern" => 6,
                        "smug" => 7,
                        other => panic!("{}:{}: unknown mood {other:?} (calm, happy, joy, surprised, scared, worried, stern, smug)", path, n + 1),
                    };
                    mood_v = m;
                }
                let yaw: f32 = f.get(5).and_then(|v| v.parse().ok()).unwrap_or(0.0);
                let gesture: u8 = match f.get(6).copied() {
                    None | Some("none") => 0,
                    Some("wave") => 1,
                    Some("grab") => 2,
                    Some("hug") => 3,
                    Some("reach") => 4,
                    Some("reach_left") => 5,
                    Some(other) => panic!("{}:{}: unknown gesture {other:?} (wave, grab, hug, reach, reach_left)", path, n + 1),
                };
                let cue = ActorCue { name: f[0].to_string(), x, z, pose: pose_v, mood: mood_v, yaw, gesture };
                // an indented line after a shot re-places that shot's actor; an unindented one is
                // the film's cast, and there a name may only be defined once
                let into_shot = scoped && out.last().is_some();
                let dup = if into_shot {
                    out.last().unwrap().actors.iter().any(|a| a.name == f[0])
                } else {
                    actors.iter().any(|a| a.name == f[0])
                };
                if dup {
                    panic!("{}:{}: actor {:?} is defined twice", path, n + 1, f[0]);
                }
                if into_shot {
                    out.last_mut().unwrap().actors.push(cue);
                } else {
                    actors.push(cue);
                }
            }
            "prop" => {
                // prop <name> <x> <z> [yaw] - names one of the engine's own props and places it
                let f: Vec<&str> = rest.split_whitespace().collect();
                if f.len() < 3 {
                    panic!("{}:{}: prop needs <name> <x> <z> [yaw]", path, n + 1);
                }
                if !crate::props::KENNEY.contains(&f[0]) && !["crate","box","ball","sphere"].contains(&f[0]) {
                    panic!("{}:{}: unknown prop {:?} (have: {})", path, n + 1, f[0], crate::props::KENNEY.join(", "));
                }
                let x: f32 = f[1].parse().unwrap_or_else(|_| panic!("{}:{}: bad prop x", path, n + 1));
                let z: f32 = f[2].parse().unwrap_or_else(|_| panic!("{}:{}: bad prop z", path, n + 1));
                let yaw: f32 = f.get(3).and_then(|v| v.parse().ok()).unwrap_or(0.0);
                // an optional `from <frame> to <frame>` makes the prop appear and go inside the shot
                let mut window: Option<(usize, usize)> = None;
                if let Some(k) = f.iter().position(|t| *t == "from") {
                    let a: usize = f.get(k + 1).and_then(|v| v.parse().ok()).unwrap_or(0);
                    let b: usize = f.get(k + 3).and_then(|v| v.parse().ok()).unwrap_or(usize::MAX);
                    window = Some((a, b));
                }
                let cue = (f[0].to_string(), x, z, yaw, window);
                if scoped && out.last().is_some() {
                    out.last_mut().unwrap().props.push(cue);
                } else {
                    props.push(cue);
                }
            }
            "texture" => {
                // texture <layout> - pick one of the built texture layouts by name
                let name = rest.trim();
                let idx = crate::textures::LAYOUTS
                    .iter()
                    .position(|l| *l == name)
                    .unwrap_or_else(|| panic!("{}:{}: unknown texture layout {:?} (have: {})", path, n + 1, name, crate::textures::LAYOUTS.join(", ")));
                textures.push(idx);
            }
            "scene" => {
                // scene <name> - which stage this film plays on, so a file does not depend on env vars
                let name = rest.trim();
                if !FILM_SCENES.contains(&name) {
                    panic!("{}:{}: unknown scene {:?} (have: {})", path, n + 1, name, FILM_SCENES.join(", "));
                }
                scenes.push(name.to_string());
                cur_scene = name.to_string();
            }
            "plan" => {
                // plan <path> <name> - which plan a style shot runs, read by the style per shot
                let f: Vec<&str> = rest.split_whitespace().collect();
                if f.len() < 2 { panic!("{}:{}: plan needs <path> <name>", path, n + 1); }
                let (pth, nm) = (f[0].to_string(), f[1].to_string());
                if scoped && !out.is_empty() {
                    scoped_plans.push((out.len() - 1, pth, nm));
                } else {
                    film_plan = Some((pth, nm));
                }
            }
            "cutaway" => {
                // cutaway probe - render cutaway's probe plan; the film line for CUTE3D_CUTAWAY=probe
                match rest.split_whitespace().next() {
                    Some("probe") => { let _ = FILM_CUTAWAY_PROBE.set(true); }
                    other => panic!("{}:{}: cutaway takes `probe` (got {:?})", path, n + 1, other),
                }
            }
            "height" => {
                // height <start> <end> - the camera's height above the look point for this shot
                let f: Vec<&str> = rest.split_whitespace().collect();
                let a: f32 = f.first().and_then(|v| v.parse().ok()).unwrap_or_else(|| panic!("{}:{}: height needs <start> [end]", path, n + 1));
                let b: f32 = f.get(1).and_then(|v| v.parse().ok()).unwrap_or(a);
                let sh = out.last_mut().unwrap_or_else(|| panic!("{}:{}: height must follow a shot", path, n + 1));
                sh.height = Some((a, b));
            }
            "move" => {
                // move <actor> <x> <z> <x2> <z2> - the actor walks from one place to another
                // across the shot; indented under the shot it belongs to
                let f: Vec<&str> = rest.split_whitespace().collect();
                if f.len() < 5 {
                    panic!("{}:{}: move needs <actor> <x> <z> <x2> <z2>", path, n + 1);
                }
                let v: Vec<f32> = f[1..5].iter().map(|x| x.parse().unwrap_or_else(|_| panic!("{}:{}: bad move number {x:?}", path, n + 1))).collect();
                let sh = out.last_mut().unwrap_or_else(|| panic!("{}:{}: move must follow a shot", path, n + 1));
                sh.moves.push((f[0].to_string(), v[0], v[1], v[2], v[3]));
            }
            // the 2D camera has its own grammar (`cam zoom|pan|shake|push|focus ...`), read by the 2D pass
            "cam" if cur_scene == "2d" => {}
            "cam" => {
                // `cam zoom|pan|shake ...` is the 2D camera (src/style_2d.rs reads it from the file);
                // the 3D form below is an azimuth and a look point
                let first_tok = rest.split_whitespace().next().unwrap_or("");
                if matches!(first_tok, "zoom" | "pan" | "shake") { continue; }
                // cam <azimuth_deg> <look_x> <look_z> [look_x2 look_z2]
                let f: Vec<&str> = rest.split_whitespace().collect();
                let num = |i: usize, what: &str| -> f32 {
                    f.get(i).and_then(|v| v.parse().ok()).unwrap_or_else(|| panic!("{}:{}: cam needs {what}", path, n + 1))
                };
                let (az, lx, lz) = (num(0, "<azimuth>"), num(1, "<look_x>"), num(2, "<look_z>"));
                let (lx2, lz2) = if f.len() >= 5 { (num(3, "<look_x2>"), num(4, "<look_z2>")) } else { (lx, lz) };
                match out.last_mut() {
                    Some(sh) => sh.cam = Some((az, lx, lz, lx2, lz2)),
                    None => panic!("{}:{}: cam must follow a shot", path, n + 1),
                }
            }
            "caption" => {
                // a quoted caption is the 2D path's burned-in subtitle: the 2D pass reads it from the
                // file, so the 3D placement grammar only has to leave it alone
                if rest.trim_start().starts_with('"') { continue; }
                // caption engine|shorts - where the pill sits; film-wide, or under one shot
                let v: u8 = match rest.trim() {
                    "engine" => 1,
                    "shorts" => 0,
                    "mid" => 2,
                    other => panic!("{}:{}: unknown caption placement {other:?} (have: engine, shorts, mid)", path, n + 1),
                };
                if scoped {
                    if let Some(sh) = out.last_mut() { sh.caption_engine = Some(v); }
                } else {
                    caption_default = Some(v);
                }
            }
            "audio" => {
                // audio <path> - the film's soundtrack, laid against the frames by frame number
                let _ = FILM_AUDIO.set(rest.trim().to_string());
            }
            "subject" => {
                // subject <kind> <x> <y> <w> <h> <value> [range:lo:hi] - one thing on the table, drawn
                // by the style that knows the kind; indented under its shot, like `sound`
                let f: Vec<&str> = rest.split_whitespace().collect();
                let num = |i: usize, what: &str| -> f32 {
                    f.get(i).and_then(|v| v.parse().ok()).unwrap_or_else(|| panic!("{}:{}: subject needs {what}", path, n + 1))
                };
                let kind = f.first().unwrap_or_else(|| panic!("{}:{}: subject needs <kind>", path, n + 1)).to_string();
                let (x, y, w, h, value) = (num(1, "<x>"), num(2, "<y>"), num(3, "<w>"), num(4, "<h>"), f.get(5).and_then(|v| v.parse().ok()).unwrap_or(0.0));
                let range = f.get(6).and_then(|v| v.split_once(':')).and_then(|(a, b)| Some((a.parse::<f32>().ok()?, b.parse::<f32>().ok()?))).unwrap_or((0.0, 10.0));
                match out.last_mut() {
                    Some(sh) => sh.subjects.push(Subj { kind, x, y, w, h, value, range }),
                    None => panic!("{}:{}: subject must follow a shot", path, n + 1),
                }
            }
            "sound" => {
                // sound <frame> <path> [level] [kind=] [variant=] [gaindb=] [x=] [role=] [label=...]
                // one cue, placed by frame; indented under a shot
                let cue = parse_sound_line(rest, &format!("{path}:{}", n + 1)).unwrap_or_else(|e| panic!("{e}"));
                match out.last_mut() {
                    Some(sh) => sh.sounds.push(cue),
                    None => panic!("{}:{}: sound must follow a shot", path, n + 1),
                }
            }
            "claim" => {
                // claim "<exact text>" [where=...] - one claim the film makes. Film-wide: the ledger
                // matches claims to facts.json by text and reads no frame, so a claim belongs to the
                // film, not to a shot. Validated here so a render refuses a malformed line; the
                // ledger reads the text from the file itself.
                let _ = parse_claim_line(rest, &format!("{path}:{}", n + 1)).unwrap_or_else(|e| panic!("{e}"));
            }
            "transition" => {
                // transition cut | fade <frames> | cross <frames> - the length of every boundary
                let f: Vec<&str> = rest.split_whitespace().collect();
                let kind = f.first().copied().unwrap_or("cut");
                if kind != "cut" && kind != "fade" && kind != "cross" {
                    panic!("{}:{}: unknown transition {:?} (have: cut, fade, cross)", path, n + 1, kind);
                }
                let len: usize = f.get(1).and_then(|v| v.parse().ok()).unwrap_or(0);
                if kind != "cut" && len == 0 {
                    panic!("{}:{}: transition {kind} needs a frame count", path, n + 1);
                }
                trans = (kind.to_string(), len);
            }
            "size" => {
                // size <W> <H> - the size the film is rendered at, and the size `verify` expects.
                // `--size` on the command line wins over it (OnceLock: the flag is set first).
                let f: Vec<&str> = rest.split_whitespace().collect();
                let ok = f.len() == 2
                    && f[0].parse::<u32>().map(|v| v > 0).unwrap_or(false)
                    && f[1].parse::<u32>().map(|v| v > 0).unwrap_or(false);
                if !ok {
                    panic!("{}:{}: size wants a width and a height as whole numbers above zero, like `size 720 1280` (got `size {}`)", path, n + 1, rest);
                }
                let _ = FILM_SIZE.set((f[0].parse().unwrap(), f[1].parse().unwrap()));
            }
            "fps" => {
                if let Ok(v) = rest.trim().parse::<u32>() { let _ = FILM_FPS.set(v); }
            }
            // the board template a film draws on; style_board reads it, the loader only accepts it
            "title" => {}
            "beats" => {}
            // 2D style directives (src/style_2d.rs). The 2D pass reads them from the file itself,
            // so the loader's only job is to not reject a film that uses them.
            "bg" | "layer" | "vfx" | "char" | "expr" | "blink" | "talk" | "light" | "closeup" | "fx" | "voice" | "says" | "walk" | "depth" | "gaze" | "closeup_dead" | "issen" | "phys" => {}
            "style" => {
                // `style 2d`: the 2D path draws this film, beside the 3D path and not replacing it
                match rest.trim() {
                    "2d" => cur_scene = String::from("2d"),
                    // a 2D look by name (src/style_2d_look.rs) also selects the 2D path
                    other if style_2d::look::Look::of(other).is_some() => cur_scene = String::from("2d"),
                    other => panic!("{}:{}: unknown style {other:?} (have: 2d, {})", path, n + 1, style_2d::look::Look::NAMES.join(", ")),
                }
            }
            other => panic!("{}:{}: unknown line {other:?}", path, n + 1),
        }
    }
    if out.is_empty() { panic!("{path}: no shot lines"); }
    // once, after the whole file is read: a OnceLock can only be set once, which silently dropped
    // every actor after the first when this was set inside the loop
    // a fade belongs to the boundary, so half of it closes the outgoing shot and half opens the next
    // a transition belongs to the shot it was written before, so one boundary can cross while the
    // rest of the film cuts
    let last = out.len().saturating_sub(1);
    for i in 0..out.len() {
        let kind = out[i].trans.clone();
        if kind != "fade" && kind != "cross" { continue; }
        let half = (out[i].trans_len / 2).max(1);
        let len = out[i].end - out[i].start;
        if kind == "cross" { out[i].cross = true; } else { out[i].fade_on = true; }
        if i > 0 { out[i].fade_in = half.min(len); }
        if i < last { out[i].fade_out = half.min(len); }
    }
    {
        let mut v: Vec<(usize, usize, String, String)> = Vec::new();
        for (i, sh) in out.iter().enumerate() {
            let named = scoped_plans.iter().find(|(k, _, _)| *k == i).map(|(_, p, n)| (p.clone(), n.clone()));
            if let Some((p, n)) = named.or_else(|| film_plan.clone()) {
                v.push((sh.start, sh.end, p, n));
            }
        }
        if !v.is_empty() { let _ = FILM_PLANS.set(v); }
    }
    if let Some(t) = textures.first() { let _ = crate::textures::LAYOUT.set(*t); }
    if let Some(d) = caption_default { let _ = FILM_CAPTION_ENGINE.set(d); }
    // Shot-scoped state: every shot gets a key from its stage, cast and props. Shots that share a
    // key render in one pass, so a film whose shots never change their cast is still one pass.
    for sh in out.iter_mut() {
        let cast = if sh.actors.is_empty() { &actors } else { &sh.actors };
        let set = if sh.props.is_empty() { &props } else { &sh.props };
        let cs: Vec<String> = cast.iter().map(|a| format!("{},{},{},{},{},{},{}", a.name, a.x, a.z, a.pose, a.mood, a.yaw, a.gesture)).collect();
        let ps: Vec<String> = set.iter().map(|p| format!("{},{},{},{},{:?}", p.0, p.1, p.2, p.3, p.4)).collect();
        sh.key = format!("{}#{}#{}", sh.scene, cs.join(";"), ps.join(";"));
    }
    // a pass renders one key: its stage, its cast and its props
    if let Ok(k) = std::env::var("CUTE3D_ONLY_KEY") {
        let k: usize = k.parse().unwrap_or(0);
        let mut keys: Vec<String> = Vec::new();
        for sh in &out { if !keys.contains(&sh.key) { keys.push(sh.key.clone()); } }
        if let Some(sel) = out.iter().find(|sh| sh.key == keys[k.min(keys.len().saturating_sub(1))]) {
            let _ = FILM_SCENE.set(sel.scene.clone());
            let _ = FILM_ACTORS.set(if sel.actors.is_empty() { actors.clone() } else { sel.actors.clone() });
            let set = if sel.props.is_empty() { props.clone() } else { sel.props.clone() };
            if !set.is_empty() { let _ = FILM_PROPS.set(set); }
        }
        return out;
    }
    if !props.is_empty() { let _ = FILM_PROPS.set(props); }
    let _ = FILM_ACTORS.set(actors);
    // a per-scene pass (see the driver in main) overrides the file's first scene line
    if let Some(one) = std::env::var("CUTE3D_ONLY_SCENE").ok() {
        let _ = FILM_SCENE.set(one);
    } else if let Some(sc) = scenes.first() {
        let _ = FILM_SCENE.set(sc.clone());
    }
    out
}

fn load_film(path: &str) -> Vec<FilmShot> {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("film plan {path}: {e}"));
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        let mut it = line.splitn(10, ' ');
        let start = it.next().and_then(|v| v.parse().ok()).expect("start frame");
        let end = it.next().and_then(|v| v.parse().ok()).expect("end frame");
        let preset = it.next().and_then(|v| v.parse().ok()).expect("preset");
        let lens_a = it.next().and_then(|v| v.parse().ok()).expect("lens a");
        let lens_b = it.next().and_then(|v| v.parse().ok()).expect("lens b");
        let roll = it.next().and_then(|v| v.parse().ok()).expect("roll");
        let dfield = it.next().expect("subject distance");
        let (dist, dist_b) = match dfield.split_once(':') {
            Some((a, b)) => (a.parse().expect("subject distance start"), b.parse().expect("subject distance end")),
            None => {
                let d: f32 = dfield.parse().expect("subject distance");
                (d, d)
            }
        };
        let look_y = it.next().and_then(|v| v.parse().ok()).expect("look height");
        let caption = it.next().unwrap_or("").replace('_', " ");
        out.push(FilmShot { start, end, preset, lens_a, lens_b, roll, dist, dist_b, look_y, caption, scene: String::from("blocky"), fade_in: 0, fade_out: 0, actors: Vec::new(), props: Vec::new(), key: String::new(), height: None, cross: false, fade_on: false, trans: String::from("cut"), trans_len: 0, caption_engine: None, cam: None, moves: Vec::new(), sounds: Vec::new(), subjects: Vec::new() });
    }
    out
}

fn fov_from_lens(mm: f32) -> f32 {
    2.0 * (12.0f32 / mm).atan() * 180.0 / PI
}
fn smoothstep(p: f32) -> f32 {
    p * p * (3.0 - 2.0 * p)
}
fn lerp(a: f32, b: f32, p: f32) -> f32 {
    a + (b - a) * p
}
/// camMove: seven numbers in, seven out, lerped with smoothstep.
fn cam_move(a: [f32; 7], b: [f32; 7], p: f32) -> ([f32; 7], f32) {
    let q = smoothstep(p);
    let mut v = [0.0f32; 7];
    for i in 0..7 {
        v[i] = lerp(a[i], b[i], q);
    }
    (v, q)
}


// horrorPost: Bloom + Vignette + Noise (+ optional DOF), from extras.js and the vendor
// shaders in the engine zip. Effects run on linear colour, exactly as pmndrs' composer does,
// then the result is encoded to sRGB. Bloom is a bright-pass plus a separable Gaussian per
// mip, which is an approximation of the composer's blur pyramid and is reported as such.
fn f16_to_f32(bits: u16) -> f32 {
    let sign = if bits & 0x8000 != 0 { -1.0f32 } else { 1.0 };
    let exp = ((bits >> 10) & 0x1f) as i32;
    let mant = (bits & 0x03ff) as f32;
    if exp == 0 {
        sign * mant * 2.0f32.powi(-24)
    } else if exp == 31 {
        sign * 65_504.0
    } else {
        sign * (1.0 + mant / 1024.0) * 2.0f32.powi(exp - 15)
    }
}

fn srgb_to_lin_u8(v: u8) -> f32 {
    let s = v as f32 / 255.0;
    if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
}
fn lin_to_srgb_u8(v: f32) -> u8 {
    let c = v.clamp(0.0, 1.0);
    let s = if c <= 0.0031308 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}
fn smoothstep3(a: f32, b: f32, x: f32) -> f32 {
    if (b - a).abs() < 1e-9 { return if x < a { 0.0 } else { 1.0 }; }
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn rand21(x: u32, y: u32, t: u32) -> f32 {
    // fmix32 over (x,y,t). Cheap hashes that keep low bits band the frame into 1px stripes.
    let mut h = x.wrapping_mul(0x9E37_79B9) ^ y.wrapping_mul(0x85EB_CA6B) ^ t.wrapping_mul(0xC2B2_AE35);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7FEB_352D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846C_A68B);
    h ^= h >> 16;
    h as f32 / 4_294_967_296.0
}
fn css_sky_row(y: f32, h: f32, blocky: bool, paper: bool) -> [u8; 3] {
    let t = (y / h).clamp(0.0, 1.0);
    let _ = blocky;
    let stops: [[u8; 3]; 4] = if paper {
        [[0x80, 0xa8, 0x92], [0x80, 0xa8, 0x92], [0x80, 0xa8, 0x92], [0x80, 0xa8, 0x92]]
    } else {
        [[0xae, 0xe7, 0xff], [0xcd, 0xef, 0xfd], [0xff, 0xf3, 0xd6], [0xdf, 0xf6, 0xff]]
    };
    let p = [0.0f32, 0.34, 0.62, 1.0];
    let seg = if t <= p[1] { 0 } else if t <= p[2] { 1 } else { 2 };
    let u = ((t - p[seg]) / (p[seg + 1] - p[seg])).clamp(0.0, 1.0);
    let mut o = [0u8; 3];
    for c in 0..3 {
        let a = stops[seg][c] as f32;
        let b = stops[seg + 1][c] as f32;
        o[c] = (a + (b - a) * u).round().clamp(0.0, 255.0) as u8;
    }
    o
}

fn neutral_rgb(c_in: [f32; 3]) -> [f32; 3] {
    let sc = 0.8 - 0.04;
    let x = c_in[0].min(c_in[1]).min(c_in[2]);
    let off = if x < 0.08 { x - 6.25 * x * x } else { 0.04 };
    let mut c = [c_in[0] - off, c_in[1] - off, c_in[2] - off];
    let peak = c[0].max(c[1]).max(c[2]);
    if peak < sc {
        return [c[0].max(0.0), c[1].max(0.0), c[2].max(0.0)];
    }
    let d = 1.0 - sc;
    let np = 1.0 - d * d / (peak + d - sc);
    for v in c.iter_mut() { *v *= np / peak; }
    let g = 1.0 - 1.0 / (0.15 * (peak - np) + 1.0);
    [0, 1, 2].map(|i| (c[i] * (1.0 - g) + np * g).max(0.0))
}
fn overlay(cb: f32, cs: f32) -> f32 {
    if cb < 0.5 { 2.0 * cb * cs } else { 1.0 - 2.0 * (1.0 - cb) * (1.0 - cs) }
}

/// The engine's vignette factor at a pixel: VignetteTechnique.DEFAULT multiplies the colour by
/// smoothstep(0.8, offset * 0.799, d * (darkness + offset)), with the values extras.js:60 passes.
fn vignette_k(x: f32, y: f32, w: f32, h: f32) -> f32 {
    let (offset, darkness) = (0.28f32, 0.62f32);
    let uvx = (x + 0.5) / w;
    let uvy = (y + 0.5) / h;
    let d = ((uvx - 0.5) * (uvx - 0.5) + (uvy - 0.5) * (uvy - 0.5)).sqrt();
    let x0 = d * (darkness + offset);
    let t = ((x0 - 0.8) / (offset * 0.799 - 0.8)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn horror_post_f32(lin: &mut [f32], w: usize, h: usize, t: f32, bloom_out: Option<&mut Vec<f32>>) {
    let n = w * h;
    // Bloom, as pmndrs' BloomEffect does it: luminance threshold 0.55, then MipmapBlurPass with
    // 8 levels at half resolution each (vendor/postprocessing.js:3946-4010), the 13-tap downsample
    // kernel (WEIGHT_INNER 0.125, WEIGHT_OUTER 0.05556, border taps dropped, :3828-3833), and the
    // upsample from :3873-3881 - a 3x3 tent (corners 0.0625, edges 0.125, centre 0.25) LERPED into
    // the level above with radius 0.85, not added to it. Adding is what washed the frame to grey.
    const LEVELS: usize = 9;
    const RADIUS: f32 = 0.85;
    let mut levels: Vec<(usize, usize, Vec<f32>)> = Vec::with_capacity(LEVELS);
    let mut l0 = vec![0.0f32; n * 3];
    for i in 0..n {
        let (r, g, b) = (lin[i * 3], lin[i * 3 + 1], lin[i * 3 + 2]);
        let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        if lum > 0.55 { l0[i * 3] = r; l0[i * 3 + 1] = g; l0[i * 3 + 2] = b; }
    }
    levels.push((w, h, l0));
    const INNER: f32 = 0.125;
    const OUTER: f32 = 0.05556;
    fn tap(buf: &[f32], bw: usize, bh: usize, x: i64, y: i64, c: usize) -> f32 {
        if x < 0 || y < 0 || x >= bw as i64 || y >= bh as i64 { 0.0 }
        else { buf[((y as usize) * bw + x as usize) * 3 + c] }
    }
    for lv in 1..LEVELS {
        let (pw, ph) = (levels[lv - 1].0, levels[lv - 1].1);
        let (cw, ch) = ((pw / 2).max(1), (ph / 2).max(1));
        // allow the chain down to a single-pixel level: stopping at 2x5 left no low-frequency
        // value to spread across the frame, which showed up as a sky with the raw CSS and no bloom
        if cw == pw && ch == ph { break; }
        let prev = levels[lv - 1].2.clone();
        let mut cur = vec![0.0f32; cw * ch * 3];
        for y in 0..ch {
            for x in 0..cw {
                let (sx, sy) = ((x * 2) as i64, (y * 2) as i64);
                for c in 0..3 {
                    let mut acc = 0.0f32;
                    for (dx, dy) in [(-1i64, 1i64), (1, 1), (-1, -1), (1, -1)] {
                        acc += INNER * tap(&prev, pw, ph, sx + dx, sy + dy, c);
                    }
                    for (dx, dy) in [(-2i64, 2i64), (0, 2), (2, 2), (-2, 0), (2, 0), (-2, -2), (0, -2), (2, -2)] {
                        acc += OUTER * tap(&prev, pw, ph, sx + dx, sy + dy, c);
                    }
                    acc += OUTER * tap(&prev, pw, ph, sx, sy, c);
                    cur[(y * cw + x) * 3 + c] = acc;
                }
            }
        }
        levels.push((cw, ch, cur));
    }
    // upsample: mix(support, tent(current), radius), smallest level first
    for lv in (1..levels.len()).rev() {
        let (cw, ch) = (levels[lv].0, levels[lv].1);
        let cur = levels[lv].2.clone();
        let (pw, ph) = (levels[lv - 1].0, levels[lv - 1].1);
        let mut base = levels[lv - 1].2.clone();
        for y in 0..ph {
            for x in 0..pw {
                let u = (x as f32 + 0.5) / pw as f32 * cw as f32;
                let v = (y as f32 + 0.5) / ph as f32 * ch as f32;
                for c in 0..3 {
                    let mut acc = 0.0f32;
                    for (dx, dy, wgt) in [
                        (-1i64, 1i64, 0.0625f32), (0, 1, 0.125), (1, 1, 0.0625),
                        (-1, 0, 0.125), (0, 0, 0.25), (1, 0, 0.125),
                        (-1, -1, 0.0625), (0, -1, 0.125), (1, -1, 0.0625),
                    ] {
                        let sx = u.round() as i64 + dx;
                        let sy = v.round() as i64 + dy;
                        acc += wgt * tap(&cur, cw, ch, sx.clamp(0, cw as i64 - 1), sy.clamp(0, ch as i64 - 1), c);
                    }
                    let i = (y * pw + x) * 3 + c;
                    base[i] = base[i] + (acc - base[i]) * RADIUS;
                }
            }
        }
        levels[lv - 1].2 = base;
    }
    let bloom = levels[0].2.clone();
    if let Some(dst) = bloom_out { *dst = bloom.clone(); }
    for i in 0..n * 3 {
        let b = (bloom[i] * 0.85).clamp(0.0, 1.0);
        let base = lin[i].clamp(0.0, 1.0);
        lin[i] = 1.0 - (1.0 - base) * (1.0 - b);
    }
    // Vignette, the engine's technique. vendor/postprocessing.js:13696-13699:
    //   #if VIGNETTE_TECHNIQUE == 0
    //   float d = distance(uv, center);
    //   color *= smoothstep(0.8, offset * 0.799, d * (darkness + offset));
    // VignetteEffect's constructor defaults technique to VignetteTechnique.DEFAULT (:13712) and
    // extras.js:60 passes only { darkness: 0.62, offset: 0.28 }, so technique 0 is what runs. It
    // MULTIPLIES the colour, which is why the engine's sky compresses by a ratio that grows with
    // distance from the centre. The port used technique 1 (a mix toward grey), which is the wrong
    // branch: that is where the 64.81 came from, not from the numbers being hard to fit.
    for y in 0..h {
        for x in 0..w {
            // edge0 > edge1: the shader is written that way, and the ramp inverts with it
            let k = vignette_k(x as f32, y as f32, w as f32, h as f32);
            for c in 0..3 {
                let i = (y * w + x) * 3 + c;
                lin[i] *= k;
            }
        }
    }
    // Noise: OVERLAY blend at opacity 0.16, seeded by uv*(1+time)
    for y in 0..h {
        for x in 0..w {
            let uvx = (x as f32 + 0.5) / w as f32;
            let uvy = (y as f32 + 0.5) / h as f32;
            let _ = (x, y);
            // rand(p) = fract(sin(dot(p, vec2(12.9898,78.233))) * 43758.5453)
            let px = uvx * (1.0 + t);
            let py = uvy * (1.0 + t);
            let v = (px * 12.9898 + py * 78.233).sin() * 43758.5453;
            let nz = v - v.floor();
            for c in 0..3 {
                let i = (y * w + x) * 3 + c;
                let base = lin[i];
                let bl = overlay(base, nz);
                lin[i] = base * (1.0 - 0.16) + bl * 0.16;
            }
        }
    }
}


thread_local! { static LAP: std::cell::RefCell<Option<std::time::Instant>> = const { std::cell::RefCell::new(None) }; }
/// Coarse stage timing, off unless CUTE3D_TIME is set. Prints the ms since the previous lap.
fn lap(name: &str) {
    if std::env::var("CUTE3D_TIME").is_err() { return; }
    LAP.with(|l| {
        let now = std::time::Instant::now();
        let prev = l.borrow_mut().replace(now).unwrap_or(now);
        eprintln!("TIME {name} {}ms", (now - prev).as_millis());
    });
}


/// Appearance for a film actor, keyed by the name the .film file gives it, so a cast is
/// distinct people (hair, clothes, skin, height, accessory) instead of identical clones.
/// Unknown names get a deterministic look from a hash of the name. Returns (opts, scale).
fn actor_look(name: &str, pose: u8, mood: u8, gesture: u8) -> (BlockyOpts, f32) {
    let mut o = BlockyOpts { pose, mood, gesture, ..Default::default() };
    let scale = match name {
        "nora" => { o.shirt=0xff5d8f; o.pants=0x7b2d8b; o.skin=0xf2c49b; o.hair_color=0x5a3418; o.brows=0x5a3418; o.hair=6; o.lashes=true; o.freckles=true; o.bag=Some(0xffc93c); 0.72 }
        "sam" => { o.shirt=0x14b8a6; o.pants=0x1e3a5f; o.skin=0xd99a63; o.hair_color=0x17120f; o.hair=1; 0.95 }
        "mayor" => { o.shirt=0x243b6b; o.pants=0x1a1a22; o.skin=0xe8b48a; o.hair_color=0xb8b0a4; o.brows=0x8a8274; o.hair=4; o.tie=Some(0xe5383b); o.mustache=Some(0xb8b0a4); 1.06 }
        "baker" => { o.shirt=0xffffff; o.pants=0x6b4a2f; o.skin=0xc68642; o.hair_color=0x2a1a0e; o.hair=5; o.apron=Some(0xf59e0b); 1.0 }
        "teacher" => { o.shirt=0x8b5cf6; o.pants=0x3b2d5c; o.skin=0xf2c49b; o.hair_color=0x3a2410; o.brows=0x3a2410; o.hair=3; o.glasses=true; o.earrings=Some(0xffc93c); o.bag=Some(0x243b6b); 0.98 }
        "kid" => { o.shirt=0xffc93c; o.pants=0x2a9d4b; o.skin=0xd99a63; o.hair_color=0x17120f; o.hair=2; o.freckles=true; 0.68 }
        "parade1" => { o.shirt=0xe5383b; o.pants=0xffffff; o.skin=0xe8b48a; o.hair=2; o.stripes=Some(0xffffff); 1.02 }
        "parade2" => { o.shirt=0x2a9d4b; o.pants=0x243b6b; o.skin=0x8d5524; o.hair_color=0x17120f; o.hair=5; o.stripes=Some(0xffc93c); 0.97 }
        "parade3" => { o.shirt=0xff7b3d; o.pants=0x5c2e0e; o.skin=0xf2c49b; o.hair_color=0xb5651f; o.brows=0xb5651f; o.hair=1; o.stripes=Some(0x2766d6); 1.04 }
        "parade4" => { o.shirt=0x2766d6; o.pants=0xe5383b; o.skin=0xc68642; o.hair_color=0x17120f; o.hair=0; o.bowtie=Some(0xffc93c); 0.92 }
        _ => {
            let mut h: u32 = 2166136261;
            for c in name.bytes() { h = (h ^ c as u32).wrapping_mul(16777619); }
            let shirts=[0x14b8a6,0xff7b3d,0x8b5cf6,0x2a9d4b,0xe5383b,0x2766d6,0xffc93c,0xff5d8f];
            let pants=[0x1e3a5f,0x5c2e0e,0x3b2d5c,0x23232a,0x7b2d8b,0x14532d];
            let skins=[0xf2c49b,0xe8b48a,0xd99a63,0xc68642,0x8d5524];
            let hairs=[0x17120f,0x5a3418,0xb5651f,0x3a2410,0xb8b0a4];
            o.shirt=shirts[(h%8) as usize]; o.pants=pants[((h>>3)%6) as usize];
            o.skin=skins[((h>>6)%5) as usize]; o.hair_color=hairs[((h>>9)%5) as usize]; o.brows=o.hair_color;
            o.hair=((h>>12)%7) as u8;
            o.glasses=(h>>15)%7==0; o.freckles=(h>>17)%3==0; o.lashes=(h>>19)%3==0;
            if (h>>21)%3==0 { o.bag=Some(shirts[((h>>23)%8) as usize]); }
            if (h>>25)%5==0 { o.stripes=Some(0xffffff); }
            0.84 + ((h>>27)%5) as f32 * 0.05
        }
    };
    (o, scale)
}

/// A living town set for film scenes: road, houses, trees, lamps, bunting, stalls,
/// clouds, birds, bushes and flowers, so actors never stand on empty sand.
fn blk_town(b: &mut Builder) {
    // road the parade walks on + sidewalks + dashed centre line
    b.rbox(34.0, 0.08, 3.4, 0x5b6b7f, Vec3::new(0.0, 0.04, -0.7), 0.02); b.ncast();
    b.rbox(34.0, 0.1, 0.7, 0xd8cfc0, Vec3::new(0.0, 0.05, 1.35), 0.02); b.ncast();
    b.rbox(34.0, 0.1, 0.7, 0xd8cfc0, Vec3::new(0.0, 0.05, -2.75), 0.02); b.ncast();
    for i in -8..=8 { b.rbox(0.9, 0.04, 0.18, 0xfff6d8, Vec3::new(i as f32 * 1.9, 0.1, -0.7), 0.0); b.ncast(); }
    // houses across the back, varied colours
    for (x, wall) in [(-7.6f32,0xb5623c),(-3.9,0xe8a87c),(0.0,0xf2d492),(3.9,0x9fc5a8),(7.6,0xd98cb3)] {
        blk_house(b, Vec3::new(x, 0.0, -7.6), wall);
    }
    // trees between houses and at the sides
    for (x,z,s) in [(-5.8f32,-5.4f32,1.15f32),(-1.95,-5.6,0.95),(1.95,-5.4,1.2),(5.8,-5.6,1.0),(-8.6,-3.4,1.3),(8.6,-3.4,1.25)] {
        blk_tree(b, Vec3::new(x, 0.0, z), s);
    }
    // lamps with glowing globes
    for x in [-4.6f32, 4.6] {
        b.cyln(0.07, 3.1, 0x334155, Vec3::new(x, 1.55, -3.1), 10.0);
        b.sphere(0.24, 0xffe9a8, Vec3::new(x, 3.25, -3.1)); b.ncast();
        b.cone_n(0.36, 0.3, 0x334155, Vec3::new(x, 3.55, -3.1), 10.0);
    }
    // bunting strung across the street
    let flag_cols=[0xe5383b,0xffc93c,0x2a9d4b,0x2766d6,0xff5d8f,0xff7b3d];
    for i in 0..25 {
        let x=-7.2 + i as f32*0.6;
        let y=4.55 - (1.0-(x/7.2).powi(2))*0.55;
        b.push_rot(Prim::Cone, Xf::at(Vec3::new(x,y,-4.4)).rot(Vec3::new(PI,0.0,0.0)).scale(Vec3::new(1.0,1.0,0.18)), flag_cols[i%6], [0.24,0.5,3.0,0.0]);
        b.ncast();
    }
    // market stall left, crates + barrels right
    blk_table(b, Vec3::new(-5.9, 0.0, -3.1));
    for i in 0..3 { b.sphere(0.24, [0xe5383b,0xffc93c,0x2a9d4b][i], Vec3::new(-6.6+i as f32*0.65, 1.62, -3.1)); b.ncast(); }
    b.rbox(2.6, 0.12, 1.7, 0xe5383b, Vec3::new(-5.9, 2.75, -3.1), 0.03);
    for x in [-7.0f32,-4.8] { b.cyln(0.06, 2.7, 0x7a5030, Vec3::new(x, 1.35, -3.1), 8.0); }
    for (x,y,z,c) in [(5.0f32,0.4f32,-2.9f32,0xb5651f),(5.85,0.4,-2.9,0xd9822f),(5.42,1.18,-2.9,0x9a6b3f)] {
        b.rbox(0.8,0.8,0.8,c,Vec3::new(x,y,z),0.04);
    }
    for x in [6.7f32,7.45] { b.cyln(0.34,0.9,0x8a5a33,Vec3::new(x,0.45,-2.9),12.0); }
    // bushes + flowers along the back sidewalk
    for i in 0..13 {
        let x=-7.8+i as f32*1.3;
        b.sphere_s(0.34, if i%2==0 {0x4c7d31} else {0x3f6b2a}, Vec3::new(x,0.3,-3.35), Vec3::new(1.25,0.8,1.0));
        b.sphere(0.09, flag_cols[i%6], Vec3::new(x+0.25,0.55,-3.15)); b.ncast();
        b.sphere(0.09, flag_cols[(i+3)%6], Vec3::new(x-0.28,0.48,-3.2)); b.ncast();
    }

    // foreground plaza so the bottom of frame is a place, not empty sand
    b.rbox(34.0, 0.06, 6.0, 0xe6d7bd, Vec3::new(0.0, 0.03, 4.6), 0.02); b.ncast();
    for i in -6..=6 { b.rbox(0.08, 0.03, 6.0, 0xc9b48f, Vec3::new(i as f32 * 2.2, 0.07, 4.6), 0.0); b.ncast(); }
    for x in [-4.4f32, 4.4] {
        b.rbox(1.7, 0.55, 0.8, 0xb5623c, Vec3::new(x, 0.28, 3.1), 0.05);
        for i in 0..4 {
            b.sphere_s(0.3, 0x4c7d31, Vec3::new(x - 0.6 + i as f32 * 0.4, 0.72, 3.1), Vec3::new(1.1, 0.75, 1.0));
            b.sphere(0.1, flag_cols[i % 6], Vec3::new(x - 0.6 + i as f32 * 0.4, 0.92, 3.25)); b.ncast();
        }
        // bench
        b.rbox(1.9, 0.12, 0.55, 0x9a6b3f, Vec3::new(x, 0.55, 4.7), 0.03);
        b.rbox(1.9, 0.5, 0.1, 0x9a6b3f, Vec3::new(x, 0.95, 4.98), 0.03);
        for dx in [-0.8f32, 0.8] { b.rbox(0.12, 0.55, 0.5, 0x334155, Vec3::new(x + dx, 0.28, 4.7), 0.02); }
    }
    // clouds, sun, birds
    for (x,y,z,s) in [(-5.5f32,6.8f32,-13.0f32,1.2f32),(0.5,7.6,-14.0,1.5),(6.0,6.6,-13.0,1.0)] {
        for (dx,dy,r) in [(0.0f32,0.0f32,0.85f32),(0.85,-0.12,0.62),(-0.85,-0.1,0.58)] {
            b.sphere_s(r*s, 0xffffff, Vec3::new(x+dx*s,y+dy*s,z), Vec3::new(1.35,0.62,0.8)); b.ncast();
        }
    }
    b.sphere(0.75, 0xffd93d, Vec3::new(-6.4, 8.2, -14.0)); b.ncast();
    for (x,y) in [(-2.6f32,5.9f32),(2.9,6.3),(4.1,5.7)] {
        for k in [-1.0f32,1.0] {
            b.push_rot(Prim::Box, Xf::at(Vec3::new(x+k*0.22,y,-11.0)).rot(Vec3::new(0.0,0.0,k*0.55)), 0x334155, [0.5,0.07,0.07,0.0]);
            b.ncast();
        }
    }
}

fn blocky_scene() -> Scene {
    let mut b = Builder::new();
    if std::env::var("CUTE3D_NO_FLOOR").is_err() {
        b.rbox(30.0, 0.2, 30.0, 0xf3e5c8, Vec3::new(0.0, -0.1, 0.0), 0.04);
    }
    if std::env::var("CUTE3D_FLOOR_NOCAST").is_ok() {
        if let Some(n) = b.nodes.last_mut() { n.casts = false; }
    }
    let dbg = std::env::var("CUTE3D_DEBUG_COLORS").is_ok();
    let (shirt, skin) = if dbg { (0xff0000, 0x00ff00) } else { (0xf4f4f2, 0xe8b48a) };
    if std::env::var("CUTE3D_CAM").is_ok() {
        let pr = CAM_PRESETS[0]; // dutch-push-in
        let a = [0.0, 2.6, 7.2, 0.0, 1.4, 0.0, fov_from_lens(pr.lens[0])];
        let bb = [0.0, 2.2, 5.6, 0.0, 1.4, 0.0, fov_from_lens(pr.lens[1])];
        let (v, _) = cam_move(a, bb, 0.5);
        let mut o = BlockyOpts::default();
        o.shirt = 0xf4f4f2;
        blocky_char(&mut b, &o);
        return Scene { nodes: b.nodes, cam_pos: Vec3::new(v[0], v[1], v[2]), cam_look: Vec3::new(v[3], v[4], v[5]), fov_deg: v[6], roll: -pr.roll, actor_map: Vec::new(), walk_limbs: Vec::new() };
    }
    if std::env::var("CUTE3D_SET").is_ok() {
        let mut ranges: Vec<(&str, usize, usize)> = Vec::new();
        let mark = |b: &Builder, name: &'static str, from: usize, ranges: &mut Vec<(&str, usize, usize)>| {
            ranges.push((name, from, b.nodes.len()));
        };
        let n0 = b.nodes.len();
        blk_house(&mut b, Vec3::new(-0.85, 0.0, -11.5), 0xb5623c);
        mark(&b, "house", n0, &mut ranges);
        let n1 = b.nodes.len();
        blk_tree(&mut b, Vec3::new(1.55, 0.0, -6.5), 1.0);
        mark(&b, "tree", n1, &mut ranges);
        let n2 = b.nodes.len();
        blk_table(&mut b, Vec3::new(-0.25, 0.0, -1.5));
        mark(&b, "table", n2, &mut ranges);
        let n3 = b.nodes.len();
        blk_plate(&mut b, Vec3::new(-0.87, 1.4, -1.5));
        mark(&b, "plate", n3, &mut ranges);
        let n4 = b.nodes.len();
        blk_pancakes(&mut b, Vec3::new(-0.87, 1.42, -1.5));
        mark(&b, "pancakes", n4, &mut ranges);
        let n5 = b.nodes.len();
        blk_pan(&mut b, Vec3::new(-1.4, 1.42, -1.5));
        mark(&b, "pan", n5, &mut ranges);
        let mut o = BlockyOpts::default();
        o.shirt = 0xf4f4f2;
        let cs = b.nodes.len();
        blocky_char(&mut b, &o);
        // the character stands clear of the table's front leg: its legs span z -0.85..-0.35
        // at z=-0.6, and the table leg's front face is at z=-0.74, so it moved +0.15 forward.
        for i in cs..b.nodes.len() { b.nodes[i].xf.t += Vec3::new(0.72, 0.0, -0.33); }
        // the engine's own scene declares these; the gate measures the character, not a
        // 31-node blob of everything that touches it
        let mut actor_map: Vec<(String, Vec<usize>)> = ranges.iter().map(|(n, a, b2)| (n.to_string(), (*a..*b2).collect())).collect();
        actor_map.push(("char".to_string(), (cs..b.nodes.len()).collect()));
        return Scene { nodes: b.nodes, cam_pos: Vec3::new(0.0, 3.2, 9.0), cam_look: Vec3::new(0.0, 1.6, 0.0), fov_deg: 40.0, roll: 0.0, actor_map, walk_limbs: Vec::new() };
    }
    let film_cast = FILM_ACTORS.get().map(|l| !l.is_empty()).unwrap_or(false);
    if film_cast { blk_town(&mut b); }
    let (o, first_scale) = if std::env::var("CUTE3D_BLOCKY2").is_ok() {
        (BlockyOpts { shirt, skin, hair: 3, mood: 2, glasses: true, freckles: true, tie: Some(0x2b6cb0), ..Default::default() }, 1.0)
    } else if let Some(first) = FILM_ACTORS.get().and_then(|l| l.first()) {
        // the film's first actor is the default character, with its own look, pose and mood
        actor_look(&first.name, first.pose, first.mood, first.gesture)
    } else {
        (BlockyOpts { shirt, skin, ..Default::default() }, 1.0)
    };
    let cs = b.nodes.len();
    let first_limbs = blocky_char(&mut b, &o);
    let mut walk_limbs: Vec<(String, usize, Vec3, f32, f32, u8)> = Vec::new();
    if first_scale != 1.0 {
        for i in cs..b.nodes.len() { b.nodes[i].xf.t *= first_scale; b.nodes[i].xf.s *= first_scale; }
    }
    // the film file's actors: one character each, placed by the file. With no file the single
    // default character stays at the origin, which is where every measured scene expects it.
    let mut actor_map_extra: Vec<(String, Vec<usize>)> = Vec::new();
    if let Some(list) = FILM_ACTORS.get() {
        for (k, a) in list.iter().enumerate() {
            let from = if k == 0 { cs } else { b.nodes.len() };
            let (limbs, sc) = if k > 0 {
                let (oo, sc) = actor_look(&a.name, a.pose, a.mood, a.gesture);
                let limbs = blocky_char(&mut b, &oo);
                if sc != 1.0 {
                    for i in from..b.nodes.len() { b.nodes[i].xf.t *= sc; b.nodes[i].xf.s *= sc; }
                }
                (limbs, sc)
            } else { (first_limbs.clone(), first_scale) };
            let yq = Quat::from_rotation_y(a.yaw.to_radians());
            for i in from..b.nodes.len() {
                b.nodes[i].xf.t = yq * b.nodes[i].xf.t + Vec3::new(a.x, 0.0, a.z);
                b.nodes[i].xf.q = yq * b.nodes[i].xf.q;
            }
            let phase = a.name.bytes().map(|c| c as f32).sum::<f32>() * 0.37;
            for (idx, pivot, factor, mode) in limbs {
                walk_limbs.push((a.name.clone(), idx, yq * (pivot * sc) + Vec3::new(a.x, 0.0, a.z), factor, phase, mode));
            }
            actor_map_extra.push((a.name.clone(), (from..b.nodes.len()).collect()));
        }
    }
    // native moving props: crate/box/table/ball built as scene nodes and registered in
    // actor_map (unique suffixes) so `move crate x z x2 z2` slides them like actors
    // (merged 2026-12-25 from port-new tree, Tilt Town prop fix)
    if let Some(list) = FILM_PROPS.get() {
        let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        for (name, px, pz, _yaw, _win) in list.iter() {
            if !["crate","box","table","ball","sphere"].contains(&name.as_str()) { continue; }
            let k = { let e = counts.entry(name.clone()).or_insert(0); *e += 1; *e };
            let uname = if k == 1 { name.clone() } else { format!("{name}{k}") };
            let from = b.nodes.len();
            match name.as_str() {
                "crate" | "box" => {
                    b.rbox(0.9, 0.9, 0.9, 0xb5651f, Vec3::new(*px, 0.45, *pz), 0.04);
                    b.rbox(0.94, 0.14, 0.94, 0x8a4d16, Vec3::new(*px, 0.83, *pz), 0.02);
                    b.rbox(0.94, 0.14, 0.94, 0x8a4d16, Vec3::new(*px, 0.08, *pz), 0.02);
                }
                "table" => blk_table(&mut b, Vec3::new(*px, 0.0, *pz)),
                _ => { b.sphere(0.34, 0xe5383b, Vec3::new(*px, 0.34, *pz)); }
            }
            actor_map_extra.push((uname, (from..b.nodes.len()).collect()));
        }
    }
    // CUTE3D_ACTORS=1 declares the character as an actor, the way a story would; the floor
    // (node 0) stays unnamed and is reported as ground.
    let actor_map = if std::env::var("CUTE3D_ACTORS").is_ok() {
        vec![("character".to_string(), (1..b.nodes.len()).collect())]
    } else {
        actor_map_extra
    };
    Scene { nodes: b.nodes, cam_pos: Vec3::new(0.0, 2.2, 6.4), cam_look: Vec3::new(0.0, 1.4, 0.0), fov_deg: 40.0, roll: 0.0, actor_map, walk_limbs }
}

fn test_scene() -> Scene {
    let mut b = Builder::new();
    b.circle(9.0, 0xeaf6ff, Vec3::new(0.0, 0.0, 0.0), Vec3::new(-PI / 2.0, 0.0, 0.0));
    if std::env::var("CUTE3D_TORUS_TEST").is_ok() {
        // diagnostic: a single brim-shaped torus, horizontal, plus a reference box
        b.torus(0.55, 0.11, 0xffffff, Vec3::new(0.0, 1.4, 0.0), Vec3::new(PI / 2.0, 0.0, 0.0));
        b.boxp(0.4, 0.4, 0.4, 0xff5d5d, Vec3::new(0.0, 1.4, 0.0));
        return Scene { nodes: b.nodes, cam_pos: Vec3::new(0.0, 3.1, 8.2), cam_look: Vec3::new(0.0, 1.5, 0.0), fov_deg: 40.0, roll: 0.0, actor_map: Vec::new(), walk_limbs: Vec::new() };
    }
    let start = b.nodes.len();
    chibi(
        &mut b,
        &ChibiOpts { coat: 0xff7b3d, hat: 0xff5d5d, scarf: Some(0x2b6cb0), ..Default::default() },
    );
    translate(&mut b, start, Vec3::new(-0.7, 0.0, 0.2), 0.35);
    let start = b.nodes.len();
    chibi(
        &mut b,
        &ChibiOpts {
            coat: 0x4a90d9,
            hat: 0xffd93d,
            backpack: Some(0x7a4a2b),
            pants: 0x2b4c8c,
            ..Default::default()
        },
    );
    translate(&mut b, start, Vec3::new(0.8, 0.0, -0.2), -0.4);
    snow(&mut b, 220, 13.0, 11.0, 0.0, 0.45);
    Scene { nodes: b.nodes, cam_pos: Vec3::new(0.0, 3.1, 8.2), cam_look: Vec3::new(0.0, 1.5, 0.0), fov_deg: 40.0, roll: 0.0, actor_map: Vec::new(), walk_limbs: Vec::new() }
}

// ---------------------------------------------------------------- meshes

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Vtx {
    pos: [f32; 3],
    nrm: [f32; 3],
}

fn sphere_mesh(r: f32, wseg: u32, hseg: u32, phi_len: f32) -> (Vec<Vtx>, Vec<u32>) {
    let mut v = Vec::new();
    let mut i = Vec::new();
    for iy in 0..=hseg {
        let vv = iy as f32 / hseg as f32;
        let phi = vv * phi_len;
        for ix in 0..=wseg {
            let uu = ix as f32 / wseg as f32;
            let theta = uu * 2.0 * PI;
            let n = Vec3::new(phi.sin() * theta.cos(), phi.cos(), phi.sin() * theta.sin());
            v.push(Vtx { pos: [n.x * r, n.y * r, n.z * r], nrm: [n.x, n.y, n.z] });
        }
    }
    for iy in 0..hseg {
        for ix in 0..wseg {
            let a = iy * (wseg + 1) + ix;
            let b = a + wseg + 1;
            i.extend_from_slice(&[a, b, a + 1, b, b + 1, a + 1]);
        }
    }
    (v, i)
}

fn box_mesh(w: f32, h: f32, d: f32) -> (Vec<Vtx>, Vec<u32>) {
    let (x, y, z) = (w / 2.0, h / 2.0, d / 2.0);
    let faces = [
        (Vec3::Z, [(-x, -y, z), (x, -y, z), (x, y, z), (-x, y, z)]),
        (Vec3::NEG_Z, [(x, -y, -z), (-x, -y, -z), (-x, y, -z), (x, y, -z)]),
        (Vec3::X, [(x, -y, z), (x, -y, -z), (x, y, -z), (x, y, z)]),
        (Vec3::NEG_X, [(-x, -y, -z), (-x, -y, z), (-x, y, z), (-x, y, -z)]),
        (Vec3::Y, [(-x, y, z), (x, y, z), (x, y, -z), (-x, y, -z)]),
        (Vec3::NEG_Y, [(-x, -y, -z), (x, -y, -z), (x, -y, z), (-x, -y, z)]),
    ];
    let mut v = Vec::new();
    let mut i = Vec::new();
    for (n, quad) in faces {
        let base = v.len() as u32;
        for p in quad {
            v.push(Vtx { pos: [p.0, p.1, p.2], nrm: [n.x, n.y, n.z] });
        }
        i.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    (v, i)
}

/// three.js CapsuleGeometry: a cylinder of height `len` with hemispherical caps.
fn capsule_mesh(r: f32, len: f32, cap_seg: u32, rad_seg: u32) -> (Vec<Vtx>, Vec<u32>) {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    let half = len / 2.0;
    // top cap
    for iy in 0..=cap_seg {
        let phi = (iy as f32 / cap_seg as f32) * PI / 2.0;
        for ix in 0..=rad_seg {
            let theta = (ix as f32 / rad_seg as f32) * 2.0 * PI;
            let n = Vec3::new(phi.sin() * theta.cos(), phi.cos(), phi.sin() * theta.sin());
            v.push(Vtx { pos: [n.x * r, n.y * r + half, n.z * r], nrm: [n.x, n.y, n.z] });
        }
    }
    // bottom cap
    let off = v.len() as u32;
    for iy in 0..=cap_seg {
        let phi = (iy as f32 / cap_seg as f32) * PI / 2.0;
        for ix in 0..=rad_seg {
            let theta = (ix as f32 / rad_seg as f32) * 2.0 * PI;
            let n = Vec3::new(phi.sin() * theta.cos(), -phi.cos(), phi.sin() * theta.sin());
            v.push(Vtx { pos: [n.x * r, n.y * r - half, n.z * r], nrm: [n.x, n.y, n.z] });
        }
    }
    let row = rad_seg + 1;
    for iy in 0..cap_seg {
        for ix in 0..rad_seg {
            let a = iy * row + ix;
            let b = a + row;
            idx.extend_from_slice(&[a, b, a + 1, b, b + 1, a + 1]);
        }
    }
    for iy in 0..cap_seg {
        for ix in 0..rad_seg {
            let a = off + iy * row + ix;
            let b = a + row;
            idx.extend_from_slice(&[a + 1, b, a, b + 1, b, a]);
        }
    }
    // cylinder wall between the two equators
    let soff = v.len() as u32;
    for yy in [half, -half] {
        for ix in 0..=rad_seg {
            let theta = (ix as f32 / rad_seg as f32) * 2.0 * PI;
            let (nx, nz) = (theta.cos(), theta.sin());
            v.push(Vtx { pos: [nx * r, yy, nz * r], nrm: [nx, 0.0, nz] });
        }
    }
    for ix in 0..rad_seg {
        let a = soff + ix;
        let b = soff + row + ix;
        idx.extend_from_slice(&[a, b, a + 1, b, b + 1, a + 1]);
    }
    (v, idx)
}

fn cone_mesh(r: f32, h: f32, seg: u32) -> (Vec<Vtx>, Vec<u32>) {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    let half = h / 2.0;
    for i in 0..=seg {
        let th = (i as f32 / seg as f32) * 2.0 * PI;
        let n = Vec3::new(th.cos(), 0.6, th.sin()).normalize();
        v.push(Vtx { pos: [r * th.cos(), -half, r * th.sin()], nrm: [n.x, n.y, n.z] });
        v.push(Vtx { pos: [0.0, half, 0.0], nrm: [n.x, n.y, n.z] });
    }
    for i in 0..seg {
        let a = i * 2;
        idx.extend_from_slice(&[a, a + 1, a + 2]);
    }
    let base = v.len() as u32;
    v.push(Vtx { pos: [0.0, -half, 0.0], nrm: [0.0, -1.0, 0.0] });
    for i in 0..=seg {
        let th = (i as f32 / seg as f32) * 2.0 * PI;
        v.push(Vtx { pos: [r * th.cos(), -half, r * th.sin()], nrm: [0.0, -1.0, 0.0] });
    }
    for i in 0..seg {
        idx.extend_from_slice(&[base, base + 1 + i, base + 2 + i]);
    }
    (v, idx)
}

fn torus_mesh(big: f32, small: f32, rad_seg: u32, tub_seg: u32, arc: f32) -> (Vec<Vtx>, Vec<u32>) {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    for i in 0..=rad_seg {
        let u = (i as f32 / rad_seg as f32) * arc;
        for j in 0..=tub_seg {
            let vv = (j as f32 / tub_seg as f32) * 2.0 * PI;
            let cx = (big + small * vv.cos()) * u.cos();
            let cy = (big + small * vv.cos()) * u.sin();
            let cz = small * vv.sin();
            let n = Vec3::new(vv.cos() * u.cos(), vv.cos() * u.sin(), vv.sin());
            v.push(Vtx { pos: [cx, cy, cz], nrm: [n.x, n.y, n.z] });
        }
    }
    let row = tub_seg + 1;
    for i in 0..rad_seg {
        for j in 0..tub_seg {
            let a = i * row + j;
            let b = a + row;
            idx.extend_from_slice(&[a, b, a + 1, b, b + 1, a + 1]);
        }
    }
    (v, idx)
}

fn circle_mesh_arc(r: f32, seg: u32, a0: f32, len: f32) -> (Vec<Vtx>, Vec<u32>) {
    // three.js CircleGeometry lies in the XY plane facing +Z
    let mut v = vec![Vtx { pos: [0.0, 0.0, 0.0], nrm: [0.0, 0.0, 1.0] }];
    for i in 0..=seg {
        let th = a0 + (i as f32 / seg as f32) * len;
        v.push(Vtx { pos: [r * th.cos(), r * th.sin(), 0.0], nrm: [0.0, 0.0, 1.0] });
    }
    let mut idx = Vec::new();
    for i in 0..seg {
        idx.extend_from_slice(&[0, 1 + i, 2 + i]);
    }
    (v, idx)
}


// Flip any triangle whose geometric winding opposes its vertex normals, so every
// primitive is CCW-outward regardless of how its rings were generated.
fn orient(v: &[Vtx], idx: &mut [u32]) {
    let mut t = 0;
    while t + 2 < idx.len() {
        let (a, b, c) = (idx[t] as usize, idx[t + 1] as usize, idx[t + 2] as usize);
        let p = |i: usize| Vec3::new(v[i].pos[0], v[i].pos[1], v[i].pos[2]);
        let n = |i: usize| Vec3::new(v[i].nrm[0], v[i].nrm[1], v[i].nrm[2]);
        let gn = (p(b) - p(a)).cross(p(c) - p(a));
        let vn = n(a) + n(b) + n(c);
        if gn.dot(vn) < 0.0 {
            idx.swap(t + 1, t + 2);
        }
        t += 3;
    }
}


// three's CylinderGeometry(rTop, rBottom, h, seg): tapered tube with caps.
fn cyl_mesh(r_top: f32, r_bot: f32, h: f32, seg: u32) -> (Vec<Vtx>, Vec<u32>) {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    let half = h / 2.0;
    for (i, (r, y)) in [(r_top, half), (r_bot, -half)].iter().enumerate() {
        let _ = i;
        let slope = (r_bot - r_top) / h;
        for k in 0..=seg {
            let th = (k as f32 / seg as f32) * 2.0 * PI;
            let (nx, nz) = (th.cos(), th.sin());
            let n = Vec3::new(nx, slope, nz).normalize();
            v.push(Vtx { pos: [nx * r, *y, nz * r], nrm: [n.x, n.y, n.z] });
        }
    }
    let row = seg + 1;
    for k in 0..seg {
        let a = k;
        let b = a + row;
        idx.extend_from_slice(&[a, b, a + 1, b, b + 1, a + 1]);
    }
    (v, idx)
}

// three's LatheGeometry(points, seg): revolve a (radius, height) profile around Y.
fn lathe_mesh(profile: &[(f32, f32)], seg: u32) -> (Vec<Vtx>, Vec<u32>) {
    let mut v = Vec::new();
    let mut idx = Vec::new();
    let n = profile.len();
    for k in 0..=seg {
        let th = (k as f32 / seg as f32) * 2.0 * PI;
        let (c, sn) = (th.cos(), th.sin());
        for i in 0..n {
            let (r, y) = profile[i];
            // profile normal: perpendicular to the segment, in the r-y plane
            let (pr, py) = if i == 0 {
                (profile[1].0 - profile[0].0, profile[1].1 - profile[0].1)
            } else if i == n - 1 {
                (profile[n - 1].0 - profile[n - 2].0, profile[n - 1].1 - profile[n - 2].1)
            } else {
                (profile[i + 1].0 - profile[i - 1].0, profile[i + 1].1 - profile[i - 1].1)
            };
            let l = (pr * pr + py * py).sqrt().max(1e-6);
            let (nr, ny) = (py / l, -pr / l);
            v.push(Vtx { pos: [r * c, y, r * sn], nrm: [nr * c, ny, nr * sn] });
        }
    }
    for k in 0..seg {
        for i in 0..n - 1 {
            let a = k * n as u32 + i as u32;
            let b = a + n as u32;
            idx.extend_from_slice(&[a, b, a + 1, b, b + 1, a + 1]);
        }
    }
    (v, idx)
}


// RoundedBoxGeometry, as blocky builds it: box faces with the corners pulled onto
// a radius-r shell (clamp to the inner box, then push out along the normal).
fn rbox_mesh(w: f32, h: f32, d: f32, r: f32) -> (Vec<Vtx>, Vec<u32>) {
    let half = Vec3::new(w / 2.0, h / 2.0, d / 2.0);
    let r = r.min(half.x).min(half.y).min(half.z);
    let inner = half - Vec3::splat(r);
    // Samples per axis must put vertices ON the bevel, not just inside and outside it.
    // A uniform grid spreads the bevel's normal gradient over half the face: on the floor
    // slab that turned the far edge into a wide dark strip.
    let axis_samples = |h: f32, i: f32| -> Vec<f32> {
        let mut v = vec![-h, -h + r * 0.5, -i, 0.0, i, h - r * 0.5, h];
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        v.dedup_by(|a, b| (*a - *b).abs() < 1e-5);
        v
    };
    let mut v = Vec::new();
    let mut idx = Vec::new();
    let mut base = 0u32;
    for axis in 0..3 {
        for sign in [-1.0f32, 1.0] {
            let (u_ax, v_ax) = match axis { 0 => (1, 2), 1 => (0, 2), _ => (0, 1) };
            let su = axis_samples(half[u_ax], inner[u_ax]);
            let sv = axis_samples(half[v_ax], inner[v_ax]);
            for &fv in &sv {
                for &fu in &su {
                    let mut p = Vec3::ZERO;
                    p[axis] = sign * half[axis];
                    p[u_ax] = fu;
                    p[v_ax] = fv;
                    let q = Vec3::new(p.x.clamp(-inner.x, inner.x), p.y.clamp(-inner.y, inner.y), p.z.clamp(-inner.z, inner.z));
                    let mut nn = p - q;
                    if nn.length() < 1e-6 {
                        nn = Vec3::ZERO;
                        nn[axis] = sign;
                    } else {
                        nn = nn.normalize();
                    }
                    let pos = q + nn * r;
                    v.push(Vtx { pos: [pos.x, pos.y, pos.z], nrm: [nn.x, nn.y, nn.z] });
                }
            }
            let row = su.len() as u32;
            let rows = sv.len() as u32;
            for iy in 0..rows - 1 {
                for ix in 0..row - 1 {
                    let a = base + iy * row + ix;
                    let b = a + row;
                    idx.extend_from_slice(&[a, b, a + 1, b, b + 1, a + 1]);
                }
            }
            base += row * rows;
        }
    }
    (v, idx)
}

// paper.js: person() torso profile
const PAPER_TORSO: &[(f32, f32)] = &[(0.0, 0.0), (0.3, 0.02), (0.26, 0.3), (0.31, 0.62), (0.27, 0.8), (0.1, 0.9), (0.0, 0.9)];

// ---------------------------------------------------------------- uniforms

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    view_proj: [[f32; 4]; 4],
    light_view_proj: [[f32; 4]; 4],
    cam_pos: [f32; 4],
    sun_dir: [f32; 4],
    sun_col: [f32; 4],
    fill_dir: [f32; 4],
    fill_col: [f32; 4],
    sky: [f32; 4],
    ground: [f32; 4],
    exposure: f32,
    mode: f32,
    // WGSL aligns the following vec4 to 16 bytes; two f32s of real padding keep the
    // Rust struct the same size as the shader's (264 vs 272 bytes silently fails at draw).
    _gap: [f32; 2],
    pad: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ObjU {
    model: [[f32; 4]; 4],
    normal_mat: [[f32; 4]; 4],
    albedo: [f32; 4],
    rough: f32,
    _pad: [f32; 7],
}

// ---------------------------------------------------------------- shader


const WGSL_MIN: &str = r#"
struct Globals { view_proj: mat4x4<f32>, light_view_proj: mat4x4<f32>, cam_pos: vec4<f32>, sun_dir: vec4<f32>, sun_col: vec4<f32>, fill_dir: vec4<f32>, fill_col: vec4<f32>, sky: vec4<f32>, ground: vec4<f32>, exposure: f32, mode: f32, pad: vec4<f32> };
@group(0) @binding(0) var<uniform> G: Globals;
@group(0) @binding(1) var shadow_tex: texture_depth_2d;
@group(0) @binding(2) var shadow_smp: sampler_comparison;
struct Obj { model: mat4x4<f32>, nrm: mat4x4<f32>, albedo: vec4<f32>, rough: f32, pad: vec3<f32> };
@group(1) @binding(0) var<uniform> O: Obj;
struct VOut { @builtin(position) clip: vec4<f32>, @location(0) world: vec3<f32>, @location(1) nrm: vec3<f32> };
@vertex fn vs(@location(0) pos: vec3<f32>, @location(1) nrm: vec3<f32>) -> VOut {
  var o: VOut;
  let wp = O.model * vec4<f32>(pos, 1.0);
  o.world = wp.xyz;
  o.clip = G.view_proj * wp;
  o.nrm = normalize((O.nrm * vec4<f32>(nrm, 0.0)).xyz);
  return o;
}
@vertex fn vs_shadow(@location(0) pos: vec3<f32>, @location(1) nrm: vec3<f32>) -> @builtin(position) vec4<f32> {
  return G.light_view_proj * O.model * vec4<f32>(pos, 1.0);
}
@fragment fn fs(@location(0) world: vec3<f32>, @location(1) nrm: vec3<f32>) -> @location(0) vec4<f32> {
  let n = normalize(nrm);
  let l = normalize(vec3<f32>(-0.45, 0.75, 0.5));
  let d = max(dot(n, l), 0.0) * 0.75 + 0.35;
  return vec4<f32>(O.albedo.rgb * d, 1.0);
}
"#;

const WGSL: &str = r#"
struct Globals {
  view_proj: mat4x4<f32>,
  light_view_proj: mat4x4<f32>,
  cam_pos: vec4<f32>,
  sun_dir: vec4<f32>,
  sun_col: vec4<f32>,
  fill_dir: vec4<f32>,
  fill_col: vec4<f32>,
  sky: vec4<f32>,
  ground: vec4<f32>,
  exposure: f32,
  mode: f32,
  pad: vec4<f32>,
};
@group(0) @binding(0) var<uniform> G: Globals;
@group(0) @binding(1) var shadow_tex: texture_depth_2d;
@group(0) @binding(2) var shadow_smp: sampler_comparison;

struct Obj { model: mat4x4<f32>, nrm: mat4x4<f32>, albedo: vec4<f32>, rough: f32, pad: vec3<f32> };
@group(1) @binding(0) var<uniform> O: Obj;

struct VOut {
  @builtin(position) clip: vec4<f32>,
  @location(0) world: vec3<f32>,
  @location(1) nrm: vec3<f32>,
  @location(2) light_clip: vec4<f32>,
};

@vertex
fn vs(@location(0) pos: vec3<f32>, @location(1) nrm: vec3<f32>) -> VOut {
  var o: VOut;
  let wp = O.model * vec4<f32>(pos, 1.0);
  o.world = wp.xyz;
  o.clip = G.view_proj * wp;
  o.nrm = normalize((O.nrm * vec4<f32>(nrm, 0.0)).xyz);
  o.light_clip = G.light_view_proj * wp;
  return o;
}

@vertex
fn vs_shadow(@location(0) pos: vec3<f32>, @location(1) nrm: vec3<f32>) -> @builtin(position) vec4<f32> {
  return G.light_view_proj * O.model * vec4<f32>(pos, 1.0);
}

const PI: f32 = 3.14159265;

fn aces(x: vec3<f32>) -> vec3<f32> {
  // three.js ACESFilmicToneMapping (Narkowicz fit on the RRT+ODT approximation)
  let a = 2.51; let b = 0.03; let c = 2.43; let d = 0.59; let e = 0.14;
  return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn srgb(x: vec3<f32>) -> vec3<f32> {
  return select(1.055 * pow(x, vec3<f32>(1.0/2.4)) - 0.055, x * 12.92, x <= vec3<f32>(0.0031308));
}

fn distribution_ggx(n_dot_h: f32, rough: f32) -> f32 {
  let a = rough * rough;
  let a2 = a * a;
  let d = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
  return a2 / (PI * d * d + 1e-7);
}

fn shadow_factor(world: vec3<f32>, n_dot_l: f32) -> f32 {
  let lc = G.light_view_proj * vec4<f32>(world + max(n_dot_l, 0.02) * 0.02 * vec3<f32>(0.0, 1.0, 0.0), 1.0);
  let ndc = lc.xyz / lc.w;
  if (ndc.x < -1.0 || ndc.x > 1.0 || ndc.y < -1.0 || ndc.y > 1.0 || ndc.z < 0.0 || ndc.z > 1.0) { return 1.0; }
  let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
  let bias = 0.0004;
  var sum = 0.0;
  let texel = 1.0 / 2048.0;
  for (var y = -1; y <= 1; y = y + 1) {
    for (var x = -1; x <= 1; x = x + 1) {
      let off = vec2<f32>(f32(x), f32(y)) * texel * 1.6;
      sum = sum + textureSampleCompareLevel(shadow_tex, shadow_smp, uv + off, ndc.z - bias);
    }
  }
  return sum / 9.0;
}

// three's NeutralToneMapping (Khronos PBR neutral)
fn neutral(c_in: vec3<f32>) -> vec3<f32> {
  var c = c_in;
  let start_comp = 0.8 - 0.04;
  let desat = 0.15;
  let x = min(c.r, min(c.g, c.b));
  var offset = 0.0;
  if (x < 0.08) { offset = x - 6.25 * x * x; } else { offset = 0.04; }
  c = c - vec3<f32>(offset);
  let peak = max(c.r, max(c.g, c.b));
  if (peak < start_comp) { return max(c, vec3<f32>(0.0)); }
  let d = 1.0 - start_comp;
  let new_peak = 1.0 - d * d / (peak + d - start_comp);
  c = c * (new_peak / peak);
  let g = 1.0 - 1.0 / (desat * (peak - new_peak) + 1.0);
  return max(c * (1.0 - g) + new_peak * g, vec3<f32>(0.0));
}

@fragment
fn fs(i: VOut) -> @location(0) vec4<f32> {
  var n = normalize(i.nrm);
  let v = normalize(G.cam_pos.xyz - i.world);
  // Only correct a clearly back-facing normal. Flipping every grazing one turned the
  // rounded-box bevel at the floor's far edge into a downward normal, which lit the whole
  // bevel strip with the hemisphere's ground colour (a dark band across the horizon).
  if (dot(n, v) < -0.35) { n = -n; }
  let albedo = O.albedo.rgb;
  let rough = clamp(O.rough, 0.05, 1.0);

  // blocky mode: hemisphere + sun + fill, Lambert, NeutralToneMapping
  if (G.mode > 1.5) {
    if (G.pad.x > 0.5) { return vec4<f32>(srgb(albedo), 1.0); }
    if (O.rough < 0.0) { return vec4<f32>(srgb(albedo), 1.0); }
    let ht = 0.5 * n.y + 0.5;
    let hemi = mix(G.ground.rgb, G.sky.rgb, ht) * G.sky.a;
    let l0 = normalize(-G.sun_dir.xyz);
    let ndl0 = max(dot(n, l0), 0.0);
    var sh = 1.0;
    if (G.pad.z < 0.5) { sh = shadow_factor(i.world, ndl0); }
    let l1 = normalize(-G.fill_dir.xyz);
    let ndl1 = max(dot(n, l1), 0.0);
    var c = albedo * (hemi + G.sun_col.rgb * G.sun_col.a * ndl0 * sh + G.fill_col.rgb * G.fill_col.a * ndl1) / PI;
    if (G.pad.y > 0.5) { return vec4<f32>(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0); }
    c = c * G.exposure;
    // The engine's composer tone-maps in the SCENE pass: three applies the material's tone map
    // into the composer's HDR target, so bloom, vignette and noise see tone-mapped values and the
    // final output only encodes to sRGB. Tone-mapping after the effects instead (the port's old
    // order) crushes the bloomed highlight back down: 240,234,215 where the engine reads
    // 255,244,223. pad.w = 1 when CUTE3D_POST is set.
    c = neutral(c);
    if (G.pad.w > 0.5) { return vec4<f32>(c, 1.0); }
    return vec4<f32>(srgb(c), 1.0);
  }

  // paper mode: MeshLambertMaterial - ambient + one directional, no specular
  if (G.mode > 0.5) {
    let l0 = normalize(-G.sun_dir.xyz);
    let ndl = max(dot(n, l0), 0.0);
    let sh = shadow_factor(i.world, ndl);
    // three's Lambert BRDF divides the irradiance by pi; without it every colour
    // comes out about 1.7x too bright.
    let c = albedo * (G.sky.rgb + G.sun_col.rgb * G.sun_col.a * ndl * sh) / PI;
    return vec4<f32>(srgb(c), 1.0);
  }
  let hemi_t = 0.5 * n.y + 0.5;
  var col = albedo * mix(G.ground.rgb, G.sky.rgb, hemi_t) * 1.05 / PI;

  // light 0: shadowed sun
  let l0 = normalize(-G.sun_dir.xyz);
  let ndl0 = max(dot(n, l0), 0.0);
  let sh0 = shadow_factor(i.world, ndl0);
  let h0 = normalize(l0 + v);
  let ndh0 = max(dot(n, h0), 0.0);
  let spec0 = distribution_ggx(ndh0, rough) * 0.25 * (1.0 - rough) * (1.0 - rough);
  let r0 = G.sun_col.rgb * G.sun_col.a;
  col = col + (albedo / PI * ndl0 + vec3<f32>(spec0 * ndl0)) * r0 * sh0;

  // light 1: unshadowed fill
  let l1 = normalize(-G.fill_dir.xyz);
  let ndl1 = max(dot(n, l1), 0.0);
  let h1 = normalize(l1 + v);
  let ndh1 = max(dot(n, h1), 0.0);
  let spec1 = distribution_ggx(ndh1, rough) * 0.25 * (1.0 - rough) * (1.0 - rough);
  let r1 = G.fill_col.rgb * G.fill_col.a;
  col = col + (albedo / PI * ndl1 + vec3<f32>(spec1 * ndl1)) * r1;

  col = aces(col * G.exposure);
  return vec4<f32>(srgb(col), 1.0);
}
"#;


const WGSL_SKY: &str = r#"
struct SkyU { c0: vec4<f32>, c1: vec4<f32>, c2: vec4<f32>, c3: vec4<f32>, p: vec4<f32> };
@group(0) @binding(0) var<uniform> S: SkyU;

struct VOut { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };

@vertex
fn vs_sky(@builtin(vertex_index) i: u32) -> VOut {
  var q = array<vec2<f32>, 3>(vec2<f32>(-1.0, -3.0), vec2<f32>(-1.0, 1.0), vec2<f32>(3.0, 1.0));
  var o: VOut;
  o.pos = vec4<f32>(q[i], 0.0, 1.0);
  o.uv = vec2<f32>(q[i].x * 0.5 + 0.5, 1.0 - (q[i].y * 0.5 + 0.5));
  return o;
}

// The engine's sky is the page background: a CSS linear-gradient over a
// transparent canvas. Reproduce it in sRGB, as CSS interpolates it.
@fragment
fn fs_sky(i: VOut) -> @location(0) vec4<f32> {
  let t = i.uv.y;
  var c = S.c0.rgb;
  if (t <= S.p.x) {
    c = S.c0.rgb;
  } else if (t <= S.p.y) {
    c = mix(S.c0.rgb, S.c1.rgb, (t - S.p.x) / max(S.p.y - S.p.x, 1e-5));
  } else if (t <= S.p.z) {
    c = mix(S.c1.rgb, S.c2.rgb, (t - S.p.y) / max(S.p.z - S.p.y, 1e-5));
  } else if (t <= S.p.w) {
    c = mix(S.c2.rgb, S.c3.rgb, (t - S.p.z) / max(S.p.w - S.p.z, 1e-5));
  } else {
    c = S.c3.rgb;
  }
  return vec4<f32>(c, 1.0);
}
"#;

// ---------------------------------------------------------------- png out

fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for i in 0..256u32 {
        let mut c = i;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB88320 ^ (c >> 1) } else { c >> 1 };
        }
        table[i as usize] = c;
    }
    let mut crc = 0xFFFFFFFFu32;
    for &b in data {
        crc = table[((crc ^ b as u32) & 0xff) as usize] ^ (crc >> 8);
    }
    crc ^ 0xFFFFFFFF
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let mut body = Vec::with_capacity(kind.len() + data.len());
    body.extend_from_slice(kind);
    body.extend_from_slice(data);
    out.extend_from_slice(&body);
    out.extend_from_slice(&crc32(&body).to_be_bytes());
}

/// PNG, RGB8, deflate "stored" blocks: no compression, valid and dependency-free.
fn write_png(path: &str, rgb: &[u8], w: u32, h: u32) -> std::io::Result<()> {
    // One filter byte (None) per row, then a real zlib stream. Storing the rows uncompressed
    // cost a flat 13-14 ms and produced 2.7 MB files; this is the same pixels, compressed.
    let mut raw = Vec::with_capacity((w * 3 + 1) as usize * h as usize);
    for y in 0..h {
        raw.push(0);
        let start = (y * w * 3) as usize;
        raw.extend_from_slice(&rgb[start..start + (w * 3) as usize]);
    }
    let z = {
        use std::io::Write;
        // Level 3, not 6: the deflate is the whole cost of writing a frame (measured 122 ms at level 6,
        // 32 ms at level 3, 12 ms at level 1 on the board film at 720x1280, with 627 KB, 659 KB and
        // 1.02 MB files). Level 3 buys 90 ms a frame for 5% more bytes; level 1 doubles the bytes for
        // another 20 ms that the frame can spend better elsewhere. The FILE bytes change, the PIXELS
        // do not - which is why this one is proved by decoding both and comparing pixels, not md5s.
        let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(3));
        e.write_all(&raw)?;
        e.finish()?
    };
    let mut out = Vec::new();
    out.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        let mut crc = Crc::new();
        crc.update(kind);
        crc.update(data);
        out.extend_from_slice(&crc.finish().to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    std::fs::write(path, out)
}

struct Crc(u32);
impl Crc {
    fn new() -> Crc { Crc(0xffff_ffff) }
    fn update(&mut self, data: &[u8]) {
        for &b in data {
            let mut c = (self.0 ^ b as u32) & 0xff;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
            }
            self.0 = c ^ (self.0 >> 8);
        }
    }
    fn finish(&self) -> u32 { self.0 ^ 0xffff_ffff }
}

// ---------------------------------------------------------------- render

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // STYLES AS DATA: a style named by a data file (--style-file, --styles-dir, or CUTE3D_STYLE_FILE /
    // CUTE3D_STYLES_DIR) is loaded before anything looks a style up, so the plate, the styleset dispatch
    // and the lens all see the same set. A bad file stops the run here rather than drawing something else.
    if let Err(e) = style_data::bootstrap(&args) {
        eprintln!("style file: {e}");
        std::process::exit(2);
    }
    // film checks (tools/film_checks.py): dispatch before anything else touches a render
    if args.first().map(|a| a.as_str()) == Some("make-prop") {
        #[cfg(feature = "csg-props")]
        std::process::exit(props_csg::run(&args[1..]));
        #[cfg(not(feature = "csg-props"))]
        { eprintln!("make-prop needs: cargo build --release --features csg-props"); std::process::exit(2); }
    }
    if args.first().map(|a| a.as_str()) == Some("openfx-slash") {
        std::process::exit(openfx::run(&args[1..]));
    }
    if args.first().map(|a| a.as_str()) == Some("filmcheck") {
        std::process::exit(filmcheck::run(&args[1..]));
    }
    // physics-bake: the solver runs in the bake and never in a render (PHYSICS.md)
    if args.first().map(|a| a.as_str()) == Some("physics-bake") {
        #[cfg(feature = "physics")]
        std::process::exit(phys_bake::run(&args[1..]));
        #[cfg(not(feature = "physics"))]
        { eprintln!("physics-bake needs: cargo build --release --features physics"); std::process::exit(2); }
    }
    let out = args.first().cloned().unwrap_or_else(|| "frame.png".to_string());
    if args.iter().any(|a| a == "--texprove") {
        let rgb = texpass::prove(W as usize, H as usize);
        let path = args.first().cloned().unwrap_or_else(|| "tex.png".to_string());
        write_png(&path, &rgb, W, H).expect("write tex proof");
        println!("TEXPROVE {path}");
        return;
    }
    // TEMPORARY until the generated registration lands (merge.sh builds KITS/STYLES from build.rs):
    // one generic arm, no per-kit dispatch, so a kit can be rendered and measured from here today.
    if let Some(k) = args.iter().position(|a| a == "--kit") {
        std::process::exit(run_kit(&args)); // the generated table owns --kit now; the arm below is dead
        let name = args.get(k + 1).cloned().unwrap_or_default();
        let (w, h) = args.iter().position(|a| a == "--size")
            .and_then(|i| args.get(i + 1))
            .and_then(|v| v.split_once('x'))
            .map(|(a, b)| (a.parse::<usize>().unwrap_or(W as usize), b.parse::<usize>().unwrap_or(H as usize)))
            .unwrap_or((W as usize, H as usize));
        let t: f32 = args.iter().position(|a| a == "--t").and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or(0.5);
        let probe = args.iter().any(|a| a == "--probe");
        if args.iter().any(|a| a == "--list-kits") { }
        let rgb = match name.as_str() {
            "paintedoil" => kit_paintedoil::plate(w, h, t, probe),
            other => panic!("no kit {other} in this tree yet"),
        };
        write_png(&out, &rgb, w as u32, h as u32).expect("write plate");
        println!("PLATE {name} {w}x{h} t={t} probe={probe}");
        return;
    }
    if args.iter().any(|a| a == "--list-kits") {
        std::process::exit(list_kits());
        return;
    }
    // local repro for the thin-sliver coverage check; not for the archive
    if args.iter().any(|a| a == "--sliverprove") {
        // the dry-media agent's minimal reproduction, geometry exactly as its file has it:
        // 24 quads 1.5 px wide at 45 degrees, half-width 0.75, alpha 0.6, white on black, 480x240
        let (w, h) = (480usize, 240usize);
        let mode = args.get(args.iter().position(|a| a == "--sliverprove").unwrap() + 1).cloned().unwrap_or_default();
        let mut c = canvas::Canvas::new(w, h);
        c.clear([0.0, 0.0, 0.0, 1.0]);
        if mode == "rect" {
            // a 1.5 x 100 axis-aligned bar: area 150, so the expected ink is 150 x 0.6
            let p = canvas::Path::rect(100.0, 60.0, 1.5, 100.0);
            c.fill(&p, &canvas::Paint::solid([1.0, 1.0, 1.0, 0.6]));
            let mut rgb = vec![0u8; w * h * 3];
            c.compose_into(&mut rgb);
            write_png(&out, &rgb, w as u32, h as u32).expect("sliver png");
            println!("SLIVER rect {out}");
            return;
        }
        let quads: usize = if mode == "one" { 1 } else { 24 };
        for i in 0..quads {
            let x = 10.0 + i as f32 * 19.0;
            let y = 20.0 + (i % 3) as f32 * 30.0;
            let (bx, by) = (x + 100.0, y + 100.0);
            let (dx, dy) = (bx - x, by - y);
            let l = (dx * dx + dy * dy).sqrt();
            let (nx, ny) = (-dy / l * 0.75, dx / l * 0.75);
            let mut p = canvas::Path::new();
            p.move_to(x + nx, y + ny);
            p.line_to(bx + nx, by + ny);
            p.line_to(bx - nx, by - ny);
            p.line_to(x - nx, y - ny);
            p.close();
            c.fill(&p, &canvas::Paint::solid([1.0, 1.0, 1.0, 0.6]));
        }
        let mut rgb = vec![0u8; w * h * 3];
        c.compose_into(&mut rgb);
        write_png(&out, &rgb, w as u32, h as u32).expect("sliver png");
        println!("SLIVER {out}");
        return;
    }
    #[path = "style_board.rs"]
    mod style_board;
    if args.iter().any(|a| a == "--boardprove") {
        return style_board::run(&args, 1080, 1920);
    }
    if args.iter().any(|a| a == "--stickerprove") {
        crate::style_sticker::prove(&args, 1080, 1920);
        return;
    }
    if args.iter().any(|a| a == "--blendprove") {
        let rgb = canvas::blendprove(540, 540);
        let path = args.first().cloned().unwrap_or_else(|| "blend.png".to_string());
        write_png(&path, &rgb, 540, 540).expect("write blend proof");
        println!("BLEND {path}");
        return;
    }
    if args.iter().any(|a| a == "--radprove") {
        // the gradient grid in harness/radial/plate.html, drawn through the 2D layer for a diff
        let rgb = canvas::radprove(1350, 1080);
        let path = args.first().cloned().unwrap_or_else(|| "radial.png".to_string());
        write_png(&path, &rgb, 1350, 1080).expect("write radial proof");
        println!("RADIAL {path}");
        return;
    }
    if args.iter().any(|a| a == "--canvas-prove") {
        // one frame drawn only through the 2D layer, so a layer regression shows up as a picture
        let rgb = canvas::prove(W as usize, H as usize);
        let path = args.first().cloned().unwrap_or_else(|| "canvas.png".to_string());
        write_png(&path, &rgb, W, H).expect("write canvas proof");
        println!("CANVAS {path}");
        return;
    }
    if args.iter().any(|a| a == "--selftest") {
        selftest();
        return;
    }
    lap("args");
    // authoring subcommands (ink2fountain, director) dispatch before any rendering
    if let Some(code) = authoring::dispatch(&args) {
        std::process::exit(code);
    }
    if let Some(code) = verify::dispatch(&args) {
        std::process::exit(code);
    }
    if let Some(code) = ledger::dispatch(&args) {
        std::process::exit(code);
    }
    if let Some(code) = captions::dispatch(&args) {
        std::process::exit(code);
    }
    if let Some(code) = cues::dispatch(&args) {
        std::process::exit(code);
    }
    if let Some(code) = soundcheck::dispatch(&args) {
        std::process::exit(code);
    }
    if let Some(code) = sidecar::dispatch(&args) {
        std::process::exit(code);
    }
    if let Some(code) = lock::dispatch(&args) {
        std::process::exit(code);
    }
    if let Some(code) = cut::dispatch(&args) {
        std::process::exit(code);
    }
    if let Some(code) = mix::dispatch(&args) {
        std::process::exit(code);
    }
    let paper = std::env::var("CUTE3D_PAPER").is_ok();
    let blocky = std::env::var("CUTE3D_BLOCKY").is_ok();
    lap("start");
    // A frame size on the command line beats the film's own `size` line: it is set first, and the
    // loader's OnceLock set then fails quietly, which is the precedence asked for.
    if let Some(k) = args.iter().position(|a| a == "--size") {
        if let Some((a, b)) = args.get(k + 1).and_then(|v| v.split_once('x')) {
            if let (Ok(w), Ok(h)) = (a.parse::<u32>(), b.parse::<u32>()) {
                if w > 0 && h > 0 { let _ = FILM_SIZE.set((w, h)); }
            }
        }
    }
    // Film mode: one plan line per caption span, so a shot's camera move runs under its lines.
    // Parsed BEFORE the scene is built: a described film can place its actor, and the scene
    // builder needs that placement while it is constructing the character.
    let film: Option<Vec<FilmShot>> = args
        .iter()
        .position(|a| a == "--film")
        .and_then(|k| args.get(k + 1))
        .map(|path| load_film(path))
        .or_else(|| {
            args.iter()
                .position(|a| a == "--script")
                .and_then(|k| args.get(k + 1))
                .map(|path| load_script(path))
        });
    if args.iter().any(|a| a == "--planprobe") {
        // what each span of the film asks a style to run, so a style's own proof can check it
        match FILM_PLANS.get() {
            Some(v) => for (a, b, p, n) in v { println!("PLAN {a}..{b} {p} {n}"); },
            None => println!("PLAN none"),
        }
        return;
    }
    if let Some(f) = &film {
        // board: a film whose shots name `scene board` is drawn by the board pass, in one command,
        // with nothing read from the environment
        eprintln!("FILM {} spans, {} frames", f.len(), f.last().map(|x| x.end).unwrap_or(0));
        // A film that cuts between stages is rendered one stage at a time: each pass builds that
        // stage once and writes only the frames whose shot names it. Same binary, same frame
        // numbering, so the passes fill in one sequence between them.
        // one pass per distinct shot state (stage + cast + props); a film that never changes any
        // of them is still a single pass, which is what every existing file is.
        let mut order: Vec<(String, String)> = Vec::new();
        for sh in f {
            if !order.iter().any(|(k, _)| *k == sh.key) { order.push((sh.key.clone(), sh.scene.clone())); }
        }
        if order.len() > 1 && std::env::var("CUTE3D_ONLY_KEY").is_err() {
            let exe = std::env::current_exe().expect("current exe");
            for (k, (_, sc)) in order.iter().enumerate() {
                eprintln!("PASS {k} scene {sc}");
                let st = std::process::Command::new(&exe)
                    .args(std::env::args().skip(1))
                    .env("CUTE3D_ONLY_KEY", k.to_string())
                    .env("CUTE3D_ONLY_SCENE", sc)
                    .status()
                    .expect("state pass");
                if !st.success() { panic!("state pass {k} failed: {st}"); }
            }
            // a cross-fade frame was rendered by two passes as raw pixels; blend them here, where
            // both exist, so the passes themselves stay single-stage
            let stem = out.strip_suffix(".png").unwrap_or(&out).to_string();
            let last = f.last().map(|x| x.end).unwrap_or(0);
            for frame in 0..last {
                let contrib = frame_contributors(f, frame);
                let mut distinct: Vec<String> = Vec::new();
                for (i, _) in &contrib { if !distinct.contains(&f[*i].key) { distinct.push(f[*i].key.clone()); } }
                if distinct.len() < 2 { continue; }
                // the blend runs at the film's own size, not the compile-time 720x1280: a cross-fade
                // between two scenes in a 1080x1920 film wrote raw pixels of a different length and
                // the length check below dropped the frame, so the film lost every blended frame.
                let (bw, bh) = frame_size();
                let mut acc = vec![0f32; (bw * bh * 3) as usize];
                let mut got = false;
                // the file a pass wrote is named by its index in the film's own key order, not by
                // its position in this frame's contributor list (which flips at a boundary)
                let mut all_keys: Vec<String> = Vec::new();
                for sh in f { if !all_keys.contains(&sh.key) { all_keys.push(sh.key.clone()); } }
                for (i, w) in &contrib {
                    let k = all_keys.iter().position(|x| *x == f[*i].key).unwrap_or(0);
                    let path = format!("{stem}_x{frame:04}_k{k}.raw");
                    if let Ok(bytes) = std::fs::read(&path) {
                        if bytes.len() == acc.len() {
                            for (a, b) in acc.iter_mut().zip(bytes.iter()) { *a += *b as f32 * w; }
                            got = true;
                        }
                        let _ = std::fs::remove_file(&path);
                    }
                }
                if got {
                    let rgb: Vec<u8> = acc.iter().map(|v| v.clamp(0.0, 255.0).round() as u8).collect();
                    write_png(&format!("{stem}_{frame:04}.png"), &rgb, bw, bh).expect("blend png");
                }
            }
            return;
        }
    }
    // cutaway: a 2D scene drawn entirely on the canvas layer (src/style_cutaway.rs). It runs when the
    // switch asks for it, and it takes over the pass of a .film whose shots name `scene cutaway`; a
    // film that never names it and a run that never sets the switch take exactly the old path.
    // the frame this run draws: the film's `size` line, or --size, or W x H. Shadowing the
    // constants here is what keeps the drawing code, the readback, the overlay and the PNG write
    // all at one size, without a parameter through every function.
    let (fw, fh) = frame_size();
    let sid0 = args.iter().position(|a| a == "--style").and_then(|k| args.get(k + 1)).map(|v| v.as_str());
    let ctx0 = StyleCtx { args: &args, w: fw as usize, h: fh as usize, shots: &[], plan: None, style_id: sid0 };
    if let Some(code) = style_dispatch(&ctx0, false) { std::process::exit(code); }
    if let Some(f) = &film {
        let ctxf = StyleCtx { args: &args, w: fw as usize, h: fh as usize, shots: f, plan: None, style_id: None };
        if let Some(code) = style_dispatch(&ctxf, true) { std::process::exit(code); }
    }
    // A film file's own `scene` line wins over the env switches, so a file says where it plays.
    let film_scene = FILM_SCENE.get().map(|s| s.as_str());
    // the textures stage is lit with the blocky globals (the reference frames were rendered that
    // way), so naming it in the file carries that too
    let blocky = blocky || film_scene == Some("blocky") || film_scene == Some("textures");
    let paper = paper || film_scene == Some("paper");
    let scene = if film_scene == Some("textures") || (film_scene.is_none() && textures::enabled()) {
        textures::scene()
    } else if film_scene == Some("props") || (film_scene.is_none() && props::enabled()) {
        props::scene()
    } else if blocky {
        blocky_scene()
    } else if paper {
        paper_scene()
    } else {
        test_scene()
    };

    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default()))
        .expect("no adapter");
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default(), None))
        .expect("no device");

    let msaa = msaa_count();
    let color_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("color"),
        size: wgpu::Extent3d { width: fw, height: fh, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: msaa,
        dimension: wgpu::TextureDimension::D2,
        // horrorPost needs radiance above 1.0: an RGBA8 target clips the highlights before
        // the bright pass ever sees them, which is why the bloom had nothing to work with.
        format: if std::env::var("CUTE3D_POST").is_ok() { wgpu::TextureFormat::Rgba16Float } else { wgpu::TextureFormat::Rgba8Unorm },
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let color_view = color_tex.create_view(&wgpu::TextureViewDescriptor::default());
    // single-sample resolve target: MSAA colour resolves here, readback copies from here
    let resolve_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("resolve"),
        size: wgpu::Extent3d { width: fw, height: fh, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: if std::env::var("CUTE3D_POST").is_ok() { wgpu::TextureFormat::Rgba16Float } else { wgpu::TextureFormat::Rgba8Unorm },
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let resolve_view = resolve_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let depth_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("depth"),
        size: wgpu::Extent3d { width: fw, height: fh, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: msaa,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());
    const SHADOW: u32 = 2048;
    let shadow_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shadow"),
        size: wgpu::Extent3d { width: SHADOW, height: SHADOW, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let shadow_view = shadow_tex.create_view(&wgpu::TextureViewDescriptor::default());

    // meshes, one draw range per primitive kind, instanced by object
    let mut verts: Vec<Vtx> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut draws: Vec<(u32, u32, usize)> = Vec::new(); // first_index, count, node index
    for node in &scene.nodes {
        let (mut v, mut i, base) = (Vec::new(), Vec::new(), verts.len() as u32);
        match node.prim {
            Prim::Sphere => {
                let th = if node.params[1] > 0.0 { node.params[1] } else { PI };
                let (vv, ii) = sphere_mesh(node.params[0], 24, 18, th);
                v = vv; i = ii;
            }
            Prim::Box => {
                let (vv, ii) = box_mesh(node.params[0], node.params[1], node.params[2]);
                v = vv; i = ii;
            }
            Prim::Capsule => {
                let (vv, ii) = capsule_mesh(node.params[0], node.params[1], 6, 18);
                v = vv; i = ii;
            }
            Prim::Cone => {
                let (vv, ii) = cone_mesh(node.params[0], node.params[1], if node.params[2] > 0.0 { node.params[2] as u32 } else { 28 });
                v = vv; i = ii;
            }
            Prim::Torus => {
                let arc = if node.params[2] > 0.0 { node.params[2] } else { 2.0 * PI };
                let (vv, ii) = torus_mesh(node.params[0], node.params[1], 36, 10, arc);
                v = vv; i = ii;
            }
            Prim::RBox => {
                let (vv, ii) = rbox_mesh(node.params[0], node.params[1], node.params[2], node.params[3]);
                v = vv; i = ii;
            }
            Prim::Cyl => {
                let (vv, ii) = cyl_mesh(node.params[0], node.params[1], node.params[2], node.params[3] as u32);
                v = vv; i = ii;
            }
            Prim::Lathe => {
                let (vv, ii) = lathe_mesh(PAPER_TORSO, 32);
                v = vv; i = ii;
            }
            Prim::Circle => {
                let (vv, ii) = circle_mesh_arc(node.params[0], 48, node.params[1], if node.params[2] > 0.0 { node.params[2] } else { 2.0 * PI });
                v = vv; i = ii;
            }
        }
        orient(&v, &mut i);
        let first = indices.len() as u32;
        indices.extend(i.iter().map(|x| x + base));
        draws.push((first, i.len() as u32, draws.len()));
        verts.extend(v);
    }

    let vbuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("verts"),
        contents: bytemuck::cast_slice(&verts),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let ibuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("idx"),
        contents: bytemuck::cast_slice(&indices),
        usage: wgpu::BufferUsages::INDEX,
    });

    // camera + lights
    let view = Mat4::from_rotation_z(scene.roll) * Mat4::look_at_rh(scene.cam_pos, scene.cam_look, Vec3::Y);
    let proj = Mat4::perspective_rh(scene.fov_deg.to_radians(), fw as f32 / fh as f32, 0.1, 120.0);
    let view_proj = proj * view;
    let sun_dir = if blocky { Vec3::new(3.0, 8.0, 9.0).normalize() } else if paper { Vec3::new(-4.0, 10.0, 7.0).normalize() } else { Vec3::new(5.0, 9.0, 7.0).normalize() };
    let light_view = Mat4::look_at_rh(sun_dir * 20.0, Vec3::ZERO, Vec3::Y);
    // glam's orthographic_rh leaves z in [-1,1] (GL convention); wgpu's depth range is [0,1].
    // Without the remap the shadow map stores a different z scale from the one the shader
    // compares against, so everything inside the light footprint reads as shadowed.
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
    let light_proj = zremap * raw_proj;
    let light_vp = light_proj * light_view;
    let globals = Globals {
        view_proj: view_proj.to_cols_array_2d(),
        light_view_proj: light_vp.to_cols_array_2d(),
        cam_pos: [scene.cam_pos.x, scene.cam_pos.y, scene.cam_pos.z, 1.0],
        sun_dir: [-sun_dir.x, -sun_dir.y, -sun_dir.z, 0.0],
        // three builds every light colour through Color, which linearises a hex before it
        // reaches the shader. Writing the raw sRGB values here made every ambient and light
        // term ~1.2x too bright, worst on channels furthest from white.
        sun_col: if blocky { [1.0, 0.745, 0.437, 1.9] } else if paper { [1.0, 0.906, 0.717, 0.85] } else { [1.0, 0.888, 0.687, 2.4] },
        fill_dir: [6.0, -3.0, -5.0, 0.0],
        fill_col: if blocky { [1.0, 1.0, 1.0, 0.75] } else if paper { [0.0, 0.0, 0.0, 0.0] } else { [1.0, 0.694, 0.789, 0.55] },
        sky: if blocky { [1.0, 0.921, 0.812, 1.9] } else if paper { [2.45, 2.45, 2.45, 0.0] } else { [0.687, 0.897, 1.0, 0.0] },
        ground: if blocky { [0.694, 0.474, 0.318, 0.0] } else { [1.0, 0.767, 0.523, 0.0] },
        exposure: if blocky { 1.08 } else if paper { 1.0 } else { 1.12 },
        mode: if blocky { 2.0 } else if paper { 1.0 } else { 0.0 },
        _gap: [0.0; 2],
        pad: [if std::env::var("CUTE3D_ALBEDO_TEST").is_ok() { 1.0 } else { 0.0 }, if std::env::var("CUTE3D_RAW").is_ok() { 1.0 } else { 0.0 }, if std::env::var("CUTE3D_NOSHADOW").is_ok() { 1.0 } else { 0.0 }, if std::env::var("CUTE3D_POST").is_ok() { 1.0 } else { 0.0 }],
    };
    let gbuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("globals"),
        contents: bytemuck::bytes_of(&globals),
        // COPY_DST so film mode can move the camera between frames: a shot is not a static
        // camera, and every frame of a shot has its own progress through the move.
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });

    let obj_uniforms: Vec<ObjU> = scene
        .nodes
        .iter()
        .map(|n| {
            let m = n.xf.matrix();
            let nm = Mat3::from_mat4(m).inverse().transpose();
            let c = srgb_to_linear(n.color);
            ObjU {
                model: m.to_cols_array_2d(),
                normal_mat: Mat4::from_mat3(nm).to_cols_array_2d(),
                albedo: [c.x, c.y, c.z, 1.0],
                rough: n.rough,
                _pad: [0.0; 7],
            }
        })
        .collect();
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("cute3d"),
        source: wgpu::ShaderSource::Wgsl(if std::env::var("CUTE3D_MIN_SHADER").is_ok() { WGSL_MIN } else { WGSL }.into()),
    });
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("shadow-smp"),
        compare: Some(wgpu::CompareFunction::LessEqual),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("globals"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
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
    let globals_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("globals-bg"),
        layout: &globals_layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: gbuf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&shadow_view) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
        ],
    });

    // the shadow pass renders into the shadow map, so it must not also bind it
    let uniform_only = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("globals-uniform-only"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let globals_bg_u = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("globals-bg-uniform"),
        layout: &uniform_only,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: gbuf.as_entire_binding() }],
    });

    // one object layout, reused for every object
    let obj_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("obj"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    // GLB props (extras.js kenneyProp): own vertex buffers, the renderer's pipeline
    // the stage a film names decides which renderer is built, the same way it decides the scene
    let want_props = film_scene == Some("props") || (film_scene.is_none() && props::enabled());
    let want_tex = film_scene == Some("textures") || (film_scene.is_none() && textures::enabled());
    let mut props = if want_props { Some(props::Props::load(&device, &queue, &globals_layout, &obj_layout)) } else { None };
    let tex = if want_tex { Some(textures::Textures::load(&device, &queue, &globals_layout, &obj_layout)) } else { None };
    let mut obj_bgs = Vec::new();
    let mut obj_bufs: Vec<wgpu::Buffer> = Vec::new();
    for u in &obj_uniforms {
        let b = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("obj"),
            contents: bytemuck::bytes_of(u),
            // COPY_DST so an actor can move inside a shot: its nodes are re-written per frame
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        obj_bufs.push(b.clone());
        obj_bgs.push(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("objbg"),
            layout: &obj_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: b.as_entire_binding() }],
        }));
    }
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("pipe"),
        bind_group_layouts: &[&globals_layout, &obj_layout],
        push_constant_ranges: &[],
    });
    let sky_pipe: wgpu::RenderPipeline;
    let color_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("color-pipe"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs"),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vtx>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &[
                    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
                ],
            }],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs"),
            targets: &[Some(wgpu::ColorTargetState {
                format: if std::env::var("CUTE3D_POST").is_ok() { wgpu::TextureFormat::Rgba16Float } else { wgpu::TextureFormat::Rgba8Unorm },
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
        multisample: wgpu::MultisampleState { count: msaa, mask: !0, alpha_to_coverage_enabled: false },
        multiview: None,
        cache: None,
    });
    let shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("shadow-layout"),
        bind_group_layouts: &[&uniform_only, &obj_layout],
        push_constant_ranges: &[],
    });
    // One shadow pipeline, parameterised by its depth bias. The engine's own styles keep
    // the raster bias they were tuned with; GLB props take three's setting, which is no
    // raster bias at all, because a raster bias peter-pans small geometry such as the
    // character's eye sockets out of its own shadow.
    let make_shadow_pipe = |bias: wgpu::DepthBiasState| device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("shadow-pipe"),
        layout: Some(&shadow_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_shadow"),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vtx>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &[
                    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                    wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 12, shader_location: 1 },
                ],
            }],
            compilation_options: Default::default(),
        },
        fragment: None,
        primitive: wgpu::PrimitiveState { cull_mode: Some(wgpu::Face::Back), front_face: wgpu::FrontFace::Ccw, ..Default::default() },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: Default::default(),
            bias,
        }),
        multisample: Default::default(),
        multiview: None,
        cache: None,
    });

    let shadow_pipe = make_shadow_pipe(wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 });
    let shadow_pipe_props = make_shadow_pipe(wgpu::DepthBiasState::default());

    let mut enc_shadow = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("enc") });
    {
        let mut pass = enc_shadow.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("shadow"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &shadow_view,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        pass.set_pipeline(&shadow_pipe);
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
        if let Some(p) = &props {
            p.draw_shadow(&mut pass, &shadow_pipe_props, &globals_bg_u);
        }
        if let Some(t) = &tex {
            t.draw_shadow(&mut pass, &shadow_pipe, &globals_bg_u);
        }
    }
    queue.submit(Some(enc_shadow.finish()));
    // Sequence mode: the shadow map is rendered once above, because geometry and lights do not
    // move between frames of a static shot. Every frame after the first reuses it.
    let frames: usize = args
        .iter()
        .position(|a| a == "--frames")
        .and_then(|k| args.get(k + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(1);
    // --start N renders from film frame N and writes files named by the ABSOLUTE frame. Without it
    // every chunk began at 0 and overwrote the previous chunk's head, so a film rendered in pieces
    // was silently the first chunk repeated, with no tail and no error.
    let start: usize = args
        .iter()
        .position(|a| a == "--start")
        .and_then(|k| args.get(k + 1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let seq_start = std::time::Instant::now();
    lap("shadow-pass");
    let sky_bg = {
        #[repr(C)]
        #[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
        struct SkyU { c0: [f32; 4], c1: [f32; 4], c2: [f32; 4], c3: [f32; 4], p: [f32; 4] }
        // The sky pass writes the page's CSS colours straight out; with the post chain the
        // target holds linear radiance, so the same colours have to be linearised here.
        let post_sky = std::env::var("CUTE3D_POST").is_ok();
        let hex = move |v: u32| {
            let f = |c: u32| {
                let s = (c & 255) as f32 / 255.0;
                if !post_sky { return s; }
                if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
            };
            [f(v >> 16), f(v >> 8), f(v), 1.0]
        };
        // SKY.day from the engine: #aee7ff 0%, #cdeffd 34%, #fff3d6 62%, #dff6ff 100%
        let u = if blocky {
            SkyU { c0: hex(0xaee7ff), c1: hex(0xcdeffd), c2: hex(0xfff3d6), c3: hex(0xdff6ff), p: [0.0, 0.34, 0.62, 1.0] }
        } else if paper {
            SkyU { c0: hex(0x80a892), c1: hex(0x80a892), c2: hex(0x80a892), c3: hex(0x80a892), p: [0.0, 0.34, 0.62, 1.0] }
        } else {
            SkyU { c0: hex(0xaee7ff), c1: hex(0xcdeffd), c2: hex(0xfff3d6), c3: hex(0xdff6ff), p: [0.0, 0.34, 0.62, 1.0] }
        };
        let buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("sky"),
            contents: bytemuck::bytes_of(&u),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("sky-layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let sky_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sky"),
            source: wgpu::ShaderSource::Wgsl(WGSL_SKY.into()),
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sky-pipe-layout"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        sky_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sky-pipe"),
            layout: Some(&pl),
            vertex: wgpu::VertexState { module: &sky_module, entry_point: Some("vs_sky"), buffers: &[], compilation_options: Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &sky_module,
                entry_point: Some("fs_sky"),
                targets: &[Some(wgpu::ColorTargetState { format: if std::env::var("CUTE3D_POST").is_ok() { wgpu::TextureFormat::Rgba16Float } else { wgpu::TextureFormat::Rgba8Unorm }, blend: None, write_mask: wgpu::ColorWrites::ALL })],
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
            multisample: wgpu::MultisampleState { count: msaa, mask: !0, alpha_to_coverage_enabled: false },
            multiview: None,
            cache: None,
        });
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("sky-bg"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: buf.as_entire_binding() }],
        })
    };
    // the frame rules, in film mode: every composed frame is checked, and a violation fails the
    // pass. A single still is not a film, and a raw cross-fade buffer is one stage of a frame, so
    // neither is checked here.
    let film_mode = frames > 1;
    let mut gate = crate::frame_gate::Gate::new("3d");
    let only_scene = std::env::var("CUTE3D_ONLY_SCENE").ok();
    let only_key = std::env::var("CUTE3D_ONLY_KEY").ok();
    for frame in start..start + frames {
        // a prop with a window is only drawn inside it, so it can appear or go during a shot
        if let Some(pr) = props.as_mut() { pr.set_frame(frame); }
        let mut raw_path: Option<String> = None;
        if let (Some(_only), Some(f)) = (&only_scene, &film) {
            // this pass owns the frames its state contributes to, including the frames of a
            // cross-fade it shares with the neighbouring shot
            let k: usize = only_key.as_deref().and_then(|v| v.parse().ok()).unwrap_or(0);
            let mut keys: Vec<String> = Vec::new();
            for sh in f { if !keys.contains(&sh.key) { keys.push(sh.key.clone()); } }
            let mine = keys.get(k.min(keys.len().saturating_sub(1))).cloned().unwrap_or_default();
            let contrib = frame_contributors(f, frame);
            if !contrib.iter().any(|(i, _)| f[*i].key == mine) { continue; }
            // two stages on one frame: each pass writes raw pixels and the parent blends them
            let distinct: Vec<&String> = { let mut v: Vec<&String> = Vec::new(); for (i, _) in &contrib { if !v.contains(&&f[*i].key) { v.push(&f[*i].key); } } v };
            if distinct.len() > 1 {
                let stem = out.strip_suffix(".png").unwrap_or(&out).to_string();
                raw_path = Some(format!("{stem}_x{frame:04}_k{k}.raw"));
            }
        }
        if let Some(f) = &film {
            let sh = f.iter().find(|x| frame >= x.start && frame < x.end).or_else(|| f.last());
            if let Some(sh) = sh {
                let span = (sh.end - sh.start).max(1) as f32;
                let p = ((frame.saturating_sub(sh.start)) as f32 / span).clamp(0.0, 1.0);
                let pr = CAM_PRESETS[sh.preset.min(CAM_PRESETS.len() - 1)];
                // Framing is the shot's: the subject distance is exactly the number in the file and
                // stays that number for the whole shot, so a wide shot is wide and a close-up is
                // close. The lens pair does the push. The engine's presets carry lens and roll only
                // (extras.js:75-79), and the shot carries both, so the preset contributes the
                // camera height and nothing else here - it does not scale the distance.
                // (The old test path's 7.2 -> 5.6 at a look height of 1.4 cropped the head at
                // 720x1280, and its dist*0.80 was carried into every film shot.)
                let q = smoothstep(p);
                // The engine's presets carry no height (extras.js:75-79 is lens and roll only), and
                // its camera sits 1.15 above the look point, closing to 0.85. A preset-invented
                // height moved the horizon at the wide end, which is what the parity gap was.
                let (h0, h1) = sh.height.unwrap_or((1.15, 0.85));
                let height = lerp(h0, h1, q);
                // The engine's camMove lerps the *fov* (a[6] -> b[6]), not the lens in millimetres:
                // 38->58 mm lerped as millimetres is 47.2 mm, but lerped as degrees it is 29.9 deg
                // against 28.6, which is 4.5% narrower and is exactly the size error at the wide end.
                let lens = lerp(fov_from_lens(sh.lens_a), fov_from_lens(sh.lens_b), q);
                let dist = lerp(sh.dist, sh.dist_b, q);
                let (az, lx, lz) = match sh.cam {
                    Some((az, x0, z0, x1, z1)) => (az.to_radians(), lerp(x0, x1, q), lerp(z0, z1, q)),
                    None => (0.0, 0.0, 0.0),
                };
                let v = [
                    lx + dist * az.sin(),
                    sh.look_y + height,
                    lz + dist * az.cos(),
                    lx,
                    sh.look_y,
                    lz,
                    lens,
                ];
                let pos = Vec3::new(v[0], v[1], v[2]);
                let look = Vec3::new(v[3], v[4], v[5]);
                let view = Mat4::from_rotation_z(-sh.roll) /* roll is the shot's, never the preset's */
                    * Mat4::look_at_rh(pos, look, Vec3::Y);
                let proj = Mat4::perspective_rh(v[6].to_radians(), fw as f32 / fh as f32, 0.1, 120.0);
                let mut g = globals;
                g.view_proj = (proj * view).to_cols_array_2d();
                g.cam_pos = [pos.x, pos.y, pos.z, 1.0];
                queue.write_buffer(&gbuf, 0, bytemuck::bytes_of(&g));
                // an actor that walks inside a shot: its nodes are re-written with this frame's
                // offset, so the character moves while the scene around it stays put
                if !sh.moves.is_empty() || scene.walk_limbs.iter().any(|l| l.5 == 1) {
                    let p2 = ((frame.saturating_sub(sh.start)) as f32 / (sh.end - sh.start).max(1) as f32).clamp(0.0, 1.0);
                    let q2 = smoothstep(p2);
                    let t_walk = frame as f32 / 24.0;
                    let mut offs: Vec<(String, Vec3)> = Vec::new();
                    for (name, x0, z0, x1, z1) in &sh.moves {
                        let cast = FILM_ACTORS.get().and_then(|l| l.iter().find(|a| &a.name == name));
                        let (bx, bz) = cast.map(|a| (a.x, a.z)).unwrap_or((*x0, *z0));
                        let phase = name.bytes().map(|c| c as f32).sum::<f32>() * 0.37;
                        let bob = match cast.map(|a| a.pose) { Some(2) => (t_walk * 7.0 + phase).cos().abs() * 0.05, Some(3) => (t_walk * 10.0 + phase).cos().abs() * 0.09, _ => 0.0 };
                        let off = Vec3::new(lerp(*x0, *x1, q2) - bx, bob, lerp(*z0, *z1, q2) - bz);
                        offs.push((name.clone(), off));
                        if let Some((_, idxs)) = scene.actor_map.iter().find(|(n, _)| n == name) {
                            for k in idxs {
                                let base = &obj_uniforms[*k];
                                let m = Mat4::from_translation(off) * Mat4::from_cols_array_2d(&base.model);
                                let mut u = *base;
                                u.model = m.to_cols_array_2d();
                                queue.write_buffer(&obj_bufs[*k], 0, bytemuck::bytes_of(&u));
                            }
                        }
                    }
                    // stride: rotate each walking limb about its hip/shoulder pivot
                    for (name, idx, pivot, factor, phase, mode) in &scene.walk_limbs {
                        let cue = FILM_ACTORS.get().and_then(|l| l.iter().find(|a| &a.name == name));
                        let walking = cue.map(|a| a.pose == 2 || a.pose == 3).unwrap_or(false);
                        if !walking && *mode == 0 { continue; }
                        let off = offs.iter().find(|(n, _)| n == name).map(|(_, o)| *o).unwrap_or(Vec3::ZERO);
                        let yaw = cue.map(|a| a.yaw.to_radians()).unwrap_or(0.0);
                        let rot = if *mode == 1 {
                            let a = (t_walk * 9.0 + phase).sin() * 0.45;
                            Mat4::from_rotation_y(yaw) * Mat4::from_rotation_z(a) * Mat4::from_rotation_y(-yaw)
                        } else {
                            let rate = if cue.map(|a| a.pose) == Some(3) { 10.0 } else { 7.0 };
                            let amp = if cue.map(|a| a.pose) == Some(3) { 0.68 } else { 0.42 };
                            let a = (t_walk * rate + phase).sin() * amp * factor;
                            Mat4::from_rotation_y(yaw) * Mat4::from_rotation_x(a) * Mat4::from_rotation_y(-yaw)
                        };
                        let pw = *pivot + off;
                        let base = &obj_uniforms[*idx];
                        let m = Mat4::from_translation(pw)
                            * rot
                            * Mat4::from_translation(-pw)
                            * Mat4::from_translation(off)
                            * Mat4::from_cols_array_2d(&base.model);
                        let mut u = *base;
                        u.model = m.to_cols_array_2d();
                        queue.write_buffer(&obj_bufs[*idx], 0, bytemuck::bytes_of(&u));
                    }
                }
            }
        }
        let film_caption: Option<String> = film.as_ref().and_then(|f| {
            f.iter()
                .find(|x| frame >= x.start && frame < x.end)
                .or_else(|| f.last())
                .map(|x| x.caption.clone())
        });
        // film mode writes one file per frame; a single out.png would hold only the last frame
        let out: String = if film.is_some() {
            let stem = out.strip_suffix(".png").unwrap_or(&out).to_string();
            format!("{stem}_{frame:04}.png")
        } else {
            out.clone()
        };
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("enc") });
    {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("color"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &color_view,
                resolve_target: if msaa > 1 { Some(&resolve_view) } else { None },
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(if std::env::var("CUTE3D_POST").is_ok() {
                        // black with alpha 0: the pixels the CSS sky composites over
                        wgpu::Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }
                    } else {
                        wgpu::Color { r: 0.847, g: 0.953, b: 1.0, a: 1.0 }
                    }),
                    store: if msaa > 1 { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store },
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
        // Under post the engine has no sky to show: its sky is the CSS background on <body>, and
        // once the frame goes through EffectComposer the output is the render target's own contents,
        // so the sky region becomes the clear colour and only bloom and noise lift it (measured:
        // 0,0,0 with RenderPass alone, 30,27,21 with the full chain). Drawing the gradient here is
        // what left the port's post frames 64.81 away from the engine's.
        // Under post the sky is NOT drawn here: the target clears with alpha 0 and the page's CSS
        // gradient is composited over those pixels after the tone map (css_sky_row), which is what
        // the engine produces - its sky is the CSS background behind an alpha canvas. Drawing the
        // gradient pass as well would double it.
        if std::env::var("CUTE3D_POST").is_err() {
            pass.set_pipeline(&sky_pipe);
            pass.set_bind_group(0, &sky_bg, &[]);
            pass.draw(0..3, 0..1);
        }
        pass.set_pipeline(&color_pipe);
        pass.set_bind_group(0, &globals_bg, &[]);
        pass.set_vertex_buffer(0, vbuf.slice(..));
        pass.set_index_buffer(ibuf.slice(..), wgpu::IndexFormat::Uint32);
        for (first, count, k) in &draws {
            pass.set_bind_group(1, &obj_bgs[*k], &[]);
            pass.draw_indexed(*first..first + count, 0, 0..1);
        }
        if let Some(p) = &props {
            p.draw(&mut pass, &globals_bg);
        }
        if let Some(t) = &tex {
            t.draw(&mut pass, &globals_bg);
        }
    }
    lap("scene-pass");
    // read back
    let post = std::env::var("CUTE3D_POST").is_ok();
    let px_bytes = if post { 8 } else { 4 };
    let bpr = ((fw * px_bytes + 255) / 256) * 256;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: (bpr * fh) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: if msaa > 1 { &resolve_tex } else { &color_tex },
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &readback,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bpr), rows_per_image: Some(fh) },
        },
        wgpu::Extent3d { width: fw, height: fh, depth_or_array_layers: 1 },
    );
    queue.submit(Some(enc.finish()));
    readback.slice(..).map_async(wgpu::MapMode::Read, |_| {});
    device.poll(wgpu::Maintain::Wait);
    let data = readback.slice(..).get_mapped_range();
    let mut rgb = vec![0u8; (fw * fh * 3) as usize];
    let mut lin: Vec<f32> = Vec::new();
    let mut cov: Vec<f32> = Vec::new();
    if post {
        eprintln!("DBG len={} bpr={} expect={}", data.len(), bpr, bpr * fh);
        for (x, y) in [(60usize, 300usize), (300, 950), (360, 700)] {
            let s = y * bpr as usize + x * 8;
            let raw: Vec<u16> = (0..4).map(|c| u16::from_le_bytes([data[s + c * 2], data[s + c * 2 + 1]])).collect();
            eprintln!("DBG ({x},{y}) raw={:?} f32={:?}", raw, raw.iter().map(|&b| f16_to_f32(b)).collect::<Vec<_>>());
        }
        lin = vec![0.0f32; (fw * fh * 3) as usize];
        cov = vec![0.0f32; (fw * fh) as usize];
        for y in 0..fh as usize {
            for x in 0..fw as usize {
                let s = y * bpr as usize + x * 8;
                let d = (y * fw as usize + x) * 3;
                for c in 0..3 {
                    let bits = u16::from_le_bytes([data[s + c * 2], data[s + c * 2 + 1]]);
                    lin[d + c] = f16_to_f32(bits);
                }
                cov[y * fw as usize + x] = f16_to_f32(u16::from_le_bytes([data[s + 6], data[s + 7]]));
            }
        }
    } else {
        for y in 0..fh as usize {
            for x in 0..fw as usize {
                let s = y * bpr as usize + x * 4;
                let d = (y * fw as usize + x) * 3;
                rgb[d] = data[s];
                rgb[d + 1] = data[s + 1];
                rgb[d + 2] = data[s + 2];
            }
        }
    }
    drop(data);
    // The engine's sky is the page's CSS gradient behind an alpha canvas: the composer never
    // sees it, so it is composited here, after the tone map and in sRGB, not through the
    // effects. Pixels the scene covered keep the composed colour. This runs before the text
    // overlay because the engine's hook/caption are DOM text above the canvas, always on top.
    let mut bloom: Vec<f32> = Vec::new();
    if post {
        let t: f32 = std::env::var("CUTE3D_T").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        if std::env::var("CUTE3D_NOFX").is_err() {
            horror_post_f32(&mut lin, fw as usize, fh as usize, t, Some(&mut bloom));
        }
        // Already tone-mapped in the scene pass, as the engine's composer does; only the sRGB
        // encode is left here.
        for i in 0..(fw * fh) as usize {
            for k in 0..3 {
                rgb[i * 3 + k] = lin_to_srgb_u8(lin[i * 3 + k]);
            }
        }
        for y in 0..fh as usize {
            let sc = css_sky_row(y as f32 + 0.5, fh as f32, blocky, paper);
            for x in 0..fw as usize {
                let i = y * fw as usize + x;
                if cov[i] < 0.5 {
                    // Chrome composites the canvas as premultiplied, so the composer's output,
                    // which is still in the RGB of these uncovered pixels with alpha 0, is added
                    // on top of the page's gradient rather than hidden by it. The composer's last
                    // pass sRGB-encodes, so the added term is the ENCODED bloom, not the linear
                    // one: adding linear bytes left the sky 34 low at the top.
                    // The canvas RGB the composer leaves there has been through the vignette, so
                    // the added term is the vignetted, encoded bloom; the CSS under it is not.
                    let k = vignette_k(x as f32, y as f32, fw as f32, fh as f32);
                    for c in 0..3 {
                        let b = if bloom.is_empty() { 0 } else { lin_to_srgb_u8(bloom[i * 3 + c] * 0.85 * k) as u32 };
                        rgb[i * 3 + c] = (sc[c] as u32 + b).min(255) as u8;
                    }
                }
            }
        }
        eprintln!("POST bloom+vignette+noise at t={t}");
    }
    // text overlay: the engine draws hook/caption/tag as DOM text; the crate draws the same
    // strings, face and geometry into a premultiplied RGBA frame, composited here.
    // The overlay knows the rect it drew; the gate measures the caption against that rather than
    // guessing the pill's position from composited white pixels.
    let mut pill_rect: Option<cute3d_text::Rect> = None;
    let mut overlay_edge_ink = 0u32;
    let mut overlay_ink = 0u32;
    // Caption runs. A caption that repeats across consecutive shots is ONE held run: the text is
    // resolved per frame exactly as before (first shot whose span contains the frame), so a frame can
    // never carry two captions, and a run of identical text renders pixel-identically across its cuts
    // with no re-entry and no opacity dip. When the text DOES change between two shots the new caption
    // cross-fades in over n frames, n taken from the shorter of the two shots (n = len/6, clamped 1..4),
    // so a 0.3 s shot fades in one frame instead of smearing across the cut.
    // CUTE3D_CAPTION_SWAP=1 restores the old hard swap on the cut frame.
    // Caption runs. The caption is still resolved once per frame (first shot whose span contains the
    // frame), so a frame can never carry two captions. A caption that repeats across consecutive shots
    // is ONE held run and renders identically across its cuts: no re-entry, no opacity dip.
    // When the text DOES change between two shots it fades rather than snapping: the old caption fades
    // out over the last n frames of its shot and the new one fades in over the first n frames of the
    // next, n = shot length / 6 clamped to 1..4, so a 0.3 s shot gets a single frame and a long shot
    // gets at most 4. The two are never drawn in the same frame, which makes an unreadable overlap
    // impossible rather than merely unlikely.
    // CUTE3D_CAPTION_SWAP=1 restores the old hard swap on the cut frame.
    let cap_alpha: f32 = {
        let mut a = 1.0f32;
        if std::env::var("CUTE3D_CAPTION_SWAP").is_err() {
            if let Some(f) = &film {
                if let Some(i) = f.iter().position(|x| frame >= x.start && frame < x.end) {
                    let len = (f[i].end - f[i].start).max(1);
                    let n = (len / 6).clamp(1, 4);
                    let into = frame.saturating_sub(f[i].start);
                    if i > 0 && !f[i - 1].caption.eq_ignore_ascii_case(&f[i].caption) && into < n {
                        a = a.min((into + 1) as f32 / (n + 1) as f32);
                    }
                    if i + 1 < f.len() && !f[i + 1].caption.eq_ignore_ascii_case(&f[i].caption) {
                        let left = f[i].end.saturating_sub(frame + 1);
                        if left < n { a = a.min((left + 1) as f32 / (n + 1) as f32); }
                    }
                }
            }
        }
        a
    };
    let cap_passes: Vec<(Option<String>, f32)> = vec![(film_caption.clone(), cap_alpha)];
    for (cap_now, cap_w) in cap_passes.iter() {
    let cap_w = *cap_w;
    if cap_w <= 0.0 { continue; }
            let face = cute3d_text::Font::engine_default();
            // wordCaptions timing, evaluated at the frame's own t
            const WORDS: [(f32, &str, bool); 5] = [
                (0.0, "the", false), (0.25, "storm", true), (0.5, "came", false), (0.75, "early", true), (1.0, "today", false),
            ];
            let t_frame: f32 = std::env::var("CUTE3D_T").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
            let (wtext, wkey) = match word_at(&WORDS, t_frame) { Some(w) => w, None => ("", false) };
            let wscale = {
                let start = WORDS.iter().rev().find(|w| w.0 <= t_frame).map(|w| w.0).unwrap_or(0.0);
                let fit = 1.0f32.min(12.0 / (wtext.chars().count().max(1) as f32));
                (0.8 + 0.2 * ease_out_back(seg(t_frame, start, start + 0.12))) * fit
            };
            let words_now = (wtext, wkey, wscale);
            let hook_line2_white = std::env::var("CUTE3D_HOOK_LINE2").is_err(); // scene has no .line2 element
            let mut spec = cute3d_text::cute3d_spec(
                &face.font,
                fw as usize,
                fh as usize,
                // scene.js sets one line; the browser wraps it at #hook width 720px into these two
                &if paper || blocky || want_props || film.is_some() { vec![] } else { vec!["the storm came".to_string(), "early".to_string()] },
                // the engine's #caption element is always in the DOM, so a scene with no caption
                // still shows an empty pill
                if std::env::var("CUTE3D_WORDS").is_ok() {
                    Some(words_now.0)
                } else if let Some(c) = cap_now.as_deref() { Some(c) }
                else if paper || blocky || want_props { Some("") } else { Some("they walked on anyway") },
                Some("EverydayStory"),
                None, // this scene applies no hook transform

            );
            // The engine's caption, as the engine has it (index.html:25-31): font 31px weight 800,
            // line-height 1.25, a 632 px content box with 26 px side padding (so 684 wide), padding
            // 14 px top and bottom, anchored at bottom 54. The browser wraps at 632 and the pill grows
            // because its height is auto. The port froze the pill at its empty height (2*14 = 28) and
            // clipped the line, which is the port's bug, not the engine's: the engine never shrinks the
            // font and never clips. So the port wraps at 632 and sizes the pill from the line count.
            if let Some(cap) = cap_now.clone() {
                use cute3d_text::{Item, Pill, Rect};
                const PILL_X0: f32 = 18.0;
                const PILL_W: f32 = 684.0;
                const PAD_V: f32 = 14.0;
                const CONTENT_W: f32 = 632.0;
                const SIZE: f32 = 31.0;
                const LINE_H: f32 = SIZE * 1.25;
                let measure = |text: &str, size: f32| -> f32 {
                    let st = cute3d_text::layout::TextStyle {
                        size,
                        letter_spacing: 0.0,
                        line_height: 0.0,
                        align: cute3d_text::layout::Align::Center,
                    };
                    cute3d_text::layout::measure(&face.font, text, &st)
                };
                for it in spec.items.iter_mut() {
                    if let Item::Text(b) = it {
                        if b.text == cap {
                            b.style.size = SIZE;
                            b.x = 720.0 / 2.0 - CONTENT_W / 2.0;
                            b.w = CONTENT_W;
                            // the crate wraps at this width, the way the browser wraps at 632
                            b.wrap = Some(CONTENT_W);
                        }
                    }
                }
                // how many lines it makes: the crate's own wrapper at the engine's content width, which
                // is the same code the renderer uses. Counting ink rows over-counted - a line with a
                // descender reads as two runs - and drew a 4-line pill for a 2-line caption.
                let st = cute3d_text::layout::TextStyle {
                    size: SIZE,
                    letter_spacing: 0.0,
                    line_height: LINE_H,
                    align: cute3d_text::layout::Align::Center,
                };
                let wrapped = cute3d_text::layout::wrap(&face.font, &cap, &st, CONTENT_W);
                let lines = wrapped.len().max(1);
                for it in spec.items.iter_mut() {
                    if let Item::Text(b) = it {
                        if b.text == cap {
                            b.text = wrapped.join("\n");
                            b.wrap = None; // already wrapped here, at the engine's width
                        }
                    }
                }
                let n = lines as f32;
                let h = 2.0 * PAD_V + LINE_H * n;
                // The engine's box is bottom:54 with an auto height, so its edge sits at 1226.0 and the
                // browser fills its last row at 1225. Anchor the height at 1226 and draw to 1225.5: that
                // lands the top on the same row as the browser for both one and two lines.
                // DELIBERATE DEVIATION, the user's decision. The engine anchors the caption at
                // bottom:54, which puts the pill at y1121..1225 - inside the band YouTube Shorts
                // reserves for its own UI, since the 720x1280 safe zone ends at y1075.2, so the title
                // and buttons can cover it. Vertical renders lift the pill 150 px so its bottom edge
                // lands at 1075: same pill, same font, same wrap, y971..1075 for two lines. The
                // horizontal master keeps the engine's placement, because nothing overlays it.
                // CUTE3D_CAPTION_ENGINE=1 restores the engine placement here, for parity measurement.
                let vertical = true; // the port's frames are 720x1280
                // the file wins, then the film-wide line, then the environment, then the vertical default
                let engine_caption = film
                    .as_ref()
                    .and_then(|f| f.iter().find(|x| frame >= x.start && frame < x.end).or_else(|| f.last()))
                    .and_then(|sh| sh.caption_engine)
                    .or_else(|| FILM_CAPTION_ENGINE.get().copied())
                    .unwrap_or_else(|| if std::env::var("CUTE3D_CAPTION_ENGINE").is_ok() { 1 } else { 0 });
                let safe_lift = if vertical && engine_caption == 0 { 150.0 } else { 0.0 };
                let anchor = if engine_caption == 2 { 1280.0 * 0.70 + h / 2.0 } else { 1280.0 - 54.0 - safe_lift };
                let y0 = anchor - h;
                let y1 = anchor - 0.5;
                // the block now holds the wrapped text, so match either form: the y assignment used to
                // be skipped, which left the caption where it was while the pill moved
                let wrapped_join = wrapped.join("\n");
                for it in spec.items.iter_mut() {
                    if let Item::Text(b) = it {
                        if b.text == cap || b.text == wrapped_join {
                            // Measured off the engine's own frames: its ink sits 20 px below the pill's
                            // top edge on both a one-line (20/17) and a two-line (20/24) caption. With
                            // the baseline at y0 + pad + 0.78*size the port read 22, so the box lifts 26.
                            b.y = y0 + PAD_V + SIZE * 0.78 - 26.0;
                        }
                    }
                }
                for it in spec.items.iter_mut() {
                    if let Item::Pill(Pill { rect, .. }) = it {
                        *rect = Rect::new(PILL_X0, y0, PILL_X0 + PILL_W, y1);
                    }
                }
            }
            // A wrapped continuation is not a .line2 element. The engine only colours a second
            // hook line yellow when the scene passes an explicit second line through beatDriver
            // (proof-tools does: ['FOURTH KNOCK','SHE LIVED']); a line produced by wrapping one
            // string stays white, which is what this scene does.
            let mut spec = spec;
            if hook_line2_white {
                let mut c = None;
                if let Some(cute3d_text::Item::Text(b)) = spec.items.first() {
                    c = Some(b.style.color);
                }
                if let (Some(c), Some(cute3d_text::Item::Text(b))) = (c, spec.items.get_mut(1)) {
                    b.style.color = c;
                }
            }
            // The engine's #caption element always exists, so a scene with no caption text still
            // shows the empty pill: 684 wide at x=18, height 2*pad_v = 28, bottom 54.
            if (paper || blocky || want_props) && std::env::var("CUTE3D_WORDS").is_err() && film.is_none() {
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
                // the engine scales the whole #caption element, pill included, about its centre
                // DELIBERATE DEVIATION from the engine, see STATE.md "Deviations". The engine's
                // wordCaptions replaces `transform: translateX(-50%)` with `scale(s)`, so the pill
                // loses its centring and jumps to x=428. The port keeps it centred (x=360) and
                // scales about its own centre, which is what the CSS obviously intended.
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
                            // the text box must move with the pill, not stay at the old absolute x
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
            if std::env::var("CUTE3D_FILM_DEBUG").is_ok() {
                if let Some(cap) = cap_now.clone() {
                    for (i, it) in spec.items.iter().enumerate() {
                        if let cute3d_text::Item::Text(b) = it {
                            eprintln!("FINAL {i} size={} w={} x={} text={:?}", b.style.size, b.w, b.x, b.text.chars().take(20).collect::<String>());
                        }
                    }
                    eprintln!("CAP {cap:?}");
                }
            }
            // Caption coordinates are authored in 720x1280 space; scale the whole overlay to the
            // film's real size so a native 1080x1920 render keeps the pill centred at ~70% height
            // (merged/fixed 2026-12-25: caption-fix build still anchored at 1280*0.70 unscaled).
            {
                let sx = fw as f32 / 720.0;
                let sy = fh as f32 / 1280.0;
                if (sx - 1.0).abs() > 0.001 || (sy - 1.0).abs() > 0.001 {
                    for it in spec.items.iter_mut() {
                        match it {
                            cute3d_text::Item::Text(b) => {
                                b.x *= sx; b.y *= sy; b.w *= sx;
                                if let Some(w) = b.wrap.as_mut() { *w *= sx; }
                                b.style.size *= sy;
                                if let Some(t) = b.transform.as_mut() { t.origin.0 *= sx; t.origin.1 *= sy; }
                            }
                            cute3d_text::Item::Pill(pl) => {
                                pl.rect.x0 *= sx; pl.rect.x1 *= sx;
                                pl.rect.y0 *= sy; pl.rect.y1 *= sy;
                                pl.radius *= sy;
                                if let Some(sh) = pl.shadow.as_mut() { sh.dx *= sx; sh.dy *= sy; sh.blur *= sy; }
                            }
                        }
                    }
                }
            }
            for it in spec.items.iter() {
                if let cute3d_text::Item::Pill(p) = it { pill_rect = Some(p.rect); }
            }
            let out_ov = cute3d_text::render(&spec, &face.font);
            for y in 0..fh as usize {
                for x in 0..fw as usize {
                    if out_ov.frame.px[y * fw as usize + x][3] > 0.05 {
                        if x < 4 || y < 4 || x + 4 >= fw as usize || y + 4 >= fh as usize { overlay_edge_ink += 1; }
                        if (y * fw as usize + x) % 7 == 0 { overlay_ink += 1; }
                    }
                }
            }
            lap("readback");
            for i in 0..(fw * fh) as usize {
                let s = out_ov.frame.px[i];
                let a = s[3].clamp(0.0, 1.0) * cap_w;
                if a > 0.0 {
                    for c in 0..3 {
                        let dst = rgb[i * 3 + c] as f32 / 255.0;
                        // premultiplied source: a fade scales the source term as well as the alpha
                        rgb[i * 3 + c] = ((s[c] * cap_w + dst * (1.0 - a)).clamp(0.0, 1.0) * 255.0).round() as u8;
                    }
                }
            }
            eprintln!("OVERLAY face={} items={}", face.family, out_ov.items.len());
    }
    lap("overlay");
    // gates slice: `gate <suite>` subcommands measure the frame this run produced.
    // One call site; everything else lives in src/gates.rs.
    if let Some(code) = gates::run(&args, &scene, &rgb, pill_rect) {
        write_png(&out, &rgb, fw, fh).expect("write png");
        std::process::exit(code);
    }
    // a shot boundary fade: darken toward black over the last frames of a shot and lift from
    // black over the first frames of the next. Applied after the overlay so the caption fades too.
    if let Some(f) = &film {
        if let Some(sh) = f.iter().find(|x| frame >= x.start && frame < x.end).or_else(|| f.last()) {
            let mut m = 1.0f32;
            if sh.fade_on && sh.fade_in > 0 && frame < sh.start + sh.fade_in {
                m = m.min((frame - sh.start + 1) as f32 / (sh.fade_in + 1) as f32);
            }
            if sh.fade_on && sh.fade_out > 0 && frame + sh.fade_out >= sh.end {
                m = m.min((sh.end - frame) as f32 / (sh.fade_out + 1) as f32);
            }
            if m < 1.0 {
                for v in rgb.iter_mut() { *v = ((*v as f32) * m).round() as u8; }
            }
        }
    }
    if film_mode && raw_path.is_none() { gate.record(frame, overlay_edge_ink, Some(overlay_ink)); }
    match &raw_path {
        Some(rp) => std::fs::write(rp, &rgb).expect("write raw"),
        None => write_png(&out, &rgb, fw, fh).expect("write png"),
    }
    lap("encode+write");
        if frames > 1 {
            eprintln!("FRAME {frame} {}ms", seq_start.elapsed().as_millis() / ((frame - start) as u128 + 1));
        }
    }
    if film_mode { gate.finish(); }
    if frames > 1 {
        eprintln!("SEQUENCE {frames} frames in {}ms -> {:.1} ms/frame", seq_start.elapsed().as_millis(), seq_start.elapsed().as_millis() as f64 / frames as f64);
    }
    // audio tied to shots: the frames are numbered, so a cue is placed by frame and written out in
    // both frames and seconds, next to the frames it belongs to, with a mux script that uses it.
    if let Some(f) = &film {
        let stem = out.strip_suffix(".png").unwrap_or(&out).to_string();
        let fps = *FILM_FPS.get().unwrap_or(&24) as f32;
        let audio = FILM_AUDIO.get().cloned();
        let mut cues = String::new();
        for sh in f {
            for c in &sh.sounds {
                cues.push_str(&format!("{{\"frame\":{},\"seconds\":{:.3},\"path\":\"{}\",\"level\":{}}},\n", c.frame, c.frame as f32 / fps, c.path, c.level));
            }
        }
        let shots: Vec<String> = f.iter().map(|sh| format!("{{\"start\":{},\"end\":{},\"caption\":\"{}\"}}", sh.start, sh.end, sh.caption.replace('"', "'"))).collect();
        let json = format!(
            "{{\"fps\":{fps},\"frames\":{},\"audio\":{},\"shots\":[{}],\"cues\":[{}]}}\n",
            f.last().map(|x| x.end).unwrap_or(0),
            match &audio { Some(a) => format!("\"{a}\""), None => "null".to_string() },
            shots.join(","),
            cues.trim_end().trim_end_matches(','),
        );
        let _ = std::fs::write(format!("{stem}_audio.json"), json);
        let mut sh = String::from("#!/bin/sh\n# mux the frames with the film's soundtrack, cues included\nset -e\n");
        let mut cue_list: Vec<(usize, String, f32)> = Vec::new();
        for shot in f { for c in &shot.sounds { cue_list.push((c.frame, c.path.clone(), c.level)); } }
        sh.push_str(&format!("ffmpeg -y -framerate {fps} -i '{stem}_%04d.png'"));
        if let Some(a) = &audio { sh.push_str(&format!(" -i '{a}'")); }
        for (_, p2, _) in &cue_list { sh.push_str(&format!(" -i '{p2}'")); }
        if !cue_list.is_empty() {
            // every cue is delayed to its own frame and mixed under the track, so a sound lands on
            // the shot it belongs to rather than at the start of the film
            let mut parts: Vec<String> = Vec::new();
            // input 0 is the frames, then the track if there is one, then one input per cue
            let base = 1 + if audio.is_some() { 1 } else { 0 };
            for (k, (fr, _, lv)) in cue_list.iter().enumerate() {
                let ms = (*fr as f32 / fps * 1000.0).round() as i64;
                // the cue's own level, so a sound can sit under the track instead of on top of it
                parts.push(format!("[{}:a]volume={lv},adelay={ms}|{ms}[c{k}]", base + k));
            }
            let ins: String = parts.join(";");
            let mut mixin = String::new();
            if audio.is_some() { mixin.push_str("[1:a]"); }
            mixin.push_str(&(0..cue_list.len()).map(|k| format!("[c{k}]")).collect::<String>());
            let n = cue_list.len() + if audio.is_some() { 1 } else { 0 };
            sh.push_str(&format!(" -filter_complex \"{ins};{mixin}amix=inputs={n}:duration=longest[a]\" -map 0:v -map \"[a]\""));
        }
        sh.push_str(&format!(" -c:a aac -shortest -c:v libx264 -pix_fmt yuv420p '{stem}.mp4'\n"));
        let _ = std::fs::write(format!("{stem}_mux.sh"), sh);
        eprintln!("AUDIO {} cues, track {:?}", f.iter().map(|s| s.sounds.len()).sum::<usize>(), audio);
    }

    println!("RENDERED {out} {}x{} nodes={}", fw, fh, scene.nodes.len());
}

/// Is a wgpu device usable at all here? Device, texture, clear pass.
fn selftest() {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).expect("adapter");
    println!("adapter: {:?}", adapter.get_info().name);
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default(), None)).expect("device");
    println!("device ok");
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("t"),
        size: wgpu::Extent3d { width: 64, height: 64, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    println!("texture ok");
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
    {
        let _pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("clear"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::GREEN), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
    }
    queue.submit(Some(enc.finish()));
    device.poll(wgpu::Maintain::Wait);
    println!("SELFTEST_OK clear pass submitted");
}
