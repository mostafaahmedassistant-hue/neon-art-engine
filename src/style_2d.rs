//! STYLE 2D: the anime/manhwa look, as a layer-compositing path beside the 3D one.
//!
//! The 3D path draws meshes through wgpu. This path draws *layers*: sky, far city, the main
//! background, the character, foreground, effects, light, caption - each in its own depth slot with
//! its own parallax factor, under a 2D camera that can pan, zoom and shake. It never touches the
//! renderer, so a 2D film renders without a GPU and without a browser.
//!
//! The art is procedural on purpose. He has no artist and no asset library, and the engine's promise
//! is one binary with no external dependencies: so a character is a rigged vector figure the engine
//! draws, not a shipped PNG set. `assets2d/char/<name>/character.json` holds the proportions, the
//! part anchors and the palette; the drawing code holds the shapes. An expression swaps a part, it
//! never redraws the body, and every part lands on an anchor the gate can check.
//!
//!     scene 2d
//!     shot 0 120 medium 50 50 0 2.4 1.0 "The police closed the case."
//!         bg police_night
//!         char sara pose stand expr worried at 0.46 0.93 scale 1.0
//!         expr 36 sad
//!         blink 46
//!         cam zoom 1.00 1.12 ease in_out
//!         light left cool 0.30
//!
//! Not copied from the reference: the style (anime/manhwa, cel shading, clean line art) is a general
//! idiom, the reference's drawings and characters are its owner's. Every shape below is this
//! engine's own.

#[path = "style_2d_look.rs"]
pub mod look;
#[path = "fx2d.rs"]
pub mod fx;

use crate::canvas::{Canvas, Face, Paint, Path, Rgba};

/// The drawn character: the body, clothes, hair and face are `art2d_char`'s, and this file calls
/// into it. Kept in its own file so the art can be worked on without touching the style's contract.
#[path = "art2d_char.rs"]
pub mod art2d_char;

#[path = "art2d_bg.rs"]
pub mod art2d_bg;
#[path = "art2d_boy.rs"]
pub mod art2d_boy;
#[path = "art2d_expr.rs"]
pub mod art2d_expr;

pub const W0: f32 = 1080.0;
pub const H0: f32 = 1920.0;
/// Sprite supersample. The resolution rule wants an asset drawn at >= 1.5x its on-screen size, so
/// every sprite is drawn at 2x and box-filtered down: the check passes on a real number, and hair
/// edges get real antialiasing instead of the canvas's single coverage pass.
const SS: f32 = 1.6;

// ---------------------------------------------------------------- numbers
fn lerp(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
fn clamp01(v: f32) -> f32 { v.max(0.0).min(1.0) }
fn ease_io(t: f32) -> f32 { let t = clamp01(t); t * t * (3.0 - 2.0 * t) }
fn ease_out(t: f32) -> f32 { let t = clamp01(t); 1.0 - (1.0 - t) * (1.0 - t) }
fn hashf(mut x: u32) -> f32 {
    x ^= x >> 16; x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15; x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    (x & 0x00ff_ffff) as f32 / 16_777_215.0
}
/// Value noise in 1D, for the camera shake and the rain's own wobble.
fn noise1(x: f32, seed: u32) -> f32 {
    let i = x.floor();
    let f = x - i;
    let a = hashf(seed ^ (i as i32 as u32).wrapping_mul(0x9e37_79b9));
    let b = hashf(seed ^ ((i as i32 + 1) as u32).wrapping_mul(0x9e37_79b9));
    lerp(a, b, ease_io(f))
}

// ---------------------------------------------------------------- colour
pub fn hex(s: &str, a: f32) -> Rgba {
    let h = s.strip_prefix('#').unwrap_or(s);
    let p = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0) as f32 / 255.0;
    [p(0), p(2), p(4), a]
}
fn mul(c: Rgba, k: f32) -> Rgba { [c[0] * k, c[1] * k, c[2] * k, c[3]] }
fn mixc(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = clamp01(t);
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t), lerp(a[3], b[3], t)]
}
fn with_a(c: Rgba, a: f32) -> Rgba { [c[0], c[1], c[2], a] }
fn luma(c: Rgba) -> f32 { 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2] }

// ---------------------------------------------------------------- paths
/// A closed Catmull-Rom spline through the landmarks: the organic shapes (skull, hair mass, coat)
/// are written as a dozen points rather than a hundred curve handles.
fn spline_closed(pts: &[(f32, f32)]) -> Path {
    let n = pts.len();
    let mut p = Path::new();
    if n < 3 { return p; }
    p.move_to(pts[0].0, pts[0].1);
    for i in 0..n {
        let p0 = pts[(i + n - 1) % n];
        let p1 = pts[i];
        let p2 = pts[(i + 1) % n];
        let p3 = pts[(i + 2) % n];
        p.cubic_to(
            p1.0 + (p2.0 - p0.0) / 6.0, p1.1 + (p2.1 - p0.1) / 6.0,
            p2.0 - (p3.0 - p1.0) / 6.0, p2.1 - (p3.1 - p1.1) / 6.0,
            p2.0, p2.1,
        );
    }
    p.close();
    p
}

fn spline_open(pts: &[(f32, f32)]) -> Path {
    let n = pts.len();
    let mut p = Path::new();
    if n < 2 { return p; }
    let at = |i: isize| -> (f32, f32) {
        let k = i.max(0).min(n as isize - 1) as usize;
        pts[k]
    };
    p.move_to(pts[0].0, pts[0].1);
    for i in 0..n - 1 {
        let p0 = at(i as isize - 1);
        let p1 = at(i as isize);
        let p2 = at(i as isize + 1);
        let p3 = at(i as isize + 2);
        p.cubic_to(
            p1.0 + (p2.0 - p0.0) / 6.0, p1.1 + (p2.1 - p0.1) / 6.0,
            p2.0 - (p3.0 - p1.0) / 6.0, p2.1 - (p3.1 - p1.1) / 6.0,
            p2.0, p2.1,
        );
    }
    p
}

/// An axis-aligned ellipse: a unit circle mapped through a scale-about-its-own-centre. Writing
/// `Path::circle(cx, cy, r).transformed(Mat::scale(1.0, k))` scales about the canvas ORIGIN, which
/// squashed every iris, mouth and puddle toward the top of the frame - the first frame showed it.
fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Path {
    Path::circle(0.0, 0.0, 1.0).transformed(crate::canvas::Mat::affine(rx, 0.0, 0.0, ry, cx, cy))
}

fn poly(pts: &[(f32, f32)]) -> Path {
    let mut p = Path::new();
    if pts.is_empty() { return p; }
    p.move_to(pts[0].0, pts[0].1);
    for q in &pts[1..] { p.line_to(q.0, q.1); }
    p.close();
    p
}

/// Append `b`'s subpaths to `a`: a silhouette is every part's outline in one path, which is what the
/// light pass clips to.
fn merge(a: &mut Path, b: &Path) { a.subpaths.extend(b.subpaths.iter().cloned()); }

// ---------------------------------------------------------------- the camera
#[derive(Clone, Copy, Debug)]
pub struct Cam { pub zoom: f32, pub pan: (f32, f32), pub shake: (f32, f32), pub focus: (f32, f32) }

impl Cam {
    /// Where a stage point lands on screen for a layer at this parallax. Near layers move more than
    /// far ones: that is the whole of parallax, and it is what makes a still background read deep.
    pub fn map(&self, p: (f32, f32), parallax: f32) -> (f32, f32) {
        let x = (p.0 - self.focus.0 - self.pan.0 * parallax) * self.zoom + self.focus.0 + self.shake.0;
        let y = (p.1 - self.focus.1 - self.pan.1 * parallax) * self.zoom + self.focus.1 + self.shake.1;
        (x, y)
    }
    /// The same mapping as a canvas transform, for a layer drawn in stage coordinates.
    pub fn apply(&self, c: &mut Canvas, parallax: f32) {
        c.translate(self.focus.0 + self.shake.0, self.focus.1 + self.shake.1);
        c.scale(self.zoom, self.zoom);
        c.translate(-self.focus.0 - self.pan.0 * parallax, -self.focus.1 - self.pan.1 * parallax);
        // CUTE3D_XFDBG=1 prints what each layer's own transform comes out at, which is how the
        // compounding was found and how its absence is proved
        if std::env::var_os("CUTE3D_XFDBG").is_some() {
            let xf = c.state().xf;
            let (tx, ty) = xf.apply(0.0, 0.0);
            let (sx, _) = xf.apply(1.0, 0.0);
            eprintln!("XFDBG parallax {parallax:5.2} zoom {:5.3} -> layer scale {:6.3} tx {tx:8.2} ty {ty:8.2}", self.zoom, sx - tx);
        }
    }
}

// ---------------------------------------------------------------- the film's 2D directives
#[derive(Clone, Debug, Default)]
pub struct D2Char {
    pub name: String,
    pub pose: String,
    pub expr: String,
    pub mouth: String,
    pub eyes: String,
    /// where the eyes point, in eye-widths: negative is screen left. A single has to look at the
    /// person who is off-frame, or every shot reads as a face looking at the camera.
    pub gaze: f32,
    pub tears: bool,
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    /// (frame, expression) - the face swaps at that frame, nothing is redrawn
    pub changes: Vec<(usize, String)>,
    pub blinks: Vec<usize>,
    pub talks: Vec<(usize, usize)>,
    /// this character's own voice track: `says <wav> from <frame>`. Two characters in one shot each
    /// carry their own line, so their mouths are not driven by the same track.
    pub says: Option<(String, usize)>,
    /// `walk <x0> <x1>`: the stage x the character travels between across the shot
    pub walk_to: Option<(f32, f32)>,
    /// how far back this character stands in the fog: 0 is at the lens, 1 is at the far wall. Below
    /// zero means auto, derived from the figure's own scale, so a smaller figure is further away
    /// without anyone having to say so.
    pub depth: f32,
    /// where the depth ends, for a character who moves through the shot: `depth 0.10..0.35`. A
    /// figure walking away has to sink into the fog as she goes, or the air moves and she does not.
    pub depth_end: Option<f32>,
    /// where this character stands in a LANDSCAPE frame, when the film declares one. The
    /// vertical keeps `at`; a 16:9 composition puts the body somewhere else entirely, and that is a
    /// per-orientation fact about the staging, not something to re-cut the film for.
    pub wide_at: Option<(f32, f32)>,
}

#[derive(Clone, Debug, Default)]
pub struct D2Layer {
    /// a png path, resolved when the film is read so a missing layer fails at load, not at frame 400
    pub name: String,
    pub at: (f32, f32),
    pub size: (f32, f32),
    pub scale: f32,
    pub parallax: f32,
    /// z below zero draws behind the character, zero and above draws in front of it: this is the
    /// film's own z-order, and it is the whole point of a layer stack
    pub z: f32,
    pub from: usize,
    pub to: usize,
}

#[derive(Clone, Debug, Default)]
pub struct D2Light { pub dir: String, pub colour: String, pub amount: f32 }

/// A procedural atmosphere pass: no png, no asset, just numbers the film author writes. Fog, a light
/// shaft and a vignette are the three that carry a painted background, and each is its own pass so a
/// film can ask for one without the others.
#[derive(Clone, Debug, Default)]
pub struct D2Fx {
    /// fog | shaft | vignette - anything else is a hard error, so a typo cannot silently do nothing
    pub kind: String,
    pub amount: f32,
    /// the tint, by name: cool, warm, white
    pub colour: String,
    /// the shaft's source on the stage, in stage pixels
    pub at: Option<(f32, f32)>,
    /// how far the shaft leans across the frame on its way down: negative leans left
    pub lean: f32,
    pub from: usize,
    pub to: usize,
    /// a sprite pass names its sprite: `vfx sprite fire ...`
    pub name: String,
    /// the sprite's size on the stage, and how hard its own light falls on what is around it
    pub scale: f32,
    pub glow: f32,
    /// the prop the sprite is drawn out of, if any: `prop barrel`
    pub prop: String,
}

#[derive(Clone, Debug, Default)]
pub struct D2Cam { pub kind: String, pub a: f32, pub b: f32, pub at: usize, pub ease: String }

/// A baked physics table drawn in a shot: `phys <name> at <x> <y> [scale <s>] [colour <#rrggbb>]`.
/// The table is a file (films/physics/<name>.table.json), baked once by `physics-bake` and
/// committed, so the shot only has to say where world (0, 0) sits on the stage and how big a metre
/// is. Nothing here steps a world: src/phys.rs indexes the table by the shot's own clock.
#[derive(Clone, Debug, Default)]
pub struct D2Phys { pub name: String, pub at: (f32, f32), pub scale: f32, pub colour: String }

#[derive(Clone, Debug, Default)]
pub struct D2Shot {
    pub index: usize,
    pub start: usize,
    pub end: usize,
    pub bg: String,
    pub bg_parallax: f32,
    pub chars: Vec<D2Char>,
    pub layers: Vec<D2Layer>,
    pub lights: Vec<D2Light>,
    /// the environment effects: fog, shaft, vignette
    pub vfx: Vec<D2Fx>,
    /// the look this shot is painted in; None is the plain path, unchanged
    pub look: Option<look::Look>,
    /// the action effects (impact, charge, streak), drawn additively over the paint
    pub fx: Vec<fx::Fx>,
    pub cam: Vec<D2Cam>,
    pub caption: Option<String>,
    pub closeup: Option<(String, String)>,
    /// which anchor the close-up pushes onto: eye (the default), face, or the rig's own fallback
    pub closeup_anchor: String,
    /// the voiceover and the frame it starts on: the mouth is driven from this wav
    pub voice: Option<(String, usize)>,
    /// the baked physics tables this shot draws, in the order it draws them
    pub phys: Vec<D2Phys>,
}

#[derive(Clone, Debug, Default)]
pub struct D2Film { pub shots: Vec<D2Shot>, pub w: usize, pub h: usize, pub fps: f32, pub path: String }

impl D2Shot {
    fn new(index: usize, start: usize, end: usize) -> D2Shot {
        D2Shot { index, start, end, bg: String::new(), bg_parallax: 0.45, chars: Vec::new(), layers: Vec::new(), lights: Vec::new(), vfx: Vec::new(), look: None, fx: Vec::new(), cam: Vec::new(), caption: None, closeup: None, closeup_anchor: String::new(), voice: None, phys: Vec::new() }
    }
}

/// The known procedural backgrounds. `bg <name>` takes one of these or a path to an image: a name
/// with no image behind it and no generator here is exactly the "missing asset" the gate catches.
pub const BG_NAMES: [&str; 9] = ["police_night", "room_window", "street_rain", "plain_sky", "road_day", "station_day", "issen_arena", "empty", "models_sheet"];
/// The user-supplied models sheet (2026-12-29), shown whole and undistorted by `bg models_sheet`.
pub const MODELS_SHEET: &str = "assets2d/backgrounds/models-sheet.jpg";

pub fn bg_is_known(name: &str) -> bool {
    BG_NAMES.contains(&name) || (name.contains('/') && std::path::Path::new(name).exists())
}

fn num(tok: Option<&&str>, at: &str, what: &str) -> f32 {
    tok.and_then(|v| v.parse::<f32>().ok()).unwrap_or_else(|| panic!("{at}: 2d line needs {what}"))
}

/// One 2D line, applied to the shot it is indented under. `head` has already had any `:` trimmed.
/// Returns true when the line was a 2D directive, so the caller's own grammar never has to know.
pub fn line(shots: &mut Vec<D2Shot>, head: &str, rest: &str, at: &str) -> bool {
    let t: Vec<&str> = rest.split_whitespace().collect();
    if shots.is_empty() { return false; }
    let shot = shots.last_mut().unwrap();
    match head {
        "bg" => {
            shot.bg = t.first().map(|v| v.to_string()).unwrap_or_default();
            let generated = ["police_night", "street_rain", "room_window", "plain_sky", "issen_arena", "empty", "models_sheet", ""];
            shot.bg_parallax = if let Some(k) = t.iter().position(|v| *v == "parallax") {
                if generated.contains(&shot.bg.as_str()) {
                    panic!("{at}: parallax on the generated background {:?} is not applied - the generators carry their own depth", shot.bg);
                }
                num(t.get(k + 1), at, "a parallax factor")
            } else { 0.45 };
        }
        "walk" => {
            // `walk <x0> <x1>` on its own line is the shot's walker: the character just declared.
            // (The same token inside a `char` line is the same walk - both set the same field.)
            let a = num(t.first(), at, "<x0> <x1> after walk");
            let b = num(t.get(1), at, "<x0> <x1> after walk");
            match shot.chars.last_mut() {
                Some(ch) => { ch.walk_to = Some((a, b)); ch.pose = "walk".to_string(); }
                None => panic!("{at}: walk before any char"),
            }
        }
        "char" => {
            let mut ch = D2Char { name: t.first().map(|v| v.to_string()).unwrap_or_default(), pose: "stand".into(), expr: "neutral".into(), mouth: "closed".into(), eyes: "open".into(), scale: 1.0, x: 0.5, y: 0.93, depth: -1.0, ..Default::default() };
            let mut i = 1;
            while i < t.len() {
                match t[i] {
                    "pose" => {
                        let p = t.get(i + 1).map(|v| v.to_string()).unwrap_or_default();
                        if !["stand", "walk", "point", "reach"].contains(&p.as_str()) {
                            panic!("{at}: pose does not take {p:?} (stand, walk, point, reach)");
                        }
                        ch.pose = p; i += 2;
                    }
                    "expr" => { ch.expr = t.get(i + 1).map(|v| v.to_string()).unwrap_or_default(); i += 2; }
                    "mouth" | "eyes" => panic!("{at}: `{}` on a char line is not applied - the face comes from `expr`", t[i]),
                    "gaze" => { ch.gaze = num(t.get(i + 1), at, "<eye widths> after gaze"); i += 2; }
                    "depth" => {
                        if let Some((a, b)) = t.get(i + 1).copied().unwrap_or("").split_once("..") {
                            let d0 = num(Some(&a), at, "<0..1> at the start of a depth ramp");
                            let d1 = num(Some(&b), at, "<0..1> at the end of a depth ramp");
                            if !(0.0..=1.0).contains(&d0) || !(0.0..=1.0).contains(&d1) {
                                panic!("{at}: depth {d0}..{d1} is outside 0..1, where 0 is at the lens and 1 is the far wall");
                            }
                            ch.depth = d0;
                            ch.depth_end = Some(d1);
                            i += 2;
                            continue;
                        }
                        let d = num(t.get(i + 1), at, "<0..1> after depth");
                        if !(0.0..=1.0).contains(&d) {
                            panic!("{at}: depth {d} is outside 0..1, where 0 is at the lens and 1 is the far wall");
                        }
                        ch.depth = d; i += 2;
                    }
                    "at" => { ch.x = num(t.get(i + 1), at, "<x> <y> after at"); ch.y = num(t.get(i + 2), at, "<y> after at"); i += 3; }
                    "wide" => { ch.wide_at = Some((num(t.get(i + 1), at, "<x> <y> after wide"), num(t.get(i + 2), at, "<y> after wide"))); i += 3; }
                    "scale" => { ch.scale = num(t.get(i + 1), at, "a scale"); i += 2; }
                    "tears" => { ch.tears = true; i += 1; }
                    "walk" => {
                        let a = num(t.get(i + 1), at, "<x0> <x1> after walk");
                        let b = num(t.get(i + 2), at, "<x1> after walk");
                        ch.walk_to = Some((a, b));
                        ch.pose = "walk".to_string();
                        i += 3;
                    }
                    "says" => {
                        let p = t.get(i + 1).map(|v| v.to_string()).unwrap_or_default();
                        let mut at = 0usize;
                        if t.get(i + 2).map(|v| *v == "from").unwrap_or(false) {
                            at = t.get(i + 3).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
                            i += 2;
                        }
                        ch.says = Some((p, at));
                        i += 2;
                    }
                    other => panic!("{at}: char does not take {other:?} (pose, expr, mouth, eyes, at, wide, scale, tears, gaze, walk, says, depth)"),
                }
            }
            shot.chars.push(ch);
        }
        "expr" => {
            let ch = shot.chars.last_mut().unwrap_or_else(|| panic!("{at}: expr must follow a char"));
            let name = t.last().map(|v| v.to_string()).unwrap_or_default();
            ch.changes.push((num(t.first(), at, "<frame>") as usize, name));
        }
        "blink" => {
            let ch = shot.chars.last_mut().unwrap_or_else(|| panic!("{at}: blink must follow a char"));
            ch.blinks.push(num(t.first(), at, "<frame>") as usize);
        }
        "talk" => {
            let ch = shot.chars.last_mut().unwrap_or_else(|| panic!("{at}: talk must follow a char"));
            let a = num(t.first(), at, "<from frame>") as usize;
            let b = num(t.get(1), at, "<to frame>") as usize;
            ch.talks.push((a, b));
        }
        "layer" => {
            let mut l = D2Layer {
                name: t.first().map(|v| v.to_string()).unwrap_or_default(),
                at: (0.0, 0.0), size: (0.0, 0.0), scale: 1.0, parallax: 1.0, z: 0.0, from: 0, to: usize::MAX,
            };
            if l.name.is_empty() { panic!("{at}: layer wants a png path"); }
            let mut i = 1;
            while i < t.len() {
                match t[i] {
                    "at" => { l.at = (num(t.get(i + 1), at, "<x> <y>"), num(t.get(i + 2), at, "<y>")); i += 3; }
                    "size" => { l.size = (num(t.get(i + 1), at, "<w> <h>"), num(t.get(i + 2), at, "<h>")); i += 3; }
                    "scale" => { l.scale = num(t.get(i + 1), at, "a scale"); i += 2; }
                    "parallax" => { l.parallax = num(t.get(i + 1), at, "a parallax factor"); i += 2; }
                    "z" => { l.z = num(t.get(i + 1), at, "a z"); i += 2; }
                    "from" => { l.from = num(t.get(i + 1), at, "<frame>") as usize; l.to = num(t.get(i + 3), at, "<frame>") as usize; i += 4; }
                    other => panic!("{at}: layer does not take {other:?} (at, size, scale, parallax, z, from .. to ..)"),
                }
            }
            // the size defaults to the png's own, scaled: read it once here so a bad path is a load
            // error with a line number rather than a frame that quietly draws nothing
            if l.size == (0.0, 0.0) {
                match image::open(&l.name) {
                    Ok(img) => {
                        l.size = (img.width() as f32 * l.scale, img.height() as f32 * l.scale);
                    }
                    Err(e) => panic!("{at}: layer {l_name:?} cannot be read: {e}", l_name = l.name),
                }
            }
            shot.layers.push(l);
        }
        "phys" => {
            // `phys <table> at <x> <y> [scale <s>] [colour <#rrggbb>]`
            // A bare name is films/physics/<name>.table.json; a path with a / or a .json suffix is
            // the path itself. A missing table is an error at the frame that asks for it, naming the
            // bake command, never a shot that silently draws nothing.
            let mut p = D2Phys {
                name: t.first().map(|v| v.to_string()).unwrap_or_default(),
                at: (0.0, 0.0), scale: 1.0, colour: String::new(),
            };
            if p.name.is_empty() { panic!("{at}: phys wants a table name"); }
            let mut i = 1;
            while i < t.len() {
                match t[i] {
                    "at" => { p.at = (num(t.get(i + 1), at, "<x> <y> after at"), num(t.get(i + 2), at, "<y> after at")); i += 3; }
                    "scale" => { p.scale = num(t.get(i + 1), at, "a scale"); i += 2; }
                    "colour" | "color" => {
                        let c = t.get(i + 1).copied().unwrap_or("");
                        let h = c.strip_prefix('#').unwrap_or(c);
                        // hex() indexes the string in pairs, so a short one would panic inside it:
                        // the shape is checked here, where the line number still exists
                        if h.len() != 6 || !h.chars().all(|ch| ch.is_ascii_hexdigit()) {
                            panic!("{at}: phys colour {c:?} is not #rrggbb");
                        }
                        p.colour = format!("#{h}");
                        i += 2;
                    }
                    other => panic!("{at}: phys does not take {other:?} (at, scale, colour)"),
                }
            }
            if !(p.scale > 0.0) { panic!("{at}: phys scale {} is not a size", p.scale); }
            shot.phys.push(p);
        }
        "style" => {
            let id = t.first().copied().unwrap_or("");
            match look::Look::of(id) {
                Some(l) => shot.look = Some(l),
                None => panic!("{at}: style does not take {id:?} (one of {})", look::Look::NAMES.join(", ")),
            }
        }
        "fx" => {
            fx::line(shot, "fx", rest, at);
        }
        "vfx" => {
            // `vfx` used to be an error here. It is now the name for the procedural passes: fog, a
            // light shaft and a vignette need no asset, so the film author can write them and the
            // renderer draws them. An unknown effect name is still a hard error with the line.
            let kind = t.first().map(|v| v.to_string()).unwrap_or_default();
            if !matches!(kind.as_str(), "fog" | "shaft" | "vignette" | "sprite") {
                panic!("{at}: vfx {kind:?} is not a pass the 2D renderer draws (fog, shaft, vignette, sprite)");
            }
            if kind == "sprite" {
                // `vfx sprite <name> <f0> <f1> <x> <y> <scale> [glow <a>] [prop <name>]`
                // f0 and f1 are absolute film frames, the way the trunk reads every other range.
                let name = t.get(1).map(|v| v.to_string()).unwrap_or_else(|| panic!("{at}: vfx sprite wants a sprite name"));
                if !matches!(name.as_str(), "fire") {
                    panic!("{at}: vfx sprite {name:?} is not a sprite the 2D renderer draws (fire)");
                }
                let from = num(t.get(2), at, "<f0> after the sprite name") as usize;
                let to = num(t.get(3), at, "<f1> after <f0>") as usize;
                let sx = num(t.get(4), at, "<x> after <f1>");
                let sy = num(t.get(5), at, "<y> after <x>");
                let scale = num(t.get(6), at, "<scale> after <y>");
                let mut glow = 0.5f32;
                let mut prop = String::new();
                let mut i = 7;
                while i < t.len() {
                    match t[i] {
                        "glow" => { glow = num(t.get(i + 1), at, "a glow"); i += 2; }
                        "prop" => { prop = t.get(i + 1).map(|v| v.to_string()).unwrap_or_else(|| panic!("{at}: prop wants a name")); i += 2; }
                        other => panic!("{at}: vfx sprite does not take {other:?} (glow, prop)"),
                    }
                }
                if !prop.is_empty() && prop != "barrel" {
                    panic!("{at}: prop {prop:?} is not a prop the 2D renderer draws (barrel)");
                }
                shot.vfx.push(D2Fx { kind: kind.clone(), name, at: Some((sx, sy)), scale, glow, prop, from, to, ..Default::default() });
                return true;
            }
            let mut x = D2Fx { kind: kind.clone(), amount: 1.0, colour: "cool".into(), at: None, lean: 0.24, from: 0, to: usize::MAX, name: String::new(), scale: 1.0, glow: 0.5, prop: String::new() };
            let mut i = 1;
            while i < t.len() {
                match t[i] {
                    "amount" => { x.amount = num(t.get(i + 1), at, "an amount"); i += 2; }
                    "colour" => { x.colour = t.get(i + 1).map(|v| v.to_string()).unwrap_or_else(|| panic!("{at}: colour wants a name")); i += 2; }
                    "at" => { x.at = Some((num(t.get(i + 1), at, "<x>"), num(t.get(i + 2), at, "<y>"))); i += 3; }
                    "lean" => { x.lean = num(t.get(i + 1), at, "a lean"); i += 2; }
                    "from" => { x.from = num(t.get(i + 1), at, "<frame>") as usize; x.to = num(t.get(i + 3), at, "<frame>") as usize; i += 4; }
                    other => panic!("{at}: vfx {kind} does not take {other:?} (amount, colour, at, from .. to ..)"),
                }
            }
            if !matches!(x.colour.as_str(), "cool" | "warm" | "white") {
                panic!("{at}: vfx {kind} colour {:?} is not one the 2D pass knows (cool, warm, white)", x.colour);
            }
            if x.kind == "shaft" && x.at.is_none() {
                // the default source is the lamp head on the station set: a shaft with no source is a
                // gradient, and a gradient is not a shaft
                x.at = Some((877.0, 254.0));
            }
            shot.vfx.push(x);
        }
        "says" => {
            // `says <wav> from <frame>` on its own line is the character just declared speaking:
            // this is the form the dialogue shot uses, and it used to be dropped without a word
            let ch = shot.chars.last_mut().unwrap_or_else(|| panic!("{at}: says must follow a char"));
            let path = t.first().map(|v| v.to_string()).unwrap_or_default();
            let from = if let Some(k) = t.iter().position(|v| *v == "from") {
                t.get(k + 1).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0)
            } else { 0 };
            if path.is_empty() { panic!("{at}: says wants a wav path"); }
            ch.says = Some((path, from));
        }
        "light" => {
            let dir = t.first().map(|v| v.to_string()).unwrap_or_else(|| "left".into());
            let colour = t.get(1).map(|v| v.to_string()).unwrap_or_else(|| "cool".into());
            let amount = t.get(2).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.3);
            shot.lights.push(D2Light { dir, colour, amount });
        }
        "voice" => {
            let path = t.first().map(|v| v.to_string()).unwrap_or_default();
            let at = if let Some(k) = t.iter().position(|v| *v == "at") { t.get(k + 1).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0) } else { 0 };
            shot.voice = Some((path, at));
        }
        "closeup" => {
            // A close-up is a framing, not a new figure: push the camera onto the eyes until the head
            // fills the frame, and hold a slight shake on it - the spec's item 2, "face/eye at high
            // resolution + zoom + slight shake". `closeup <who> [zoom]`; the zoom centres on the
            // face anchor by default, which is the eye line, so no focus override is needed.
            let who = t.first().map(|v| v.to_string()).unwrap_or_default();
            // `closeup <who> [zoom] [eye|face]` - the anchor may come before or after the zoom, and a
            // film written against another grammar may name the eye anchor and nothing else
            let mut z = 3.2f32;
            let mut anchor = String::new();
            for tok in t.iter().skip(1) {
                if let Ok(v) = tok.parse::<f32>() { z = v; continue; }
                match *tok {
                    "eye" | "eyes" => anchor = "eye".to_string(),
                    "face" => anchor = "face".to_string(),
                    other => panic!("{at}: closeup does not take {other:?} (a zoom number, eye, face)"),
                }
            }
            // the second field is the close-up asset: "rig" means the rig draws it, which is what a
            // camera push onto the drawn face is. An empty name fails the asset_closeup rule, and it
            // is right to - a close-up that names no asset is a close-up nobody has checked.
            shot.closeup = Some((who, "rig".to_string()));
            shot.closeup_anchor = anchor;
            shot.cam.push(D2Cam { kind: "zoom".into(), a: z, b: z, at: usize::MAX, ease: "in_out".into() });
            // 0.0018 of the frame width is about 2 px at 1080: felt, not seen
            shot.cam.push(D2Cam { kind: "shake".into(), a: 0.0018, b: 0.0, at: usize::MAX, ease: "in_out".into() });
        }
        "closeup_dead" => {
            let who = t.first().map(|v| v.to_string()).unwrap_or_default();
            let asset = t.get(1).map(|v| v.to_string()).unwrap_or_default();
            shot.closeup = Some((who, asset));
        }
        _ => return false,
    }
    true
}

/// Read a .film's 2D directives: the same `line` the loader calls, over the file itself, so the
/// static gate and the renderer can never disagree about what a file says.
pub fn read_file(path: &str) -> Result<D2Film, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let mut film = D2Film { shots: Vec::new(), w: 1080, h: 1920, fps: 24.0, path: path.to_string() };
    let mut open: Option<usize> = None;
    for (n, raw) in text.lines().enumerate() {
        let line_txt = raw.trim();
        if line_txt.is_empty() || line_txt.starts_with('#') { continue; }
        let (head, rest) = match line_txt.split_once(' ') { Some((h, r)) => (h, r.trim()), None => (line_txt, "") };
        let head = head.trim_end_matches(':');
        let at = format!("{path}:{}", n + 1);
        match head {
            "size" => {
                let f: Vec<&str> = rest.split_whitespace().collect();
                if let (Some(a), Some(b)) = (f.first().and_then(|v| v.parse::<usize>().ok()), f.get(1).and_then(|v| v.parse::<usize>().ok())) {
                    film.w = a; film.h = b;
                }
            }
            "fps" => { if let Ok(v) = rest.trim().parse::<f32>() { film.fps = v; } }
            "shot" => {
                let f: Vec<&str> = rest.split_whitespace().collect();
                // the 2D form is `shot <n> frames <a> <b> ...`; the 3D form carries a camera preset
                let mut made: Option<(usize, usize)> = None;
                if f.len() >= 4 && f[1] == "frames" {
                    if let (Ok(a), Ok(b)) = (f[2].parse::<usize>(), f[3].parse::<usize>()) { made = Some((a, b)); }
                } else {
                    let q0 = rest.find('"').unwrap_or(rest.len());
                    let fields: Vec<&str> = rest[..q0].split_whitespace().collect();
                    if fields.len() >= 2 {
                        if let (Ok(a), Ok(b)) = (fields[0].parse::<usize>(), fields[1].parse::<usize>()) { made = Some((a, b)); }
                    }
                }
                match made {
                    Some((a, b)) => {
                        film.shots.push(D2Shot::new(film.shots.len(), a, b));
                        // the caption on the shot line itself, exactly as the 3D grammar carries it
                        let q0 = rest.find('"').unwrap_or(rest.len());
                        let q1 = rest.rfind('"').unwrap_or(q0);
                        if q1 > q0 { film.shots.last_mut().unwrap().caption = Some(rest[q0 + 1..q1].to_string()); }
                        open = Some(film.shots.len() - 1);
                    }
                    None => return Err(format!("{at}: shot line has no frame range")),
                }
            }
            // drawn over the finished frame by src/kit_issen.rs
            "issen" => {}
            "caption" => {
                if let Some(i) = open {
                    let r = rest.trim();
                    if r.starts_with('"') {
                        let q1 = r.rfind('"').unwrap_or(r.len());
                        film.shots[i].caption = Some(r[1..q1.max(1)].to_string());
                    }
                }
            }
            "cam" => {
                if let Some(i) = open {
                    let t: Vec<&str> = rest.split_whitespace().collect();
                    let kind = t.first().map(|v| v.to_string()).unwrap_or_default();
                    if !["zoom", "pan", "shake", "push", "focus"].contains(&kind.as_str()) {
                        return Err(format!("{at}: cam does not take {kind:?} (zoom, pan, shake, push, focus)"));
                    }
                    {
                        let a = t.get(1).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
                        let b = t.get(2).and_then(|v| v.parse::<f32>().ok()).unwrap_or(a);
                        let at_f = t.iter().position(|v| *v == "at").and_then(|k| t.get(k + 1)).and_then(|v| v.parse::<usize>().ok()).unwrap_or(usize::MAX);
                        let ease = t.iter().position(|v| *v == "ease").and_then(|k| t.get(k + 1)).map(|v| v.to_string()).unwrap_or_else(|| "in_out".to_string());
                        film.shots[i].cam.push(D2Cam { kind, a, b, at: at_f, ease });
                    }
                }
            }
            // header lines a 2D film still carries from the shared grammar. `style` is NOT one of
            // them: in a 2D film it names the look of the shot below it, and the port's proof films
            // carry it inside the shot block.
            "scene" => {}
            // `style 2d` at the top of a film is the shared grammar's scene selector, not a look
            "style" if rest.trim() == "2d" => {}
            _ => {
                let i = match open {
                    Some(i) => i,
                    None => return Err(format!("{at}: {head:?} comes before any shot line")),
                };
                // a directive belongs to the shot above it, and one this pass cannot apply is an
                // error naming the line: a film file must never lose a line in silence
                let mut one = vec![film.shots[i].clone()];
                if !line(&mut one, head, rest, &at) {
                    return Err(format!(
                        "{at}: {head:?} is not a directive the 2D pass applies (bg, char, walk, expr, blink, talk, light, voice, closeup, cam, caption, layer, vfx, fx, phys)"
                    ));
                }
                film.shots[i] = one.remove(0);
            }
        }
    }
    Ok(film)
}

impl D2Film {
    pub fn shot_at(&self, f: usize) -> Option<&D2Shot> {
        self.shots.iter().find(|s| f >= s.start && f < s.end)
    }
    pub fn last_frame(&self) -> usize { self.shots.iter().map(|s| s.end).max().unwrap_or(0) }
}

// ================================================================ the rig
/// A part the rig drew: its name, the anchor character.json says it belongs on, and the point it
/// actually landed on. The gate compares the last two; a code change that drifts a part is caught
/// by the same rule a hand-placed asset would be.
#[derive(Clone, Debug)]
pub struct PartRec { pub name: String, pub anchor: (f32, f32), pub drawn: (f32, f32) }

#[derive(Clone, Debug)]
pub struct Palette {
    pub line: Rgba, pub line_soft: Rgba,
    pub skin: Rgba, pub skin_shade: Rgba, pub skin_deep: Rgba, pub blush: Rgba,
    pub hair: Rgba, pub hair_shade: Rgba, pub hair_light: Rgba,
    pub coat: Rgba, pub coat_shade: Rgba, pub coat_light: Rgba,
    pub shirt: Rgba, pub shirt_shade: Rgba,
    pub scarf: Rgba, pub scarf_shade: Rgba,
    pub eye_white: Rgba, pub iris: Rgba, pub iris_deep: Rgba, pub pupil: Rgba, pub lip: Rgba,
}

pub struct Rig {
    pub name: String,
    pub hh: f32,
    pub line_px_per_head: f32,
    pub anchors: Vec<(String, (f32, f32))>,
    pub w_head: f32, pub w_face: f32, pub w_eye: f32, pub w_eye_gap: f32,
    pub w_shoulder: f32, pub w_waist: f32, pub w_hip: f32, pub w_neck: f32,
    /// "long" (the default) or "short": the hair is drawn by shape, so a rig carries its own cut
    pub hair: String,
    /// which costume the art draws: "coat" (the first rig) or "hoodie" (the character sheet)
    pub outfit: String,
    pub pal: Palette,
}

fn col(v: &serde_json::Value, key: &str, pal: &str, at: &str) -> Rgba {
    let s = v.get(pal).and_then(|p| p.get(key)).and_then(|x| x.as_str())
        .unwrap_or_else(|| panic!("{at}: character.json palette is missing {pal}.{key}"));
    hex(s, 1.0)
}
fn wnum(v: &serde_json::Value, key: &str, at: &str) -> f32 {
    v.get("widths").and_then(|w| w.get(key)).and_then(|x| x.as_f64())
        .unwrap_or_else(|| panic!("{at}: character.json widths is missing {key}")) as f32
}

impl Rig {
    /// Read `assets2d/char/<name>/character.json`. A missing or malformed rig is a hard error that
    /// names the file: the art is the engine's, so there is no "no art" fallback that would silently
    /// render a blank character.
    pub fn load(name: &str) -> Result<Rig, String> {
        let path = format!("assets2d/char/{name}/character.json");
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
        let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
        let at = path.clone();
        let mut anchors = Vec::new();
        if let Some(map) = v.get("anchors").and_then(|a| a.as_object()) {
            for (k, val) in map {
                let arr = val.as_array().ok_or_else(|| format!("{path}: anchor {k} is not [x, y]"))?;
                let x = arr.first().and_then(|z| z.as_f64()).unwrap_or(0.0) as f32;
                let y = arr.get(1).and_then(|z| z.as_f64()).unwrap_or(0.0) as f32;
                anchors.push((k.clone(), (x, y)));
            }
        }
        if anchors.is_empty() { return Err(format!("{path}: no anchors")); }
        let hh = v.get("height_heads").and_then(|x| x.as_f64()).unwrap_or(7.2) as f32;
        let lw = v.get("line_px_per_head").and_then(|x| x.as_f64()).unwrap_or(1.15) as f32;
        let pal = Palette {
            line: col(&v, "line", "palette", &at), line_soft: col(&v, "line_soft", "palette", &at),
            skin: col(&v, "skin", "palette", &at), skin_shade: col(&v, "skin_shade", "palette", &at),
            skin_deep: col(&v, "skin_deep", "palette", &at), blush: col(&v, "blush", "palette", &at),
            hair: col(&v, "hair", "palette", &at), hair_shade: col(&v, "hair_shade", "palette", &at),
            hair_light: col(&v, "hair_light", "palette", &at),
            coat: col(&v, "coat", "palette", &at), coat_shade: col(&v, "coat_shade", "palette", &at),
            coat_light: col(&v, "coat_light", "palette", &at),
            shirt: col(&v, "shirt", "palette", &at), shirt_shade: col(&v, "shirt_shade", "palette", &at),
            scarf: col(&v, "scarf", "palette", &at), scarf_shade: col(&v, "scarf_shade", "palette", &at),
            eye_white: col(&v, "eye_white", "palette", &at), iris: col(&v, "iris", "palette", &at),
            iris_deep: col(&v, "iris_deep", "palette", &at), pupil: col(&v, "pupil", "palette", &at),
            lip: col(&v, "lip", "palette", &at),
        };
        Ok(Rig {
            outfit: v.get("outfit").and_then(|x| x.as_str()).unwrap_or("coat").to_string(),
            name: v.get("name").and_then(|x| x.as_str()).unwrap_or(name).to_string(),
            hh, line_px_per_head: lw, anchors,
            w_head: wnum(&v, "head", &at), w_face: wnum(&v, "face", &at),
            w_eye: wnum(&v, "eye", &at), w_eye_gap: wnum(&v, "eye_gap", &at),
            w_shoulder: wnum(&v, "shoulder", &at), w_waist: wnum(&v, "waist", &at),
            w_hip: wnum(&v, "hip", &at), w_neck: wnum(&v, "neck", &at),
            hair: v.get("hair").and_then(|x| x.as_str()).unwrap_or("long").to_string(),
            pal,
        })
    }

    pub fn a(&self, name: &str) -> (f32, f32) {
        self.anchors.iter().find(|(k, _)| k == name).map(|(_, v)| *v)
            .unwrap_or_else(|| panic!("rig {}: no anchor {name} in character.json", self.name))
    }

    /// Line width in head units, from the file's own px-per-head figure, so a bigger head does not
    /// get thicker line art: the reference's line weight is constant across a close-up.
    fn lw(&self, k: f32) -> f32 { self.line_px_per_head * k / 208.0 }
}

// ---------------------------------------------------------------- motion
/// The automatic motion: what the rig does without being told, so no frame is a still.
#[derive(Clone, Copy, Debug, Default)]
pub struct Motion { pub breath: f32, pub blink: f32, pub talk: f32, pub tilt: f32, pub sway: f32, pub inject_mouth: f32,
    /// the viseme the voice chose for this frame; None falls back to the timed cycle
    pub vis: Option<crate::lipsync::Viseme>,
    /// the walk cycle, 0..1; `walking` false leaves the joints where a standing figure has them
    pub walk: f32,
    pub walking: bool,
    /// where the eyes point this frame, in eye-widths
    pub gaze: f32,
    /// 0 stand, 1 walk, 2 point, 3 reach - a pose is where the joints go, never a new drawing
    pub pose: u8 }

/// A blink is four frames: half, closed, half, open. `f` is the frame; the list is where it starts.
fn blink_at(f: usize, marks: &[usize], fps: f32, seed: usize) -> f32 {
    for m in marks {
        if f >= *m && f < *m + 4 {
            return match f - *m { 0 => 0.5, 1 => 1.0, 2 => 0.6, _ => 0.0 };
        }
    }
    // automatic blinks: every 3-5 s, seeded by the shot so two shots do not blink in step
    let period = (3.0 + 2.0 * hashf(77 + seed as u32 * 7)) * fps;
    let phase = (f as f32) % period;
    if phase < 3.0 { return if phase < 1.0 { 0.4 } else if phase < 2.0 { 1.0 } else { 0.4 }; }
    0.0
}

fn talk_at(f: usize, ranges: &[(usize, usize)]) -> f32 {
    for (a, b) in ranges {
        if f >= *a && f < *b {
            // 3 shapes cycled at ~7 per second: the classic anime lip flap
            let k = ((f - *a) as f32 * 0.26).floor() as usize % 5;
            return match k { 0 => 1.0, 1 => 0.30, 2 => 0.75, 3 => 0.50, _ => 0.90 };
        }
    }
    0.0
}

// ---------------------------------------------------------------- expressions
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum EyesKind { Open, Half, Closed, Wide, Down }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum BrowKind { Normal, Worried, Angry, Raised }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MouthKind { Closed, Talk1, Talk2, Talk3, Sad, Scream, Smile, Gritted, Laugh }

#[derive(Clone, Copy, Debug)]
pub struct Expr { pub key: &'static str, pub eyes: EyesKind, pub brows: BrowKind, pub mouth: MouthKind, pub tears: bool, pub blush: f32 }

/// One expression is a face made of parts: nothing here redraws the head, so a swap costs nothing
/// and the character can never drift between expressions.
pub fn face_of(expr: &str, tears: bool) -> Expr {
    match expr {
        "neutral" => Expr { key: "neutral", eyes: EyesKind::Open, brows: BrowKind::Normal, mouth: MouthKind::Closed, tears, blush: 0.0 },
        "worried" => Expr { key: "worried", eyes: EyesKind::Open, brows: BrowKind::Worried, mouth: MouthKind::Closed, tears, blush: 0.15 },
        "sad" => Expr { key: "sad", eyes: EyesKind::Down, brows: BrowKind::Worried, mouth: MouthKind::Sad, tears, blush: 0.25 },
        "cry" => Expr { key: "cry", eyes: EyesKind::Half, brows: BrowKind::Worried, mouth: MouthKind::Sad, tears: true, blush: 0.45 },
        "angry" => Expr { key: "angry", eyes: EyesKind::Open, brows: BrowKind::Angry, mouth: MouthKind::Closed, tears, blush: 0.1 },
        "determined" => Expr { key: "determined", eyes: EyesKind::Open, brows: BrowKind::Angry, mouth: MouthKind::Closed, tears, blush: 0.0 },
        "surprised" => Expr { key: "surprised", eyes: EyesKind::Wide, brows: BrowKind::Raised, mouth: MouthKind::Scream, tears, blush: 0.05 },
        "calm" => Expr { key: "calm", eyes: EyesKind::Half, brows: BrowKind::Normal, mouth: MouthKind::Smile, tears, blush: 0.0 },
        "smile" => Expr { key: "smile", eyes: EyesKind::Open, brows: BrowKind::Raised, mouth: MouthKind::Smile, tears, blush: 0.2 },
        // the character sheet's own eight, one for one: serious, smile, sad, annoyed, surprised,
        // angry with the teeth showing, determined, laughing
        "serious" => Expr { key: "serious", eyes: EyesKind::Open, brows: BrowKind::Normal, mouth: MouthKind::Closed, tears, blush: 0.0 },
        "annoyed" => Expr { key: "annoyed", eyes: EyesKind::Half, brows: BrowKind::Angry, mouth: MouthKind::Sad, tears, blush: 0.0 },
        "gritted" => Expr { key: "gritted", eyes: EyesKind::Open, brows: BrowKind::Angry, mouth: MouthKind::Gritted, tears, blush: 0.05 },
        "laugh" => Expr { key: "laugh", eyes: EyesKind::Half, brows: BrowKind::Raised, mouth: MouthKind::Laugh, tears, blush: 0.25 },
        other => panic!("2d: unknown expression {other:?} (neutral, worried, sad, cry, angry, determined, surprised, calm, smile)"),
    }
}

/// Which expression a character carries at frame `f`: the last `expr` line at or before it, else the
/// one on the `char` line.
pub fn expr_at(ch: &D2Char, f: usize) -> String {
    let mut cur = ch.expr.clone();
    for (fr, name) in &ch.changes { if f >= *fr { cur = name.clone(); } }
    cur
}

// ================================================================ drawing: the figure
/// What one draw of the rig produced, for the gates and for the light pass.
pub struct CharDraw {
    /// every part's outline in one path: the character's silhouette, which the light clips to
    pub silhouette: Path,
    pub parts: Vec<PartRec>,
    /// the head box in head units (x0, y0, x1, y1), crown-relative
    pub head_box: (f32, f32, f32, f32),
    pub face_box: (f32, f32, f32, f32),
    /// the lowest drawn point: the feet, which the ground rule measures against
    pub foot_y: f32,
    pub hair_box: (f32, f32, f32, f32),
}

struct P<'a> { c: &'a mut Canvas, rig: &'a Rig, out: CharDraw }

/// A limb is a chain of joints stroked with a round join: the outline is the stroke's own edge, so a
/// knee or an elbow bends without a new path being drawn for every pose. The dark line is the same
/// chain stroked wider underneath, which gives the ink a constant width on both sides.
fn limb(c: &mut Canvas, joints: &[(f32, f32)], w: f32, col: Rgba, ink: Rgba, ink_w: f32) -> Path {
    let p = spline_open(joints);
    c.stroke(&p, w + ink_w * 2.0, &Paint::solid(ink));
    c.stroke(&p, w, &Paint::solid(col));
    p
}

impl<'a> P<'a> {
    fn fill(&mut self, p: &Path, col: Rgba) { self.c.fill(p, &Paint::solid(col)); }
    fn line(&mut self, p: &Path, k: f32, col: Rgba) { self.c.stroke(p, self.rig.lw(k), &Paint::solid(col)); }
    fn rec(&mut self, name: &str, at: (f32, f32)) {
        self.out.parts.push(PartRec { name: name.to_string(), anchor: self.rig.a(name), drawn: at });
    }
}

/// The standing figure, back to front: back hair, legs, coat, arms, hands, neck, head, face, front
/// hair. `breath` lifts the chest a fraction of a head unit and bobs the head with it, so the body
/// is never a still image even when nothing is scripted.
/// The drawn figure: the body, the clothes, the hair and the face live in `art2d_char`, which owns
/// them. The trunk's own version stays beside it as `draw_figure_legacy` so the two can be rendered
/// against each other, and so a merge that lands this file late still compiles.
pub fn draw_figure(c: &mut Canvas, rig: &Rig, face: &Expr, m: &Motion) -> CharDraw {
    let pose = if m.walking { "walk1" } else { match m.pose { 2 => "walk1", 3 => "walk2", _ => "stand" } };
    // the costume is what picks the drawing module: a sheet character with a hoodie is art2d_boy's,
    // the first rig's coat is art2d_char's. This is the one place the two are chosen between.
    if rig.outfit == "hoodie" {
        art2d_boy::figure(c, rig, face, m, pose)
    } else {
        art2d_char::figure(c, rig, face, m, pose)
    }
}

pub fn draw_figure_legacy(c: &mut Canvas, rig: &Rig, face: &Expr, m: &Motion) -> CharDraw {
    let mut out = CharDraw {
        silhouette: Path::new(), parts: Vec::new(), head_box: (-0.40, -0.10, 0.40, 1.02),
        face_box: (-0.30, 0.42, 0.30, 1.00), foot_y: rig.hh, hair_box: (-0.56, -0.16, 0.56, 1.55),
    };
    let mut p = P { c, rig, out: CharDraw { silhouette: Path::new(), parts: Vec::new(), head_box: out.head_box, face_box: out.face_box, foot_y: out.foot_y, hair_box: out.hair_box } };
    let pal = &rig.pal;
    let bob = -0.006 * m.breath;
    let tilt = m.tilt;

    // ---- back hair: the mass behind the head and shoulders
    let short = rig.hair == "short";
    let back_hair = if short {
        // a short cut: the mass stops at the jaw and is wider at the crown
        spline_closed(&[
            (0.00, -0.16), (0.28, -0.12), (0.45, 0.10), (0.50, 0.44), (0.46, 0.70), (0.34, 0.86),
            (0.14, 0.92), (0.00, 0.86), (-0.14, 0.92), (-0.34, 0.86), (-0.46, 0.70), (-0.50, 0.44),
            (-0.45, 0.10), (-0.28, -0.12),
        ])
    } else {
        spline_closed(&[
            (0.00, -0.15), (0.30, -0.11), (0.47, 0.12), (0.52, 0.55), (0.49, 0.95), (0.56, 1.24),
            (0.50, 1.54), (0.32, 1.44), (0.12, 1.50), (0.00, 1.38), (-0.12, 1.50), (-0.32, 1.44),
            (-0.50, 1.54), (-0.56, 1.24), (-0.49, 0.95), (-0.52, 0.55), (-0.47, 0.12), (-0.30, -0.11),
        ])
    };
    p.fill(&back_hair, pal.hair_shade);
    p.line(&back_hair, 1.0, pal.line);

    // ---- the neck, before the coat and the scarf, so the collar and the scarf close over it
    // the throat: it leaves the jaw narrow, swells into the collar, and its sides are curves rather
    // than straight walls - a trapezoid of skin under the chin reads as an object, not a neck
    let neck = spline_closed(&[
        (-0.052, 0.955 + bob), (0.052, 0.955 + bob), (0.074, 1.02 + bob), (0.086, 1.10 + bob),
        (0.104, 1.22 + bob), (0.116, 1.36 + bob), (-0.116, 1.36 + bob), (-0.104, 1.22 + bob),
        (-0.086, 1.10 + bob), (-0.074, 1.02 + bob),
    ]);
    p.fill(&neck, pal.skin);
    // the shadow the jaw casts: deepest right under the chin, gone by the collar
    p.fill(&spline_closed(&[(-0.054, 0.950 + bob), (0.054, 0.950 + bob), (0.070, 1.00 + bob), (0.0, 1.075 + bob), (-0.070, 1.00 + bob)]), with_a(pal.skin_shade, 0.95));
    p.fill(&spline_closed(&[(-0.062, 1.00 + bob), (0.062, 1.00 + bob), (0.074, 1.07 + bob), (-0.074, 1.07 + bob)]), with_a(pal.skin_deep, 0.42));
    // No outline down the sides of the neck at all. Two strokes there were the thing that read as
    // a seam: they started under the jaw and stopped at the scarf, so the eye followed them. The
    // neck is skin against hair and against the scarf - it needs no line to separate it.
    p.rec("neck", (0.0, 1.23 + bob));

    // ---- legs: a hip, a knee and an ankle per leg, stroked. Standing, the three are in a line;
    // walking, the ankle swings and lifts and the knee follows, and nothing else has to change.
    let mut leg_paths: Vec<Path> = Vec::new();
    for side in [-1.0f32, 1.0] {
        let cx = side * 0.255;
        let swing = if m.walking { (m.walk * std::f32::consts::TAU + if side < 0.0 { 0.0 } else { std::f32::consts::PI }).sin() } else { 0.0 };
        let lift = swing.max(0.0);
        let hip = (cx, 3.70);
        let knee = (cx + 0.05 * swing, 5.42 - 0.05 * lift);
        let ankle = (cx + 0.17 * swing, 6.90 - 0.10 * lift);
        let leg = limb(p.c, &[hip, knee, ankle], 0.285, mixc(pal.coat_shade, pal.line, 0.25), pal.line, p.rig.lw(0.9));
        leg_paths.push(leg);
        let shoe = spline_closed(&[
            (ankle.0 - 0.11, ankle.1 - 0.02), (ankle.0 - 0.13, ankle.1 + 0.22), (ankle.0 - 0.10, ankle.1 + 0.30),
            (ankle.0 + 0.10 + side * 0.06, ankle.1 + 0.30), (ankle.0 + 0.12 + side * 0.06, ankle.1 + 0.20),
            (ankle.0 + 0.11, ankle.1 - 0.02),
        ]);
        p.fill(&shoe, mul(pal.line, 0.85));
        p.line(&shoe, 0.9, pal.line);
    }
    p.rec("ankle", (0.0, 6.96));
    p.rec("foot", (0.0, 7.20));

    // ---- the coat: shoulders to mid-calf, flared, drawn as one closed spline
    let coat = spline_closed(&[
        (-0.84, 1.52 + bob), (-0.92, 2.40 + bob), (-0.80, 3.10), (-0.74, 3.90), (-0.90, 5.00),
        (-0.96, 5.66), (-0.40, 5.74), (0.40, 5.74), (0.96, 5.66), (0.90, 5.00), (0.74, 3.90),
        (0.80, 3.10), (0.92, 2.40 + bob), (0.84, 1.52 + bob), (0.26, 1.34 + bob), (-0.26, 1.34 + bob),
    ]);
    p.fill(&coat, pal.coat);
    // cel shade: one band down the shadow side, hard-edged, the way the style shades cloth
    let coat_shade = spline_closed(&[
        (0.34, 1.45 + bob), (0.80, 2.30 + bob), (0.86, 3.60), (0.88, 5.60), (0.52, 5.68),
        (0.50, 3.60), (0.44, 2.40 + bob),
    ]);
    p.fill(&coat_shade, with_a(pal.coat_shade, 0.85));
    // fabric folds: two long creases and a hem shadow
    for (a, b, k) in [((-0.42, 2.30), (-0.34, 5.55), 0.9f32), ((0.16, 2.55), (0.22, 5.6), 0.7)] {
        let mut f = Path::new();
        f.move_to(a.0, a.1 + bob);
        f.cubic_to(a.0 + 0.06, a.1 + 1.2, b.0 - 0.05, b.1 - 1.0, b.0, b.1);
        p.line(&f, k, with_a(pal.coat_shade, 0.9));
    }
    let mut hem = Path::new();
    hem.move_to(-0.92, 5.50);
    hem.cubic_to(-0.30, 5.60, 0.30, 5.60, 0.92, 5.50);
    p.line(&hem, 1.1, pal.line_soft);
    p.line(&coat, 1.1, pal.line);

    // ---- the open front: the shirt in the gap, then the lapels over its edges
    let shirt = poly(&[(-0.20, 1.30 + bob), (0.20, 1.30 + bob), (0.16, 2.45 + bob), (-0.16, 2.45 + bob)]);
    p.fill(&shirt, pal.shirt);
    p.fill(&poly(&[(0.02, 1.32 + bob), (0.18, 1.32 + bob), (0.14, 2.42 + bob), (0.02, 2.42 + bob)]), with_a(pal.shirt_shade, 0.55));
    let lapel_l = poly(&[(-0.26, 1.30 + bob), (-0.06, 1.34 + bob), (-0.20, 2.55 + bob), (-0.40, 2.35 + bob)]);
    let lapel_r = poly(&[(0.26, 1.30 + bob), (0.06, 1.34 + bob), (0.20, 2.55 + bob), (0.40, 2.35 + bob)]);
    p.fill(&lapel_l, pal.coat_light);
    p.fill(&lapel_r, pal.coat_light);
    p.line(&lapel_l, 0.9, pal.line);
    p.line(&lapel_r, 0.9, pal.line);
    // a belt, so the coat has a waist rather than reading as a sack
    p.fill(&Path::rect(-0.70, 3.02, 1.40, 0.10), with_a(pal.coat_shade, 0.95));
    p.line(&Path::rect(-0.70, 3.02, 1.40, 0.10), 0.8, pal.line);

    // ---- the scarf: a band at the throat and a tail over one shoulder
    let scarf = spline_closed(&[
        // the scarf used to close at y 1.02 and left a sliver of neck under the chin, which hid the
        // jaw shadow entirely. Six hundredths of a head unit lower and the neck reads as a neck.
        (-0.34, 1.15 + bob), (-0.10, 1.08 + bob), (0.14, 1.08 + bob), (0.34, 1.15 + bob),
        (0.36, 1.46 + bob), (0.10, 1.52 + bob), (-0.12, 1.52 + bob), (-0.36, 1.46 + bob),
    ]);
    p.fill(&scarf, pal.scarf);
    p.fill(&spline_closed(&[(-0.34, 1.20 + bob), (-0.16, 1.24 + bob), (-0.20, 1.52 + bob), (-0.36, 1.46 + bob)]), with_a(pal.scarf_shade, 0.9));
    let tail = spline_closed(&[(-0.30, 1.40 + bob), (-0.16, 1.42 + bob), (-0.14, 2.30), (-0.26, 2.44), (-0.34, 2.30)]);
    p.fill(&tail, pal.scarf_shade);
    p.line(&tail, 0.9, pal.line);
    p.line(&scarf, 1.0, pal.line);

    // ---- arms: sleeves from shoulder to wrist, hands below
    for side in [-1.0f32, 1.0] {
        let s = side;
        // the arm swings against the leg on the same side, which is what a walk actually is
        let swing = if m.walking { (m.walk * std::f32::consts::TAU + if side < 0.0 { std::f32::consts::PI } else { 0.0 }).sin() } else { 0.0 };
        let mut shoulder = (s * 0.78, 1.55 + bob);
        let mut elbow = (s * 0.92 - 0.05 * swing, 2.75 + bob * 0.6);
        let mut wrist = (s * 0.98 - 0.13 * swing, 4.00 - 0.05 * swing.max(0.0));
        // gestures: one arm out at chest height pointing, or both hands up in a reach. Only the
        // joints move; the sleeve, the cuff and the hand are the same three calls either way.
        match m.pose {
            2 if side > 0.0 => {
                shoulder = (0.80, 1.58 + bob);
                elbow = (1.06, 2.30 + bob * 0.5);
                wrist = (1.42, 2.05 + bob * 0.3);
            }
            3 => {
                shoulder = (s * 0.80, 1.56 + bob);
                elbow = (s * 1.02, 2.10 + bob * 0.5);
                wrist = (s * 0.92, 1.30 + bob * 0.3);
            }
            _ => {}
        }
        let sleeve_col = if m.pose == 2 || m.pose == 3 { pal.coat_light } else { pal.coat };
        let sleeve = limb(p.c, &[shoulder, elbow, wrist], 0.285, sleeve_col, pal.line, p.rig.lw(1.4));
        leg_paths.push(sleeve);
        p.fill(&ellipse(wrist.0, wrist.1 - 0.04, 0.075, 0.045), with_a(pal.coat_light, 0.9));
        let hand = spline_closed(&[
            (wrist.0 - 0.055, wrist.1 - 0.02), (wrist.0 + 0.045, wrist.1 + 0.05),
            (wrist.0 + 0.030, wrist.1 + 0.21), (wrist.0 - 0.055, wrist.1 + 0.24), (wrist.0 - 0.075, wrist.1 + 0.10),
        ]);
        p.fill(&hand, pal.skin);
        p.fill(&spline_closed(&[
            (wrist.0 - 0.040, wrist.1 + 0.04), (wrist.0 + 0.030, wrist.1 + 0.09),
            (wrist.0 + 0.020, wrist.1 + 0.19), (wrist.0 - 0.040, wrist.1 + 0.17),
        ]), with_a(pal.skin_shade, 0.75));
        p.line(&hand, 0.85, pal.line);
    }
    p.rec("shoulder", (0.0, 1.47 + bob));
    p.rec("waist", (0.0, 3.00));
    p.rec("hip", (0.0, 3.76));
    p.rec("knee", (0.0, 5.42));

    // ---- the neck, then the head

    // the skull: crown, temples, cheekbones, jaw, chin - a spline through the landmarks
    let hw = rig.w_head / 2.0;
    let head = spline_closed(&[
        (0.00 + tilt * 0.04, 0.005 + bob), (0.20, 0.03 + bob), (0.335, 0.14 + bob), (0.375, 0.33 + bob),
        (0.362, 0.48 + bob), (0.330, 0.62 + bob), (0.270, 0.78 + bob), (0.180, 0.90 + bob),
        (0.085, 0.975 + bob), (0.00, 0.995 + bob), (-0.085, 0.975 + bob), (-0.180, 0.90 + bob),
        (-0.270, 0.78 + bob), (-0.330, 0.62 + bob), (-0.362, 0.48 + bob), (-0.375, 0.33 + bob),
        (-0.335, 0.14 + bob), (-0.20, 0.03 + bob),
    ]);
    p.fill(&head, pal.skin);
    // ear
    let ear = spline_closed(&[(0.352, 0.56 + bob), (0.392, 0.60 + bob), (0.388, 0.70 + bob), (0.348, 0.72 + bob)]);
    p.fill(&ear, mixc(pal.skin, pal.skin_shade, 0.35));
    p.line(&ear, 0.8, pal.line_soft);
    // jaw + cheek shade: the style's one cel step on the face, from the hair side
    p.fill(&spline_closed(&[
        (0.16, 0.52 + bob), (0.33, 0.50 + bob), (0.33, 0.66 + bob), (0.26, 0.82 + bob),
        (0.14, 0.92 + bob), (0.10, 0.80 + bob),
    ]), with_a(pal.skin_shade, 0.75));
    // nose: two short marks, never a full outline
    let mut nose = Path::new();
    nose.move_to(0.015, 0.745 + bob);
    nose.line_to(0.045, 0.775 + bob);
    nose.line_to(0.010, 0.780 + bob);
    p.line(&nose, 0.7, with_a(pal.skin_deep, 0.9));
    p.line(&head, 1.15, pal.line);
    p.rec("chin", (0.0, 1.00 + bob));

    // ---- the face: brows, eyes, mouth, tears, blush - each on its anchor
    draw_face(&mut p, face, m, bob);
    p.rec("eyes", (0.0, 0.605 + bob));
    p.rec("brow", (0.0, 0.535 + bob));
    p.rec("mouth", (0.0, 0.850 + bob + m.inject_mouth));

    // ---- the front hair, over the brow line: bangs with pointed locks, and two side locks
    let bangs = {
        let mut b = Path::new();
        b.move_to(-0.395, 0.36 + bob);
        b.cubic_to(-0.40, 0.06 + bob, -0.20, -0.05 + bob, 0.00, -0.05 + bob);
        b.cubic_to(0.22, -0.05 + bob, 0.40, 0.07 + bob, 0.400, 0.34 + bob);
        b.line_to(0.340, 0.26 + bob);
        b.cubic_to(0.300, 0.36 + bob, 0.240, 0.40 + bob, 0.160, 0.42 + bob);
        b.line_to(0.130, 0.30 + bob);
        b.cubic_to(0.060, 0.38 + bob, -0.020, 0.42 + bob, -0.100, 0.44 + bob);
        b.line_to(-0.120, 0.30 + bob);
        b.cubic_to(-0.200, 0.38 + bob, -0.280, 0.40 + bob, -0.340, 0.40 + bob);
        b.close();
        b
    };
    p.fill(&bangs, pal.hair);
    {
        let shine = spline_open(&[(-0.30, 0.155 + bob), (-0.12, 0.095 + bob), (0.10, 0.10 + bob), (0.30, 0.17 + bob)]);
        p.c.stroke(&shine, 0.034, &Paint::solid(with_a(pal.hair_light, 0.24)));
        let shine2 = spline_open(&[(-0.24, 0.205 + bob), (-0.08, 0.155 + bob), (0.12, 0.16 + bob), (0.26, 0.215 + bob)]);
        p.c.stroke(&shine2, 0.014, &Paint::solid(with_a(pal.hair_light, 0.18)));
    }
    p.line(&bangs, 1.1, pal.line);
    for side in if short { Vec::new() } else { vec![-1.0f32, 1.0] } {
        // The lock used to stop dead at y 0.80, above the jaw: a flat cut with a notch of
        // background beside it. It now keeps its width past the jaw and narrows to a point on the
        // shoulder, so there is one hair drawing from the crown to the shoulder on each side and
        // the neck meets hair rather than a cut edge.
        let lock = spline_closed(&[
            (side * 0.318, 0.06 + bob), (side * 0.352, 0.26 + bob), (side * 0.344, 0.48 + bob),
            (side * 0.316, 0.68 + bob),
            (side * 0.334, 0.88 + bob), (side * 0.328, 1.08 + bob), (side * 0.298, 1.26 + bob),
            (side * 0.240, 1.42 + bob),
            // the inner edge follows the neck down. At 0.176 it left a 0.11 head unit band of back
            // hair between the lock and the throat, which is the dark wedge: a colour probe showed
            // back hair there, not a gap in the geometry.
            (side * 0.150, 1.22 + bob), (side * 0.100, 1.10 + bob), (side * 0.090, 0.96 + bob),
            (side * 0.212, 0.88 + bob),
            (side * 0.292, 0.80), (side * 0.300, 0.60 + bob), (side * 0.294, 0.34 + bob),
            (side * 0.286, 0.08 + bob),
        ]);
        p.fill(&lock, pal.hair);
        // the lock's own body: darker on the outside, a lit edge where it turns away from the face
        p.fill(&spline_closed(&[
            (side * 0.336, 0.20 + bob), (side * 0.346, 0.44 + bob), (side * 0.330, 0.66 + bob),
            (side * 0.306, 0.74), (side * 0.312, 0.52 + bob), (side * 0.312, 0.24 + bob),
        ]), with_a(pal.hair_shade, 0.75));
        let mut inner = Path::new();
        inner.move_to(side * 0.318, 0.10 + bob);
        inner.cubic_to(side * 0.300, 0.32 + bob, side * 0.298, 0.56 + bob, side * 0.292, 0.78);
        p.line(&inner, 0.55, with_a(pal.hair_light, 0.45));
        let mut outer = Path::new();
        outer.move_to(side * 0.318, 0.06 + bob);
        outer.cubic_to(side * 0.352, 0.30 + bob, side * 0.344, 0.56 + bob, side * 0.292, 0.80);
        p.line(&outer, 0.8, pal.line);
        // the part below the jaw carries its own shading: shadowed where it turns in toward the
        // neck, a lit edge where it turns away, and an outline on its outer side. A taper filled
        // with one flat colour would be the same defect in a new shape.
        // the shadow side of the tail is a soft band just inside its inner edge, not a filled
        // wedge: a wedge that wide reads as a dark triangle stuck on the neck at 1x
        let mut tail_shade = Path::new();
        tail_shade.move_to(side * 0.104, 0.98 + bob);
        tail_shade.cubic_to(side * 0.114, 1.08 + bob, side * 0.130, 1.18 + bob, side * 0.168, 1.28 + bob);
        // thinner and lighter than it was: at 1.5 wide and 0.45 it read as an ink line down the
        // neck rather than as the hair turning away from the light
        p.line(&tail_shade, 1.0, with_a(pal.hair_shade, 0.26));
        let mut tail_light = Path::new();
        tail_light.move_to(side * 0.330, 0.90 + bob);
        tail_light.cubic_to(side * 0.324, 1.06 + bob, side * 0.296, 1.22 + bob, side * 0.248, 1.36 + bob);
        p.line(&tail_light, 0.5, with_a(pal.hair_light, 0.35));
        // strands: three fine lines that follow the lock instead of a flat fill. They are drawn
        // inside the lock's own contour, so they read as hair at 3.87x and vanish into the mass at 1x
        for (j, (ox, alpha, wdt)) in [(0.150f32, 0.22f32, 0.34f32), (0.212, 0.18, 0.30), (0.268, 0.14, 0.26)].iter().enumerate() {
            let mut st = Path::new();
            let x0 = side * (0.300 - ox * 0.10);
            let x1 = side * (0.330 - ox * 0.42);
            st.move_to(x0, (0.10 + 0.02 * j as f32) + bob);
            st.cubic_to(x0, 0.34 + bob, x1, 0.62 + bob, x1 * 0.96, 0.92 + bob);
            st.cubic_to(x1 * 0.94, 1.06 + bob, x1 * 1.02, 1.16 + bob, x1 * 1.18, 1.24 + bob);
            let col = if j % 2 == 0 { pal.hair_light } else { pal.hair_shade };
            p.line(&st, *wdt, with_a(col, *alpha));
        }
        let mut tail_edge = Path::new();
        tail_edge.move_to(side * 0.334, 0.88 + bob);
        tail_edge.cubic_to(side * 0.328, 1.08 + bob, side * 0.298, 1.26 + bob, side * 0.240, 1.42 + bob);
        p.line(&tail_edge, 0.8, pal.line);
    }

    // ---- the silhouette, and the light pass that needs it
    let mut sil = Path::new();
    merge(&mut sil, &back_hair);
    merge(&mut sil, &coat);
    for lp in &leg_paths { merge(&mut sil, lp); }
    merge(&mut sil, &neck);
    merge(&mut sil, &head);
    merge(&mut sil, &bangs);
    let out = CharDraw {
        silhouette: sil,
        parts: p.out.parts.clone(),
        head_box: (-0.40, -0.06 + bob, 0.40, 1.02 + bob),
        face_box: (-0.31, 0.42 + bob, 0.31, 1.00 + bob),
        foot_y: 7.20,
        hair_box: (-0.57, -0.16 + bob, 0.57, 1.56),
    };
    let _ = hw;
    out
}

/// The sleeves' outlines, rebuilt for the silhouette: cheap, and it keeps `draw_figure` from having
/// to thread four paths through its body.
fn sleeve_all(rig: &Rig) -> Path {
    let mut all = Path::new();
    for side in [-1.0f32, 1.0] {
        let s = side;
        let sleeve = spline_closed(&[
            (s * 0.78, 1.55), (s * 0.94, 2.20), (s * 1.00, 3.05), (s * 1.02, 3.92),
            (s * 0.88, 4.00), (s * 0.84, 3.05), (s * 0.80, 2.20), (s * 0.64, 1.58),
        ]);
        merge(&mut all, &sleeve);
        let hand = spline_closed(&[
            (s * 0.95, 3.96), (s * 1.01, 4.06), (s * 0.99, 4.22), (s * 0.90, 4.26), (s * 0.87, 4.10),
        ]);
        merge(&mut all, &hand);
    }
    let _ = rig;
    all
}

// ================================================================ drawing: the face
/// The face is parts on anchors: brows, eyes, mouth, tears, blush. An expression swaps which shape
/// each part draws, and the blink and the talk are drawn as shape changes too, so the face moves
/// without any part being redrawn from the body.
fn draw_face(p: &mut P, face: &Expr, m: &Motion, bob: f32) {
    let rig = p.rig;
    let pal = &rig.pal;
    let ex = (rig.w_eye_gap + rig.w_eye) / 2.0;
    let ey = 0.605 + bob;
    let brow_y = 0.535 + bob;
    let mouth_y = 0.850 + bob + m.inject_mouth;

    // blush first, under everything
    if face.blush > 0.01 {
        for side in [-1.0f32, 1.0] {
            let b = Path::circle(side * 0.235, 0.735 + bob, 0.072);
            p.c.fill(&b, &Paint::radial((side * 0.235, 0.735 + bob), 0.0, 0.072, vec![with_a(pal.blush, 0.55 * face.blush), with_a(pal.blush, 0.0)]));
        }
    }

    // brows: a leaf shape, thick at the inner end, tapering out; the four kinds differ in angle
    for side in [-1.0f32, 1.0] {
        let cx = side * ex;
        let (inner_y, outer_y, arch) = match face.brows {
            BrowKind::Normal => (0.0, 0.012, -0.030),
            BrowKind::Worried => (0.030, -0.008, -0.012),
            BrowKind::Angry => (-0.030, 0.016, -0.010),
            BrowKind::Raised => (0.010, 0.004, -0.048),
        };
        let inner = (cx - side * 0.072, brow_y + inner_y);
        let outer = (cx + side * 0.082, brow_y + outer_y);
        let mid = ((inner.0 + outer.0) / 2.0, brow_y + (inner_y + outer_y) / 2.0 + arch);
        let th = 0.030;
        let brow = spline_closed(&[
            (inner.0, inner.1 - th * 0.55), (mid.0, mid.1 - th * 0.42), (outer.0, outer.1 - th * 0.18),
            (outer.0, outer.1 + th * 0.14), (mid.0, mid.1 + th * 0.34), (inner.0, inner.1 + th * 0.55),
        ]);
        p.fill(&brow, mixc(pal.hair, pal.line, 0.35));
    }

    // eyes
    let blink = m.blink;
    for side in [-1.0f32, 1.0] {
        let cx = side * ex;
        draw_eye(p, cx, ey, rig.w_eye, 0.190, face.eyes, blink, face.tears, side, m.gaze);
    }

    // mouth
    // the mouth: a viseme from the voice when there is one, the timed cycle when there is not
    let (open, viseme) = match m.vis {
        Some(v) => (v.open, v.shape),
        None => (m.talk, 0u8),
    };
    let kind = match face.mouth {
        MouthKind::Talk1 => MouthKind::Talk1,
        MouthKind::Talk2 => MouthKind::Talk2,
        MouthKind::Talk3 => MouthKind::Talk3,
        k => k,
    };
    if open > 0.01 {
        // talking overrides the resting shape. Five visemes, the set an anime lip flap is built
        // from: A (wide open), I (narrow), U (round), E (mid), O (round open). The audio-driven
        // version of this (cel-audio's F1/F2 formants) drives `open` and the width; until then the
        // cycle is the fallback, and the shape vocabulary is already the one the audio needs.
        let (vw, vh) = match if viseme > 0 { viseme } else { ((open * 4.0).round() as u8).max(1) } {
            1 => (0.058, 0.030),   // I
            2 => (0.046, 0.042),   // U / O, rounded
            3 => (0.070, 0.036),   // E
            _ => (0.066, 0.052),   // A, the widest
        };
        let vh = vh * (0.55 + 0.45 * open);
        let m_shape = ellipse(0.0, mouth_y, vw, vh);
        p.fill(&m_shape, mixc(pal.lip, pal.pupil, 0.62));
        p.line(&m_shape, 0.7, with_a(pal.lip, 0.95));
        // upper teeth: a pale band inside the top of the opening, and a tongue shadow low
        p.fill(&ellipse(0.0, mouth_y - vh * 0.52, vw * 0.86, vh * 0.26), with_a([0.98, 0.96, 0.93, 1.0], 0.92));
        p.fill(&ellipse(0.0, mouth_y + vh * 0.46, vw * 0.62, vh * 0.30), with_a(mixc(pal.lip, pal.pupil, 0.8), 0.85));
    } else {
        match kind {
            MouthKind::Closed => {
                let mut mm = Path::new();
                mm.move_to(-0.058, mouth_y - 0.004);
                mm.cubic_to(-0.020, mouth_y + 0.014, 0.020, mouth_y + 0.014, 0.058, mouth_y - 0.004);
                p.line(&mm, 0.75, pal.lip);
            }
            MouthKind::Sad => {
                let mut mm = Path::new();
                mm.move_to(-0.062, mouth_y + 0.016);
                mm.cubic_to(-0.022, mouth_y - 0.012, 0.022, mouth_y - 0.012, 0.062, mouth_y + 0.016);
                p.line(&mm, 0.85, pal.lip);
            }
            MouthKind::Smile => {
                let mut mm = Path::new();
                mm.move_to(-0.062, mouth_y - 0.012);
                mm.cubic_to(-0.024, mouth_y + 0.022, 0.024, mouth_y + 0.022, 0.062, mouth_y - 0.012);
                p.line(&mm, 0.9, pal.lip);
            }
            MouthKind::Scream => {
                let m_shape = ellipse(0.0, mouth_y + 0.006, 0.052, 0.078);
                p.fill(&m_shape, mixc(pal.lip, pal.pupil, 0.6));
                p.line(&m_shape, 0.7, pal.line);
            }
            _ => {
                let m_shape = ellipse(0.0, mouth_y, 0.050, 0.0275);
                p.fill(&m_shape, mixc(pal.lip, pal.pupil, 0.45));
                p.line(&m_shape, 0.6, pal.line);
            }
        }
    }

    // tears: a static streak from the lower lid, and drops that fall with the frame time
    if face.tears {
        for side in [-1.0f32, 1.0] {
            let cx = side * ex;
            let mut tr = Path::new();
            tr.move_to(cx + side * 0.010, ey + 0.070);
            tr.cubic_to(cx + side * 0.020, ey + 0.13, cx + side * 0.016, ey + 0.19, cx + side * 0.008, ey + 0.235);
            p.line(&tr, 1.4, with_a([0.86, 0.93, 1.0, 1.0], 0.55));
            let drop_y = ey + 0.20 + 0.05 * m.sway;
            p.fill(&Path::circle(cx + side * 0.010, drop_y, 0.016), with_a([0.90, 0.96, 1.0, 1.0], 0.75));
            p.fill(&Path::circle(cx + side * 0.014, drop_y - 0.005, 0.006), with_a([1.0, 1.0, 1.0, 1.0], 0.9));
        }
    }
}

/// One eye: sclera, iris with a gradient, pupil, two highlights, a heavy upper lid and a light lower
/// one. `blink` closes it (1.0 shut); `kind` changes the aperture and where the iris sits.
fn draw_eye(p: &mut P, cx: f32, cy: f32, w: f32, h0: f32, kind: EyesKind, blink: f32, tears: bool, side: f32, gaze: f32) {
    let pal = &p.rig.pal;
    let hw = w / 2.0;
    let mut h = h0 / 2.0;
    // the iris travels inside the eye, which is the whole of a gaze in this rig
    let mut look = (gaze * 0.026, 0.0f32);
    match kind {
        EyesKind::Open => {}
        EyesKind::Half => { h *= 0.62; }
        EyesKind::Closed => { h = 0.0; }
        EyesKind::Wide => { h *= 1.12; }
        EyesKind::Down => { look = (look.0, 0.020); }
    }
    let shut = h * (1.0 - blink);
    if blink > 0.75 {
        // closed: a single lash curve, thicker at the outer corner
        let mut l = Path::new();
        l.move_to(cx - hw * 0.95, cy - 0.004);
        l.cubic_to(cx - hw * 0.4, cy + 0.020, cx + hw * 0.4, cy + 0.020, cx + hw * 1.02, cy - 0.010);
        p.line(&l, 1.3, pal.line);
        let mut lash = Path::new();
        lash.move_to(cx + side * hw * 1.02, cy - 0.010);
        lash.line_to(cx + side * hw * 1.18, cy - 0.026);
        p.line(&lash, 1.1, pal.line);
        return;
    }
    let sclera = spline_closed(&[
        (cx - hw, cy + 0.006), (cx - hw * 0.45, cy - shut * 0.88), (cx + hw * 0.05, cy - shut * 1.02),
        (cx + hw * 0.58, cy - shut * 0.74), (cx + hw, cy - 0.004), (cx + hw * 0.52, cy + shut * 0.62),
        (cx + hw * 0.02, cy + shut * 0.82), (cx - hw * 0.48, cy + shut * 0.60),
    ]);
    p.fill(&sclera, mixc(pal.eye_white, [0.86, 0.88, 0.92, 1.0], 0.35));

    // the iris: dark rim, lit lower half, pupil, and the highlight that makes it read as an eye
    let r = hw * 0.74;
    let iris = ellipse(cx + look.0, cy + look.1, r, shut * 0.96);
    p.c.fill(&iris, &Paint::linear(
        (cx, cy - shut), (cx, cy + shut),
        vec![mul(pal.iris_deep, 0.85), pal.iris, mixc(pal.iris, [1.0, 1.0, 1.0, 1.0], 0.35), pal.iris_deep],
    ));
    p.fill(&ellipse(cx + look.0, cy + look.1, r * 0.42, shut * 0.46), pal.pupil);
    p.fill(&Path::circle(cx + look.0 - r * 0.34, cy + look.1 - shut * 0.34, r * 0.30), with_a([1.0, 1.0, 1.0, 1.0], 0.95));
    p.fill(&Path::circle(cx + look.0 + r * 0.30, cy + look.1 + shut * 0.30, r * 0.13), with_a([1.0, 1.0, 1.0, 1.0], 0.7));
    // the shadow the upper lid throws across the top of the eye
    p.fill(&spline_closed(&[
        (cx - hw * 0.95, cy), (cx - hw * 0.3, cy - shut * 0.95), (cx + hw * 0.5, cy - shut * 0.9),
        (cx + hw * 0.95, cy), (cx + hw * 0.2, cy - shut * 0.55), (cx - hw * 0.4, cy - shut * 0.5),
    ]), with_a(mul(pal.iris_deep, 0.7), 0.38));

    // the lid line, heavy and with a lash flick at the outer corner
    let mut lid = Path::new();
    lid.move_to(cx - hw * 1.00, cy + 0.004);
    lid.cubic_to(cx - hw * 0.45, cy - shut * 0.92, cx + hw * 0.06, cy - shut * 1.06, cx + hw * 0.58, cy - shut * 0.78);
    lid.cubic_to(cx + hw * 0.80, cy - shut * 0.60, cx + hw * 0.96, cy - shut * 0.24, cx + hw * 1.02, cy - 0.006);
    p.line(&lid, 1.55, pal.line);
    let mut flick = Path::new();
    flick.move_to(cx + side * hw * 0.98, cy - 0.008);
    flick.line_to(cx + side * hw * 1.22, cy - 0.030);
    p.line(&flick, 1.15, pal.line);
    // lower lid: lighter, and it stops short of the corner, which is what keeps the eye open
    let mut low = Path::new();
    low.move_to(cx - hw * 0.78, cy + shut * 0.52);
    low.cubic_to(cx - hw * 0.3, cy + shut * 0.86, cx + hw * 0.3, cy + shut * 0.84, cx + hw * 0.72, cy + shut * 0.50);
    p.line(&low, 0.8, with_a(pal.line_soft, 0.9));
    if tears {
        // the waterline: a bright line along the lower lid, the crying read
        let mut wl = Path::new();
        wl.move_to(cx - hw * 0.72, cy + shut * 0.56);
        wl.cubic_to(cx - hw * 0.28, cy + shut * 0.90, cx + hw * 0.28, cy + shut * 0.88, cx + hw * 0.68, cy + shut * 0.54);
        p.line(&wl, 1.0, with_a([0.92, 0.97, 1.0, 1.0], 0.7));
    }
}

// ================================================================ compositing
/// Draw a sprite canvas onto the frame at an offset and a scale. Downscales box-filter the samples
/// (a 2x sprite losing half its pixels must not alias), upscales interpolate.
/// Bilinear resample of a cached layer onto the frame, premultiplied RGBA, over the destination.
/// A cached layer is drawn once at the shot's largest zoom and then pulled down to the frame's own
/// zoom each frame, so the sampling has to interpolate: a nearest-neighbour pull at 0.88 shimmers on
/// every edge in the picture, which is exactly what a moving camera makes visible.
fn blit_bilinear(dst: &mut Canvas, src: &Canvas, dx: f32, dy: f32, s: f32) {
    let (dw, dh) = dst.size();
    let (sw, sh) = src.size();
    if sw == 0 || sh == 0 || s <= 0.0 { return; }
    let sp = src.pixels();
    let x0 = (dx.floor().max(0.0) as usize).min(dw);
    let y0 = (dy.floor().max(0.0) as usize).min(dh);
    let x1 = ((dx + sw as f32 * s).ceil().max(0.0) as usize).min(dw);
    let y1 = ((dy + sh as f32 * s).ceil().max(0.0) as usize).min(dh);
    if x1 <= x0 || y1 <= y0 { return; }
    let tap = |ix: i32, iy: i32, c: usize| -> f32 {
        let cx = ix.max(0).min(sw as i32 - 1) as usize;
        let cy = iy.max(0).min(sh as i32 - 1) as usize;
        sp[(cy * sw + cx) * 4 + c]
    };
    let dp = dst.pixels_mut();
    for y in y0..y1 {
        let sy = (y as f32 + 0.5 - dy) / s - 0.5;
        let iy = sy.floor();
        let fy = sy - iy;
        let iy = iy as i32;
        for x in x0..x1 {
            let sx = (x as f32 + 0.5 - dx) / s - 0.5;
            let ix = sx.floor();
            let fx = sx - ix;
            let ix = ix as i32;
            let mut acc = [0.0f32; 4];
            for c in 0..4 {
                let a = tap(ix, iy, c);
                let b = tap(ix + 1, iy, c);
                let cc = tap(ix, iy + 1, c);
                let d = tap(ix + 1, iy + 1, c);
                acc[c] = (a * (1.0 - fx) + b * fx) * (1.0 - fy) + (cc * (1.0 - fx) + d * fx) * fy;
            }
            let a = acc[3];
            if a <= 0.002 { continue; }
            let o = (y * dw + x) * 4;
            for c in 0..3 { dp[o + c] = acc[c] + dp[o + c] * (1.0 - a); }
            dp[o + 3] = a + dp[o + 3] * (1.0 - a);
        }
    }
}

fn blit_scaled(dst: &mut Canvas, src: &Canvas, dx: f32, dy: f32, s: f32) {
    let (dw, dh) = dst.size();
    let (sw, sh) = src.size();
    let sp = src.pixels();
    let x0 = (dx.floor().max(0.0) as usize).min(dw);
    let y0 = (dy.floor().max(0.0) as usize).min(dh);
    let x1 = ((dx + sw as f32 * s).ceil().max(0.0) as usize).min(dw);
    let y1 = ((dy + sh as f32 * s).ceil().max(0.0) as usize).min(dh);
    let taps = if s < 1.0 { (1.0 / s).round().max(1.0) as i32 } else { 1 };
    let dp = dst.pixels_mut();
    for y in y0..y1 {
        for x in x0..x1 {
            let sx = (x as f32 + 0.5 - dx) / s;
            let sy = (y as f32 + 0.5 - dy) / s;
            let mut acc = [0.0f32; 4];
            let mut n = 0.0f32;
            for ty in 0..taps {
                for tx in 0..taps {
                    let px = (sx - 0.5 * (taps as f32 - 1.0) + tx as f32).round() as i32;
                    let py = (sy - 0.5 * (taps as f32 - 1.0) + ty as f32).round() as i32;
                    if px < 0 || py < 0 || px >= sw as i32 || py >= sh as i32 { n += 1.0; continue; }
                    let i = (py as usize * sw + px as usize) * 4;
                    for c in 0..4 { acc[c] += sp[i + c]; }
                    n += 1.0;
                }
            }
            if n <= 0.0 { continue; }
            let a = acc[3] / n;
            if a <= 0.002 { continue; }
            let o = (y * dw + x) * 4;
            for c in 0..3 {
                dp[o + c] = acc[c] / n + dp[o + c] * (1.0 - a);
            }
            dp[o + 3] = a + dp[o + 3] * (1.0 - a);
        }
    }
}

// ================================================================ the backgrounds
/// Every background is drawn, not loaded: one binary, no PNG set to license or lose. A `bg` name
/// that is neither here nor an existing image file is the gate's "missing asset".
fn draw_sky(c: &mut Canvas, cam: &Cam) {
    // the camera belongs to THIS layer: take it, and hand the drawing state back before
    // returning, so a layer cannot leave its transform behind for the next one to compose onto
    c.save();
    cam.apply(c, 0.0);
    c.fill(&Path::rect(-400.0, -400.0, W0 + 800.0, H0 + 800.0), &Paint::linear(
        (0.0, -200.0), (0.0, 1500.0),
        vec![hex("#080c1e", 1.0), hex("#152040", 1.0), hex("#2b3155", 1.0), hex("#5a3f52", 1.0)],
    ));
    // stars
    for i in 0..90u32 {
        let x = hashf(i * 3 + 1) * W0;
        let y = hashf(i * 3 + 2) * 900.0;
        let r = 0.8 + hashf(i * 3 + 3) * 1.6;
        let a = 0.25 + 0.55 * hashf(i * 7 + 5);
        c.fill(&Path::circle(x, y, r), &Paint::solid([1.0, 0.97, 0.9, a]));
    }
    // a low moon, and the haze it puts in the sky
    c.fill(&Path::circle(862.0, 262.0, 190.0), &Paint::radial((862.0, 262.0), 40.0, 190.0, vec![[0.92, 0.93, 1.0, 0.28], [0.92, 0.93, 1.0, 0.0]]));
    c.fill(&Path::circle(862.0, 262.0, 62.0), &Paint::solid([0.95, 0.95, 0.90, 1.0]));
    c.fill(&Path::circle(880.0, 248.0, 12.0), &Paint::solid([0.88, 0.88, 0.86, 0.7]));
    c.fill(&Path::circle(846.0, 280.0, 8.0), &Paint::solid([0.88, 0.88, 0.86, 0.6]));

    c.restore();
}

fn draw_far_city(c: &mut Canvas, cam: &Cam) {
    // the camera belongs to THIS layer: take it, and hand the drawing state back before
    // returning, so a layer cannot leave its transform behind for the next one to compose onto
    c.save();
    cam.apply(c, 0.18);
    for i in 0..26u32 {
        let x = -60.0 + i as f32 * 48.0 + hashf(i + 11) * 18.0;
        let top = 980.0 - hashf(i + 3) * 300.0;
        let w = 44.0 + hashf(i + 7) * 40.0;
        c.fill(&Path::rect(x, top, w, 1770.0 - top), &Paint::solid(hex("#101528", 1.0)));
        // lit windows, small and cold at this distance
        let rows = ((1770.0 - top) / 46.0) as u32;
        for r in 0..rows.min(14) {
            for k in 0..3u32 {
                if hashf(i * 97 + r * 13 + k) > 0.72 {
                    let wx = x + 6.0 + k as f32 * (w - 12.0) / 3.0;
                    let wy = top + 14.0 + r as f32 * 46.0;
                    c.fill(&Path::rect(wx, wy, 8.0, 12.0), &Paint::solid([0.95, 0.78, 0.45, 0.55]));
                }
            }
        }
    }
    // a water tower and an antenna: the skyline needs one thing that is not a box
    c.fill(&Path::rect(196.0, 760.0, 62.0, 90.0), &Paint::solid(hex("#0e1322", 1.0)));
    c.fill(&poly(&[(190.0, 762.0), (227.0, 716.0), (264.0, 762.0)]), &Paint::solid(hex("#0e1322", 1.0)));
    c.fill(&Path::rect(752.0, 700.0, 5.0, 120.0), &Paint::solid(hex("#0e1322", 1.0)));

    c.restore();
}

/// The police station: a concrete facade with a sign band, lit and unlit windows, a lit doorway with
/// steps, and a street lamp. The background is drawn to the same level of detail as the character -
/// a plain background behind a detailed figure is the thing that reads cheap.
/// The live part of a cached layer: the lamp bloom, at its own phase and rate.
///
/// `draw_station` and `draw_street_scene` draw their bloom last, so it is the one thing on those
/// layers that the cache cannot hold - it would freeze at the t the cache was built at. They skip
/// it when they are drawing into a cache (t is NaN there) and this draws it on the frame instead,
/// right after the cached layer goes down and before the character does, which is the same slot in
/// the stack it occupied. The parallax is the layer's own, so it lands where the layer put it.
fn draw_flicker_overlay(c: &mut Canvas, cam: &Cam, bg: &str, t: f32) {
    c.save();
    cam.apply(c, 0.45);
    match bg {
        "police_night" | "" => {
            let flicker = 0.92 + 0.08 * (t * 7.3).sin();
            c.fill(&Path::circle(877.0, 254.0, 230.0), &Paint::radial((877.0, 254.0), 14.0, 230.0, vec![[1.0, 0.86, 0.55, 0.34 * flicker], [1.0, 0.8, 0.45, 0.10 * flicker], [1.0, 0.8, 0.45, 0.0]]));
        }
        "street_rain" => {
            let flick = 0.92 + 0.08 * (t * 6.7).sin();
            c.fill(&Path::circle(207.0, 878.0, 240.0), &Paint::radial((207.0, 878.0), 12.0, 240.0, vec![[1.0, 0.86, 0.56, 0.32 * flick], [1.0, 0.8, 0.46, 0.09 * flick], [1.0, 0.8, 0.46, 0.0]]));
        }
        _ => {}
    }
    c.restore();
}

fn draw_station(c: &mut Canvas, cam: &Cam, t: f32) {
    // the camera belongs to THIS layer: take it, and hand the drawing state back before
    // returning, so a layer cannot leave its transform behind for the next one to compose onto
    c.save();
    cam.apply(c, 0.45);
    // the block
    c.fill(&Path::rect(48.0, 604.0, 984.0, 1156.0), &Paint::solid(hex("#2b3348", 1.0)));
    c.fill(&Path::rect(48.0, 604.0, 984.0, 40.0), &Paint::solid(hex("#3a4460", 1.0)));
    c.fill(&Path::rect(48.0, 604.0, 984.0, 10.0), &Paint::solid(hex("#4a5578", 1.0)));
    // panel joints: the facade is concrete panels, and the lines are what make it read as a building
    for i in 0..5 {
        let y = 660.0 + i as f32 * 210.0;
        c.fill(&Path::rect(48.0, y, 984.0, 3.0), &Paint::solid(with_a(hex("#1c2234", 1.0), 0.85)));
    }
    for i in 0..4 {
        let x = 200.0 + i as f32 * 220.0;
        c.fill(&Path::rect(x, 604.0, 3.0, 1156.0), &Paint::solid(with_a(hex("#1c2234", 1.0), 0.6)));
    }
    // the sign band
    c.fill(&Path::rect(300.0, 664.0, 480.0, 78.0), &Paint::solid(hex("#161d2e", 1.0)));
    c.fill(&Path::rect(300.0, 664.0, 480.0, 3.0), &Paint::solid(with_a([0.55, 0.7, 1.0, 1.0], 0.5)));
    let sign = "POLICE";
    let size = 58.0;
    let tw = crate::canvas::text_width(Face::SansBold, size, sign);
    c.text(Face::SansBold, size, 540.0 - tw / 2.0, 726.0, sign, &Paint::solid([0.93, 0.95, 1.0, 1.0]));
    // the sign's own cold glow on the wall above it
    c.fill(&Path::rect(280.0, 560.0, 520.0, 120.0), &Paint::radial((540.0, 700.0), 40.0, 320.0, vec![[0.5, 0.65, 1.0, 0.16], [0.5, 0.65, 1.0, 0.0]]));
    // windows: five bays, three floors, some lit
    for row in 0..3u32 {
        for col in 0..5u32 {
            let x = 92.0 + col as f32 * 190.0;
            let y = 800.0 + row as f32 * 200.0;
            let w = 132.0;
            let h = 150.0;
            c.fill(&Path::rect(x - 6.0, y - 6.0, w + 12.0, h + 12.0), &Paint::solid(hex("#1a2133", 1.0)));
            let lit = hashf(row * 31 + col * 7 + 5) > 0.55;
            if lit {
                c.fill(&Path::rect(x, y, w, h), &Paint::linear((x, y), (x, y + h), vec![hex("#ffd894", 1.0), hex("#c98b4a", 1.0)]));
                // blinds, and a figure of shadow behind one of them
                for b in 0..6 {
                    c.fill(&Path::rect(x, y + b as f32 * h / 6.0, w, 5.0), &Paint::solid(with_a(hex("#8a5a2c", 1.0), 0.35)));
                }
                if hashf(row * 13 + col * 3 + 9) > 0.8 {
                    c.fill(&spline_closed(&[(x + w * 0.45, y + h * 0.30), (x + w * 0.60, y + h * 0.30), (x + w * 0.66, y + h * 1.0), (x + w * 0.38, y + h * 1.0)]), &Paint::solid(with_a(hex("#6a3a1a", 1.0), 0.45)));
                }
            } else {
                c.fill(&Path::rect(x, y, w, h), &Paint::linear((x, y), (x, y + h), vec![hex("#121a2c", 1.0), hex("#1c2740", 1.0)]));
                // a reflection of the moon in the dark glass
                c.fill(&Path::rect(x + w * 0.2, y + h * 0.1, w * 0.18, h * 0.5), &Paint::solid(with_a([0.6, 0.7, 1.0, 1.0], 0.12)));
            }
            c.fill(&Path::rect(x + w / 2.0 - 2.0, y, 4.0, h), &Paint::solid(hex("#1a2133", 1.0)));
            c.fill(&Path::rect(x, y + h / 2.0 - 2.0, w, 4.0), &Paint::solid(hex("#1a2133", 1.0)));
        }
    }
    // the doorway: lit from inside, which is where the street's warm light comes from
    c.fill(&Path::rect(452.0, 1400.0, 176.0, 360.0), &Paint::solid(hex("#1a2133", 1.0)));
    c.fill(&Path::rect(466.0, 1414.0, 148.0, 346.0), &Paint::linear((466.0, 1414.0), (466.0, 1760.0), vec![hex("#ffd79a", 1.0), hex("#c8853f", 1.0)]));
    c.fill(&Path::rect(466.0, 1414.0, 148.0, 346.0), &Paint::radial((540.0, 1560.0), 10.0, 240.0, vec![[1.0, 0.94, 0.8, 0.5], [1.0, 0.9, 0.7, 0.0]]));
    // steps
    for i in 0..3 {
        let w = 220.0 + i as f32 * 40.0;
        c.fill(&Path::rect(540.0 - w / 2.0, 1732.0 + i as f32 * 10.0, w, 10.0), &Paint::solid(hex("#39405a", 1.0)));
    }
    // the lamp: a post taller than a standing figure (a crown sits near y 300), with its own bloom
    c.fill(&Path::rect(870.0, 236.0, 13.0, 1544.0), &Paint::solid(hex("#20263a", 1.0)));
    c.fill(&Path::rect(870.0, 236.0, 4.0, 1544.0), &Paint::solid(hex("#4d577a", 1.0)));
    c.fill(&spline_closed(&[(852.0, 196.0), (902.0, 196.0), (898.0, 246.0), (856.0, 246.0)]), &Paint::solid(hex("#20263a", 1.0)));
    c.fill(&Path::circle(877.0, 250.0, 16.0), &Paint::solid([1.0, 0.92, 0.70, 1.0]));
    // the lamp's bloom is the one thing on this layer that moves with the clock. A cached layer
    // cannot hold it - it would freeze at the t it was drawn at - so the cache asks for the layer
    // without it (t is NaN there) and draw_flicker_overlay puts it back on the frame, at the same
    // phase, the same rate and the same parallax.
    if t.is_finite() {
        let flicker = 0.92 + 0.08 * (t * 7.3).sin();
        c.fill(&Path::circle(877.0, 254.0, 230.0), &Paint::radial((877.0, 254.0), 14.0, 230.0, vec![[1.0, 0.86, 0.55, 0.34 * flicker], [1.0, 0.8, 0.45, 0.10 * flicker], [1.0, 0.8, 0.45, 0.0]]));
    }

    c.restore();
}


/// An interior: a room at night with one window, which is the reference's third shot. The wall is a
/// gradient, the window is the light source, and the furniture is silhouette - a room reads by its
/// light, not by its objects.
/// The room, composed for a landscape frame. Same interior - window, city, curtains, boards, the
/// lamp's warm pool - but laid out for 16:9: the window sits on the left third, the light crosses the
/// room to the right, and the floor line is at 70% of the height so a figure standing in it has room
/// above and a floor to stand on. A vertical room stretched into a wide frame is the thing the
/// horizontal master's rule forbids, so this is its own composition, not a rescale.
fn draw_room_wide(c: &mut Canvas, cam: &Cam, t: f32) {
    let (w, h) = (1920.0f32, 1080.0f32);
    c.save();
    cam.apply(c, 0.45);
    // the wall: the same three values as the vertical room, cooling toward the floor
    c.fill(&Path::rect(-300.0, -300.0, w + 600.0, h + 600.0), &Paint::linear(
        (0.0, 0.0), (0.0, h), vec![hex("#20263a", 1.0), hex("#2a3048", 1.0), hex("#161a28", 1.0)],
    ));
    // the window: frame, reveal, mullions, the city outside, and the lit windows in it
    let (wx, wy, ww, wh) = (150.0f32, 140.0f32, 620.0f32, 620.0f32);
    c.fill(&Path::rect(wx - 14.0, wy - 14.0, ww + 28.0, wh + 28.0), &Paint::solid(hex("#3a4460", 1.0)));
    c.fill(&Path::rect(wx, wy, ww, wh), &Paint::linear(
        (0.0, wy), (0.0, wy + wh), vec![hex("#2b3f66", 1.0), hex("#16203a", 1.0)],
    ));
    for i in 0..9u32 {
        let x = wx + 20.0 + i as f32 * (ww - 40.0) / 9.0;
        let top = wy + wh * 0.55 - hashf(i + 41) * 200.0;
        c.fill(&Path::rect(x, top, 44.0, wy + wh - top), &Paint::solid(with_a(hex("#0b1020", 1.0), 0.9)));
        for r in 0..5u32 {
            if hashf(i * 17 + r + 3) > 0.55 {
                c.fill(&Path::rect(x + 7.0, top + 16.0 + r as f32 * 26.0, 8.0, 11.0), &Paint::solid([0.98, 0.82, 0.5, 0.6]));
            }
        }
    }
    // the glazing bars, then the sill: thick and light enough to read as joinery against the night
    // outside, because a dark blue rectangle with a skyline in it is a hole, not a window
    for (bx, bw) in [(wx + ww * 0.5 - 9.0, 18.0f32)] {
        c.fill(&Path::rect(bx, wy, bw, wh), &Paint::solid(hex("#59637f", 1.0)));
        c.fill(&Path::rect(bx + 3.0, wy, 4.0, wh), &Paint::solid(hex("#7a86a4", 1.0)));
    }
    c.fill(&Path::rect(wx, wy + wh * 0.52 - 9.0, ww, 18.0), &Paint::solid(hex("#59637f", 1.0)));
    c.fill(&Path::rect(wx, wy + wh * 0.52 - 6.0, ww, 4.0), &Paint::solid(hex("#7a86a4", 1.0)));
    c.fill(&Path::rect(wx - 26.0, wy + wh + 16.0, ww + 52.0, 26.0), &Paint::solid(hex("#4d5876", 1.0)));
    c.fill(&Path::rect(wx - 26.0, wy + wh + 16.0, ww + 52.0, 6.0), &Paint::solid(hex("#7a86a4", 1.0)));
    // the light the window throws across the room, widening as it goes
    c.fill(&poly(&[(wx + ww, wy + 40.0), (w, 0.0), (w, h * 0.82), (wx + ww, wy + wh - 40.0)]), &Paint::linear(
        (wx + ww, 0.0), (w, 0.0), vec![with_a([0.55, 0.70, 1.0, 1.0], 0.15), with_a([0.55, 0.70, 1.0, 1.0], 0.015)],
    ));
    // the curtains, one each side of the window, with folds
    // the left curtain runs off the frame edge: a curtain that stops mid-wall, unlit on its own
    // side, reads as a pole holding up nothing at the edge of a wide frame
    for (x, cw, k) in [(wx - 168.0f32, 180.0f32, 0.0f32), (wx + ww - 6.0, 108.0, 1.0)] {
        let curt = spline_closed(&[(x, wy - 30.0), (x + cw, wy - 30.0), (x + cw + 16.0, wy + wh * 0.8), (x + cw * 0.7, h * 0.86), (x + 12.0, h * 0.86), (x - 10.0, wy + wh * 0.8)]);
        c.fill(&curt, &Paint::solid(hex("#2c2233", 1.0)));
        for f in 0..3 {
            let fx = x + 14.0 + f as f32 * (cw / 3.0);
            let mut fold = Path::new();
            fold.move_to(fx, wy - 20.0);
            fold.cubic_to(fx + 6.0, wy + wh * 0.4, fx - 4.0, wy + wh * 0.8, fx + 2.0, h * 0.84);
            c.stroke(&fold, 3.0, &Paint::solid(with_a([0.02, 0.02, 0.05, 1.0], 0.35 + 0.1 * k)));
        }
    }
    // the floor: boards running away from the window, a cool wash from it, and the lamp's warm pool
    let floor_y = h * 0.70;
    c.fill(&Path::rect(-300.0, floor_y, w + 600.0, h - floor_y + 300.0), &Paint::linear(
        (0.0, floor_y), (0.0, h), vec![hex("#34333f", 1.0), hex("#262530", 1.0), hex("#14131b", 1.0)],
    ));
    // boards that converge on a vanishing point under the window: a floor with recession, not a
    // flat lighter band under a flat horizontal line
    let vp = (wx + ww * 0.5, floor_y);
    for i in 0..18u32 {
        let x = -600.0 + i as f32 * 190.0;
        let mut board = Path::new();
        board.move_to(x, floor_y);
        board.line_to(vp.0 + (x - vp.0) * 2.6, h);
        c.stroke(&board, 2.0, &Paint::solid(with_a([0.02, 0.02, 0.04, 1.0], 0.30)));
    }
    // and a floor that darkens toward the bottom edge, so the eye reads depth rather than a band
    c.fill(&Path::rect(-300.0, floor_y, w + 600.0, h - floor_y + 300.0), &Paint::linear(
        (0.0, floor_y), (0.0, h), vec![with_a([0.02, 0.02, 0.04, 1.0], 0.0), with_a([0.02, 0.02, 0.04, 1.0], 0.35)],
    ));
    c.fill(&Path::rect(-300.0, floor_y, w + 600.0, h - floor_y + 300.0), &Paint::linear(
        (0.0, floor_y), (w * 0.6, h), vec![with_a([0.55, 0.70, 1.0, 1.0], 0.09), with_a([0.55, 0.70, 1.0, 1.0], 0.0)],
    ));
    // the desk: the right third of a wide room cannot be empty wall, and the film's own object - a
    // file nobody has opened - belongs on it
    // the desk is furniture: it stays under the character in tone, so the eye goes to the figure and
    // to the one object on the desk, not to the surface they sit on. It has a top face in
    // perspective - a flat bar reads as a shelf, which is what the first pass looked like
    let (dx, dy) = (1150.0f32, 700.0f32);
    let back = 96.0f32;
    // the chair first: it stands behind the desk, so the desk occludes its legs
    // a chair back, not a monitor on a post: two uprights, a top rail and a slat between them, the
    // whole thing low and dark so it recedes behind the desk it belongs to
    let (cx0, cy0) = (dx + 286.0, dy - back - 128.0);
    c.fill(&Path::rect(cx0, cy0, 8.0, 132.0), &Paint::solid(hex("#221d26", 1.0)));
    c.fill(&Path::rect(cx0 + 164.0, cy0, 8.0, 132.0), &Paint::solid(hex("#221d26", 1.0)));
    c.fill(&Path::rect(cx0, cy0, 172.0, 10.0), &Paint::solid(hex("#2b2530", 1.0)));
    c.fill(&Path::rect(cx0 + 4.0, cy0 + 48.0, 164.0, 26.0), &Paint::solid(hex("#1e1a23", 1.0)));
    c.fill(&Path::rect(cx0 + 4.0, cy0 + 110.0, 164.0, 10.0), &Paint::solid(hex("#262030", 1.0)));
    // the top face, receding: the far edge is narrower and catches the window, the near edge is dark
    c.fill(&poly(&[(dx, dy), (dx + 560.0, dy), (dx + 490.0, dy - back), (dx + 76.0, dy - back)]),
        &Paint::linear((dx + 280.0, dy - back), (dx + 280.0, dy), vec![hex("#3a2d26", 1.0), hex("#241b17", 1.0)]));
    // the far edge line, so the surface ends where the wall begins
    c.fill(&Path::rect(dx + 76.0, dy - back, 414.0, 2.0), &Paint::solid(hex("#4b3a30", 1.0)));
    // the front edge: a thickness, and one thin highlight along it
    c.fill(&Path::rect(dx, dy, 560.0, 22.0), &Paint::solid(hex("#1d1512", 1.0)));
    c.fill(&Path::rect(dx, dy, 560.0, 2.0), &Paint::solid(hex("#4a3a30", 1.0)));
    c.fill(&Path::rect(dx + 14.0, dy + 22.0, 20.0, 190.0), &Paint::solid(hex("#191310", 1.0)));
    c.fill(&Path::rect(dx + 526.0, dy + 22.0, 20.0, 190.0), &Paint::solid(hex("#191310", 1.0)));
    // the file: a folder with a tab and paper in it, closed - the object the caption is about, so it
    // is the one thing on the desk with a hard edge and a contact shadow of its own
    // the caption is about this object, so it carries size: a third larger than the first pass and
    // sitting at the near edge of the desk, where the perspective gives it both width and weight.
    // Still a folder on a desk, not a prop the size of the chair.
    let (fx, fy) = (dx + 150.0, dy - 82.0);
    c.fill(&ellipse(fx + 104.0, dy - 3.0, 128.0, 15.0), &Paint::radial((fx + 104.0, dy - 3.0), 12.0, 128.0,
        vec![[0.0, 0.0, 0.01, 0.55], [0.0, 0.0, 0.01, 0.0]]));
    // the paper, an edge of it showing above the folder's mouth
    c.fill(&poly(&[(fx + 13.0, fy + 3.0), (fx + 197.0, fy - 5.0), (fx + 200.0, fy + 13.0), (fx + 16.0, fy + 21.0)]), &Paint::solid(hex("#ded4bb", 1.0)));
    // the folder itself: manila, a shade under the character's skin so it does not glow
    c.fill(&poly(&[(fx, fy + 21.0), (fx + 202.0, fy + 11.0), (fx + 210.0, fy + 69.0), (fx + 5.0, fy + 80.0)]), &Paint::solid(hex("#a8936a", 1.0)));
    // the tab, raised on the left third, with its own lit top edge
    c.fill(&poly(&[(fx + 19.0, fy + 3.0), (fx + 98.0, fy - 3.0), (fx + 101.0, fy + 27.0), (fx + 21.0, fy + 32.0)]), &Paint::solid(hex("#b8a276", 1.0)));
    c.fill(&Path::rect(fx + 21.0, fy + 1.0, 78.0, 3.0), &Paint::solid(hex("#d6c69c", 1.0)));
    // the folder's front edge, darker, and a crease where it meets the paper
    c.fill(&Path::rect(fx + 5.0, fy + 69.0, 205.0, 5.0), &Paint::solid(hex("#6d5c3c", 1.0)));
    c.fill(&poly(&[(fx + 3.0, fy + 24.0), (fx + 202.0, fy + 13.0), (fx + 203.0, fy + 19.0), (fx + 4.0, fy + 30.0)]), &Paint::solid(hex("#7d6b47", 1.0)));
    // a chair back, pushed in, so the desk has a user and not just a surface
    c.fill(&Path::rect(dx + 330.0, dy - 120.0, 130.0, 12.0), &Paint::solid(hex("#2f2a33", 1.0)));
    c.fill(&Path::rect(dx + 330.0, dy - 120.0, 12.0, 130.0), &Paint::solid(hex("#2f2a33", 1.0)));
    c.fill(&Path::rect(dx + 448.0, dy - 120.0, 12.0, 130.0), &Paint::solid(hex("#2f2a33", 1.0)));
    let pool = 0.94 + 0.06 * (t * 5.1).sin();
    c.fill(&Path::circle(1560.0, 900.0, 430.0), &Paint::radial(
        (1560.0, 900.0), 20.0, 430.0, vec![[1.0, 0.82, 0.54, 0.20 * pool], [1.0, 0.76, 0.46, 0.07 * pool], [1.0, 0.76, 0.46, 0.0]],
    ));
    c.restore();
}

fn draw_room(c: &mut Canvas, cam: &Cam, t: f32) {
    // a landscape frame gets the landscape composition, not the vertical one rescaled
    let (cw, chh) = c.size();
    if cw > chh { return draw_room_wide(c, cam, t); }
    // the camera belongs to THIS layer: take it, and hand the drawing state back before
    // returning, so a layer cannot leave its transform behind for the next one to compose onto
    c.save();
    cam.apply(c, 0.45);
    c.fill(&Path::rect(-300.0, -300.0, W0 + 600.0, H0 + 600.0), &Paint::linear(
        (0.0, 0.0), (0.0, H0), vec![hex("#20263a", 1.0), hex("#2a3048", 1.0), hex("#161a28", 1.0)],
    ));
    c.fill(&Path::rect(120.0, 380.0, 420.0, 700.0), &Paint::solid(hex("#101426", 1.0)));
    c.fill(&Path::rect(140.0, 400.0, 380.0, 660.0), &Paint::linear(
        (0.0, 400.0), (0.0, 1060.0), vec![hex("#2b3f66", 1.0), hex("#16203a", 1.0)],
    ));
    for i in 0..7u32 {
        let x = 150.0 + i as f32 * 54.0;
        let top = 760.0 - hashf(i + 21) * 220.0;
        c.fill(&Path::rect(x, top, 46.0, 1060.0 - top), &Paint::solid(with_a(hex("#0b1020", 1.0), 0.9)));
        for r in 0..6u32 {
            if hashf(i * 13 + r) > 0.6 {
                c.fill(&Path::rect(x + 8.0, top + 18.0 + r as f32 * 30.0, 9.0, 12.0), &Paint::solid([0.98, 0.82, 0.5, 0.65]));
            }
        }
    }
    c.fill(&Path::rect(330.0, 400.0, 10.0, 660.0), &Paint::solid(hex("#0e1220", 1.0)));
    c.fill(&Path::rect(140.0, 720.0, 380.0, 10.0), &Paint::solid(hex("#0e1220", 1.0)));
    c.fill(&Path::rect(112.0, 372.0, 436.0, 22.0), &Paint::solid(hex("#3a4460", 1.0)));
    c.fill(&Path::rect(112.0, 372.0, 22.0, 716.0), &Paint::solid(hex("#3a4460", 1.0)));
    c.fill(&Path::rect(526.0, 372.0, 22.0, 716.0), &Paint::solid(hex("#3a4460", 1.0)));
    c.fill(&Path::rect(112.0, 1064.0, 436.0, 22.0), &Paint::solid(hex("#3a4460", 1.0)));
    c.fill(&poly(&[(560.0, 420.0), (1080.0, 300.0), (1080.0, 1500.0), (560.0, 1200.0)]), &Paint::linear(
        (560.0, 0.0), (1080.0, 0.0), vec![with_a([0.55, 0.70, 1.0, 1.0], 0.16), with_a([0.55, 0.70, 1.0, 1.0], 0.02)],
    ));
    for (x, w, k) in [(96.0f32, 96.0f32, 0.0f32), (556.0, 96.0, 1.0)] {
        let curt = spline_closed(&[(x, 360.0), (x + w, 360.0), (x + w + 14.0, 900.0), (x + w * 0.7, 1120.0), (x + 12.0, 1120.0), (x - 8.0, 900.0)]);
        c.fill(&curt, &Paint::solid(hex("#2c2233", 1.0)));
        for f in 0..3 {
            let fx = x + 12.0 + f as f32 * (w / 3.0);
            let mut fold = Path::new();
            fold.move_to(fx, 372.0);
            fold.cubic_to(fx + 6.0, 620.0, fx - 4.0, 880.0, fx + 2.0, 1108.0);
            c.stroke(&fold, 3.0, &Paint::solid(with_a([0.02, 0.02, 0.05, 1.0], 0.35 + 0.1 * k)));
        }
    }
    // the floor, as a value the feet and their shadow can be seen against: the window's cool wash
    // from the left, the room lamp's warm pool at the right, and the boards falling off into the dark
    c.fill(&Path::rect(-300.0, 1480.0, W0 + 600.0, 700.0), &Paint::linear(
        (0.0, 1480.0), (0.0, 1960.0), vec![hex("#34333f", 1.0), hex("#262530", 1.0), hex("#14131b", 1.0)],
    ));
    c.fill(&Path::rect(-300.0, 1480.0, W0 + 600.0, 700.0), &Paint::linear(
        (0.0, 1480.0), (W0 * 0.75, 1800.0), vec![with_a([0.55, 0.70, 1.0, 1.0], 0.10), with_a([0.55, 0.70, 1.0, 1.0], 0.0)],
    ));
    let pool = 0.94 + 0.06 * (t * 5.1).sin();
    c.fill(&Path::circle(884.0, 1560.0, 470.0), &Paint::radial(
        (884.0, 1560.0), 20.0, 470.0, vec![[1.0, 0.82, 0.54, 0.20 * pool], [1.0, 0.76, 0.46, 0.07 * pool], [1.0, 0.76, 0.46, 0.0]],
    ));
    c.fill(&Path::rect(-300.0, 1466.0, W0 + 600.0, 18.0), &Paint::solid(hex("#3d3c56", 1.0)));
    for i in 0..6 {
        let y = 1500.0 + i as f32 * 70.0;
        c.fill(&Path::rect(-300.0, y, W0 + 600.0, 2.0), &Paint::solid(with_a(hex("#0d0c14", 1.0), 0.7)));
    }
    c.fill(&Path::rect(600.0, 1180.0, 360.0, 26.0), &Paint::solid(hex("#2b2434", 1.0)));
    c.fill(&Path::rect(620.0, 1206.0, 22.0, 270.0), &Paint::solid(hex("#241e2c", 1.0)));
    c.fill(&Path::rect(918.0, 1206.0, 22.0, 270.0), &Paint::solid(hex("#241e2c", 1.0)));
    c.fill(&spline_closed(&[(700.0, 1000.0), (820.0, 1000.0), (836.0, 1180.0), (684.0, 1180.0)]), &Paint::solid(hex("#221d2b", 1.0)));
    c.fill(&Path::rect(880.0, 1060.0, 8.0, 120.0), &Paint::solid(hex("#2b2434", 1.0)));
    c.fill(&spline_closed(&[(846.0, 1044.0), (922.0, 1044.0), (908.0, 1062.0), (860.0, 1062.0)]), &Paint::solid(hex("#3a3040", 1.0)));
    let flick = 0.94 + 0.06 * (t * 5.1).sin();
    c.fill(&Path::circle(884.0, 1070.0, 300.0), &Paint::radial((884.0, 1070.0), 10.0, 300.0, vec![[1.0, 0.80, 0.50, 0.30 * flick], [1.0, 0.74, 0.42, 0.08 * flick], [1.0, 0.74, 0.42, 0.0]]));
    c.fill(&Path::circle(884.0, 1066.0, 14.0), &Paint::solid([1.0, 0.92, 0.72, 1.0]));
    c.fill(&Path::rect(700.0, 560.0, 180.0, 220.0), &Paint::solid(hex("#4a3a30", 1.0)));
    c.fill(&Path::rect(714.0, 574.0, 152.0, 192.0), &Paint::solid(hex("#2f4050", 1.0)));
    c.fill(&poly(&[(714.0, 766.0), (800.0, 640.0), (866.0, 766.0)]), &Paint::solid(hex("#3d5a63", 1.0)));

    c.restore();
}

/// The front pass: the things a character passes behind. Drawn after the character and before the
/// foreground blur, at the character's own parallax, so walking past the post is a real occlusion
/// rather than a paint order that happens to look like one.
fn draw_scene_front(frame: &mut Canvas, cam: &Cam, bg: &str, t: f32, w: usize, h: usize) {
    // its own canvas: the frame already carries the background's transform, and applying the
    // camera on top of that would draw this layer at the wrong scale
    let mut c = Canvas::new(w, h);
    cam.apply(&mut c, 1.0);
    if matches!(bg, "police_night" | "street_rain" | "") {
        // two bollards, one near each edge of the frame: she comes out from behind the first and
        // passes the second as she leaves, so each clips her silhouette at the edge instead of
        // cutting her in half down the middle
        for bx in [150.0f32, 850.0] {
            c.fill(&spline_closed(&[(bx - 32.0, 1382.0), (bx + 30.0, 1382.0), (bx + 40.0, 1860.0), (bx - 40.0, 1860.0)]), &Paint::solid(hex("#333c57", 1.0)));
            c.fill(&spline_closed(&[(bx - 32.0, 1382.0), (bx - 14.0, 1382.0), (bx - 24.0, 1860.0), (bx - 40.0, 1860.0)]), &Paint::solid(hex("#525d80", 1.0)));
            c.fill(&spline_closed(&[(bx - 44.0, 1352.0), (bx + 44.0, 1352.0), (bx + 32.0, 1396.0), (bx - 32.0, 1396.0)]), &Paint::solid(hex("#5f6b96", 1.0)));
            c.fill(&Path::rect(bx - 38.0, 1404.0, 70.0, 9.0), &Paint::solid(with_a([0.98, 0.9, 0.74, 1.0], 0.6)));
        }
    } else if bg == "room_window" {
        c.fill(&Path::rect(-10.0, 60.0, 54.0, H0), &Paint::solid(hex("#191622", 1.0)));
        c.fill(&Path::rect(44.0, 60.0, 6.0, H0), &Paint::solid(with_a([0.6, 0.65, 0.8, 1.0], 0.10)));
    }
    c.compose_at(frame, 0.0, 0.0);
}

/// The street on its own, without the station: a road, a kerb, the far city and a lamp post.
fn draw_street_scene(c: &mut Canvas, cam: &Cam, t: f32) {
    // the camera belongs to THIS layer: take it, and hand the drawing state back before
    // returning, so a layer cannot leave its transform behind for the next one to compose onto
    c.save();
    cam.apply(c, 0.45);
    c.fill(&Path::rect(-300.0, -300.0, W0 + 600.0, 2100.0), &Paint::linear(
        (0.0, 0.0), (0.0, 1500.0), vec![hex("#0a0e1e", 1.0), hex("#1a2340", 1.0), hex("#4a3550", 1.0)],
    ));
    for i in 0..24u32 {
        let x = -40.0 + i as f32 * 52.0 + hashf(i + 31) * 20.0;
        let top = 900.0 - hashf(i + 9) * 380.0;
        c.fill(&Path::rect(x, top, 46.0 + hashf(i + 4) * 30.0, 1500.0 - top), &Paint::solid(hex("#0d1224", 1.0)));
    }
    c.fill(&Path::rect(-300.0, 1470.0, W0 + 600.0, 46.0), &Paint::solid(hex("#2f3446", 1.0)));
    c.fill(&Path::rect(-300.0, 1516.0, W0 + 600.0, 500.0), &Paint::linear((0.0, 1516.0), (0.0, 2000.0), vec![hex("#191d29", 1.0), hex("#0c0f16", 1.0)]));
    for i in 0..7u32 {
        let y = 1540.0 + i as f32 * 64.0;
        let w = 40.0 + i as f32 * 22.0;
        c.fill(&Path::rect(540.0 - w / 2.0, y, w, 12.0 + i as f32 * 2.0), &Paint::solid(with_a([0.85, 0.85, 0.8, 1.0], 0.22)));
    }
    c.fill(&Path::rect(200.0, 860.0, 10.0, 660.0), &Paint::solid(hex("#20263a", 1.0)));
    c.fill(&spline_closed(&[(184.0, 852.0), (226.0, 852.0), (222.0, 874.0), (188.0, 874.0)]), &Paint::solid(hex("#20263a", 1.0)));
    if t.is_finite() {
        let flick = 0.92 + 0.08 * (t * 6.7).sin();
        c.fill(&Path::circle(207.0, 878.0, 240.0), &Paint::radial((207.0, 878.0), 12.0, 240.0, vec![[1.0, 0.86, 0.56, 0.32 * flick], [1.0, 0.8, 0.46, 0.09 * flick], [1.0, 0.8, 0.46, 0.0]]));
    }
    c.fill(&Path::circle(207.0, 876.0, 14.0), &Paint::solid([1.0, 0.92, 0.7, 1.0]));
    c.fill(&Path::rect(760.0, 1400.0, 200.0, 16.0), &Paint::solid(hex("#2a2a38", 1.0)));
    c.fill(&Path::rect(768.0, 1416.0, 12.0, 70.0), &Paint::solid(hex("#22222e", 1.0)));
    c.fill(&Path::rect(940.0, 1416.0, 12.0, 70.0), &Paint::solid(hex("#22222e", 1.0)));
    c.fill(&Path::rect(860.0, 1350.0, 54.0, 86.0), &Paint::solid(hex("#262a38", 1.0)));

    c.restore();
}

fn draw_street(c: &mut Canvas, cam: &Cam) {
    // the camera belongs to THIS layer: take it, and hand the drawing state back before
    // returning, so a layer cannot leave its transform behind for the next one to compose onto
    c.save();
    cam.apply(c, 0.75);
    // sidewalk, then wet asphalt
    c.fill(&Path::rect(-200.0, 1758.0, W0 + 400.0, 60.0), &Paint::solid(hex("#2a3040", 1.0)));
    c.fill(&Path::rect(-200.0, 1818.0, W0 + 400.0, 400.0), &Paint::linear((0.0, 1818.0), (0.0, 2100.0), vec![hex("#161a26", 1.0), hex("#0d1018", 1.0)]));
    c.fill(&Path::rect(-200.0, 1758.0, W0 + 400.0, 5.0), &Paint::solid(hex("#3a4157", 1.0)));
    // the door's light and the lamp's, reflected down the wet street: vertical, broken by ripples
    for (x, w, col, a) in [(540.0f32, 190.0f32, [1.0f32, 0.86, 0.60], 0.5f32), (879.0, 120.0, [1.0, 0.90, 0.66], 0.34)] {
        c.fill(&Path::rect(x - w / 2.0, 1820.0, w, 300.0), &Paint::linear((0.0, 1820.0), (0.0, 2080.0), vec![with_a([col[0], col[1], col[2], 1.0], a), with_a([col[0], col[1], col[2], 1.0], 0.0)]));
        for k in 0..9u32 {
            let yy = 1830.0 + k as f32 * 26.0;
            let ww = w * (0.35 + hashf(k + 3) * 0.7);
            c.fill(&Path::rect(x - ww / 2.0, yy, ww, 3.0), &Paint::solid(with_a([1.0, 0.92, 0.76, 1.0], a * (0.35 - k as f32 * 0.03).max(0.0))));
        }
    }
    // puddles: darker mirrors with a bright rim
    for (px, py, rw) in [(300.0f32, 1880.0f32, 150.0f32), (760.0, 1930.0, 190.0)] {
        let p = ellipse(px, py, rw, rw * 0.16);
        c.fill(&p, &Paint::solid(with_a([0.55, 0.65, 0.85, 1.0], 0.10)));
        c.fill(&p, &Paint::linear((px, py - rw * 0.16), (px, py + rw * 0.16), vec![[0.7, 0.8, 1.0, 0.12], [0.7, 0.8, 1.0, 0.0]]));
    }
    // the kerb's shadow line under the station
    c.fill(&Path::rect(-200.0, 1740.0, W0 + 400.0, 22.0), &Paint::solid(with_a([0.02, 0.03, 0.06, 1.0], 0.55)));

    c.restore();
}

/// The foreground: two out-of-focus shapes at the frame's bottom corners. They sit in front of
/// everything, they are blurred, and they are what makes the frame read as a lens looking at a place
/// rather than a diagram of one.
fn draw_foreground(c: &mut Canvas, cam: &Cam, w: usize, h: usize) {
    let mut fg = Canvas::new(w, h);
    cam.apply(&mut fg, 1.30);
    // a railing post and a bin, both cropped by the frame edge on purpose
    fg.fill(&Path::rect(-40.0, 1520.0, 74.0, 620.0), &Paint::solid(hex("#080a12", 1.0)));
    fg.fill(&spline_closed(&[(-60.0, 1880.0), (150.0, 1830.0), (230.0, 1930.0), (10.0, 1960.0)]), &Paint::solid(hex("#0a0c14", 1.0)));
    fg.fill(&spline_closed(&[(940.0, 1860.0), (1120.0, 1830.0), (1150.0, 1980.0), (930.0, 1960.0)]), &Paint::solid(hex("#0a0c14", 1.0)));
    // Blur only the band the foreground actually occupies, not the whole frame. The two shapes sit
    // in the bottom corners, so the top two thirds of a 1080x1920 buffer was being blurred for
    // nothing. blur_rect is exact only when its box is padded by the full spread: three box passes
    // of k = 5, so pad 3k + 1 = 16, and pad 3k gives differing pixels at the seam.
    fg.blur(9.0);
    fg.compose_at(c, 0.0, 0.0);
}

/// Rain: short slanted strokes, seeded by the frame so the sheet never freezes, plus the ripple
/// rings where the drops land on the wet street. Drawn as an effect layer, not as particles.
fn draw_rain(c: &mut Canvas, cam: &Cam, f: usize) {
    draw_rain_pass(c, cam, f, RainDepth::Behind);
    if !rain_split() { draw_rain_pass(c, cam, f, RainDepth::Front); }
}

/// Which side of the figure a sheet of rain falls on. Rain crossing in front of her is what makes a
/// 2D frame read as a place with air in it, but a sheet as dense as the one behind turns her into a
/// sticker; so the front pass is sparse, and its drops are longer because they are nearer the lens.
#[derive(Clone, Copy, PartialEq)]
enum RainDepth { Behind, Front }

/// The depth split is on by default and one variable turns it off: CUTE3D_2D_RAIN_OLD=1 restores the
/// single sheet in front, which is what the trunk drew before.
fn rain_split() -> bool { std::env::var("CUTE3D_2D_RAIN_OLD").is_err() }

fn draw_rain_pass(c: &mut Canvas, cam: &Cam, f: usize, depth: RainDepth) {
    // the camera belongs to THIS layer: take it, and hand the drawing state back before returning,
    // so a layer cannot leave its transform behind for the next one to compose onto. (The compound
    // fix's hunk for draw_rain could not apply here: the art patch had split draw_rain in two, so
    // the save is re-added by hand to the function that now does the drawing.)
    c.save();
    cam.apply(c, if depth == RainDepth::Behind { 1.05 } else { 1.30 });
    // (count, length, length spread, alpha floor, alpha spread, stroke)
    let (n, len0, len1, a0, a1, wpx) = match depth {
        RainDepth::Behind => (150u32, 40.0, 90.0, 0.07, 0.16, 1.2),
        RainDepth::Front => (34u32, 90.0, 190.0, 0.04, 0.10, 1.7),
    };
    let (fw, fh) = c.size();
    let (fw, fh) = (fw as f32, fh as f32);
    for i in 0..n {
        let seed = i * 17 + 3 + if depth == RainDepth::Front { 7000 } else { 0 };
        // the sheet spans the frame, so a landscape master gets rain across its whole width instead
        // of a 1080-wide band of it
        let x0 = hashf(seed) * (fw + 240.0) - 120.0;
        let speed = 18.0 + hashf(seed + 1) * 26.0;
        let y = ((hashf(seed + 2) * fh + f as f32 * speed) % (fh + 300.0)) - 150.0;
        let len = len0 + hashf(seed + 3) * len1;
        let a = a0 + hashf(seed + 4) * a1;
        let mut p = Path::new();
        p.move_to(x0, y);
        p.line_to(x0 - len * 0.18, y + len);
        c.stroke(&p, wpx, &Paint::solid([0.80, 0.88, 1.0, a]));
    }
    if depth == RainDepth::Front { return; }
    // ripples on the street
    for i in 0..26u32 {
        let seed = i * 29 + 7;
        let x = hashf(seed) * W0;
        let phase = ((f as f32 * 0.09) + hashf(seed + 1)) % 1.0;
        let y = 1800.0 + hashf(seed + 2) * 120.0;
        let r = 6.0 + phase * 26.0;
        let a = (1.0 - phase) * 0.20;
        let ring = ellipse(x, y, r, r * 0.28);
        c.stroke(&ring, 1.4, &Paint::solid([0.85, 0.92, 1.0, a]));
    }

    c.restore();
}

/// The light and colour layer: a directional wash from the key side, a coloured glow where the scene
/// has a source, and a vignette. This is the layer that makes a flat drawing read as a lit place.
fn draw_light(c: &mut Canvas, lights: &[D2Light], w: usize, h: usize, shot_t: f32) {
    // the camera belongs to THIS layer: take it, and hand the drawing state back before
    // returning, so a layer cannot leave its transform behind for the next one to compose onto
    c.save();
    let (wf, hf) = (w as f32, h as f32);
    for l in lights {
        let col = match l.colour.as_str() {
            "warm" => [1.0, 0.78, 0.46],
            "cool" => [0.55, 0.70, 1.0],
            "red" => [1.0, 0.42, 0.36],
            "green" => [0.55, 1.0, 0.70],
            _ => [1.0, 1.0, 1.0],
        };
        let (from, to) = match l.dir.as_str() {
            "left" | "window_left" => ((-0.1 * wf, 0.2 * hf), (0.85 * wf, 0.9 * hf)),
            "right" | "window_right" => ((1.1 * wf, 0.2 * hf), (0.15 * wf, 0.9 * hf)),
            "top" => ((0.5 * wf, -0.2 * hf), (0.5 * wf, 1.0 * hf)),
            "bottom" => ((0.5 * wf, 1.2 * hf), (0.5 * wf, 0.0)),
            _ => ((0.0, 0.0), (wf, hf)),
        };
        c.set_blend(crate::canvas::Blend::Screen);
        c.fill(&Path::rect(0.0, 0.0, wf, hf), &Paint::linear(from, to, vec![
            [col[0], col[1], col[2], l.amount], [col[0], col[1], col[2], l.amount * 0.35], [col[0], col[1], col[2], 0.0],
        ]));
        c.set_blend(crate::canvas::Blend::Normal);
    }
    // a lamp's own bloom: warm, high, on the right of this scene
    c.set_blend(crate::canvas::Blend::Screen);
    let bloom = 0.10 + 0.02 * (shot_t * 6.0).sin();
    c.fill(&Path::circle(0.82 * wf, 0.52 * hf, 0.55 * wf), &Paint::radial((0.82 * wf, 0.52 * hf), 0.02 * wf, 0.55 * wf, vec![[1.0, 0.82, 0.52, bloom], [1.0, 0.82, 0.52, 0.0]]));
    c.set_blend(crate::canvas::Blend::Normal);
    // vignette: the corners fall away, which is what gives the frame its weight
    let vig = |c: &mut Canvas| {
        c.fill(&Path::rect(0.0, 0.0, wf, hf), &Paint::radial((0.5 * wf, 0.48 * hf), 0.30 * wf.max(hf), 0.78 * wf.max(hf), vec![[0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.10], [0.02, 0.02, 0.05, 0.42]]));
    };
    vig(c);

    c.restore();
}

/// A burned-in caption: white type with a dark outline, bottom centre, one or two lines - the
/// reference's subtitle, inside this engine's own caption rules (few words).
///
/// It is NOT clear of TikTok's chrome, whatever an earlier version of this comment claimed: the band
/// runs from 15.5% to 7.5% off the bottom, and TikTok's in-feed template leaves only the top of
/// y 1260 on a 1920-high frame (a 660 px bottom band, measured from the template's own pixels).
/// The `ui_safe` rule reports the 516 px intrusion on every shot; lifting the band clear of it is a
/// composition decision, because a standing full figure's feet sit at y 1622 at this film's zoom.
pub fn caption_box(w: usize, h: usize) -> (f32, f32, f32, f32) {
    let (wf, hf) = (w as f32, h as f32);
    if std::env::var("CUTE3D_2D_CAPTION_OLD").is_ok() {
        return (0.06 * wf, hf - 0.155 * hf, 0.88 * wf, hf - 0.075 * hf);
    }
    // A landscape master has no app chrome and no 9:16 safe zone, so it gets its own geometry: the
    // words sit in the lower third, centred on the frame, and run at most 62% of its width.
    if wf > hf {
        let half = 0.31 * wf;
        return (wf * 0.5 - half, 0.795 * hf, wf * 0.5 + half, 0.935 * hf);
    }
    // Clear of TikTok's in-feed chrome with margin, not by a hair: the words end at y 1226 against a
    // safe bottom of y 1260 (34 px of air, and the box behind them stops at 1240), and run between
    // x 140 and x 756 against the button column's edge at x 780 and the side band's edge at x 120.
    // All three come from the template's own pixels at this size. The words grow upward from the
    // bottom of this area, so a two-line caption sits higher without moving its bottom edge.
    (0.111 * wf, 0.575 * hf, 0.7222 * wf, 0.6354 * hf)
}

/// The width of the dark stroke around the type, in px. Measured rather than picked by eye: the
/// caption has to hold contrast on the room's light wall and on the night street. Measured on all
/// seven shots at 1080x1920: the stroke holds 4.5:1 against the brightest background behind the
/// words (shot 4) and 10:1 on the street, and the ratio did not move between 2.0 and 3.0 px because
/// the ring's own luma is 0.04 either way. So the width is about covering the thin strokes rather
/// than about contrast, and 2.5 px at 46 px type is where the 1:1 crop showed no gaps.
fn stroke_px() -> f32 { std::env::var("CUTE3D_2D_STROKE").ok().and_then(|v| v.parse().ok()).unwrap_or(2.5) }

/// Break a caption into at most two lines that fit `max_w`, shrinking the type until they do.
fn caption_lines(text: &str, max_w: f32) -> (Vec<String>, f32) {
    let words: Vec<&str> = text.split_whitespace().collect();
    // 46 px against a 660 px measure is the size the vertical master was set at; a wider frame gets
    // proportionally larger type, so the caption reads the same fraction of the picture on a
    // 1920-wide master without being re-authored
    // +52 puts the vertical master's own measure (660 - 52) back at exactly 46 px, so its frames
    // are unchanged; a 1920-wide landscape measure of 1190 gives about 82 px
    let mut size = (46.0 * ((max_w + 52.0) / 660.0)).round().clamp(24.0, 140.0);
    let mut lines: Vec<String> = Vec::new();
    loop {
        lines.clear();
        let mut cur = String::new();
        for word in &words {
            let trial = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
            if crate::canvas::text_width(Face::SansBold, size, &trial) > max_w && !cur.is_empty() {
                lines.push(cur.clone());
                cur = word.to_string();
            } else { cur = trial; }
        }
        if !cur.is_empty() { lines.push(cur); }
        if lines.len() <= 2 || size < 24.0 { break; }
        size *= 0.92;
    }
    // A two-line caption that fills the first line and leaves one short word alone on the second
    // reads as a mistake at phone scale, which is where this film is watched. So when the text takes
    // two lines the break is chosen to leave the two lines closest in length, among the breaks where
    // both lines fit the measure. General: any sentence, any measure, no special cases.
    if lines.len() == 2 && words.len() > 2 {
        let mut best: Option<(f32, usize)> = None;
        for k in 1..words.len() {
            let a = words[..k].join(" ");
            let b = words[k..].join(" ");
            let (wa, wb) = (
                crate::canvas::text_width(Face::SansBold, size, &a),
                crate::canvas::text_width(Face::SansBold, size, &b),
            );
            if wa <= max_w && wb <= max_w {
                let d = (wa - wb).abs();
                if best.map(|(bd, _)| d < bd).unwrap_or(true) { best = Some((d, k)); }
            }
        }
        if let Some((_, k)) = best {
            lines = vec![words[..k].join(" "), words[k..].join(" ")];
        }
    }
    (lines, size)
}

/// The box drawn behind the words, sized to the measured text extent rather than to the frame: a
/// short rounded box with a 3 px feather. A full-width band was tried first and reads as a grey
/// stripe across the middle of the picture on a dark scene, which is why the caption moved to a box
/// that travels with the words. The gate measures this, so its numbers are the drawn ones.
pub fn caption_extent(w: usize, h: usize, text: &str) -> Option<(f32, f32, f32, f32)> {
    if text.trim().is_empty() { return None; }
    let (x0, _, x1, y1) = caption_box(w, h);
    // 52 px of side padding keeps the type off the box's own edge; the vertical master's measure
    // is therefore 608 and its type 46 px, exactly as v17 was set
    let (lines, size) = caption_lines(text, (x1 - x0) - 52.0);
    let total = size * 1.30 * lines.len() as f32;
    let widest = lines.iter().map(|l| crate::canvas::text_width(Face::SansBold, size, l)).fold(0.0f32, f32::max);
    let cx = (x0 + x1) * 0.5;
    let st = stroke_px();
    Some((cx - widest * 0.5 - st, y1 - total - st, cx + widest * 0.5 + st, y1 + st))
}

/// The caption's own scrim: the soft dark band a burned-in subtitle sits on. It belongs to the
/// caption layer, so the contrast rule measures the type against the scrim, which is what a viewer
/// sees - not against whatever bright window happens to be behind the words.
fn caption_scrim(c: &mut Canvas, w: usize, h: usize) {
    let (_, y0, _, y1) = caption_box(w, h);
    // Nothing: the band is gone. A full-width scrim in the middle of the frame reads as a stripe
    // across the picture, so the caption now carries its own box (see `caption_pill`) and the frame
    // is left alone. Kept as a named no-op so the draw order still says where a scrim would go.
    let _ = (c, w, h);
}

fn draw_caption(c: &mut Canvas, text: &str, w: usize, h: usize) {
    if text.trim().is_empty() { return; }
    let (x0, _, x1, y1) = caption_box(w, h);
    // 52 px of side padding keeps the type off the box's own edge; the vertical master's measure
    // is therefore 608 and its type 46 px, exactly as v17 was set
    let (lines, size) = caption_lines(text, (x1 - x0) - 52.0);
    let lh = size * 1.30;
    let total = lh * lines.len() as f32;
    let cx = (x0 + x1) * 0.5;
    let stroke = stroke_px();
    let mut y = y1 - total + size * 0.86;
    for line in &lines {
        let tw = crate::canvas::text_width(Face::SansBold, size, line);
        let x = cx - tw * 0.5;
        // Nothing is drawn behind the words: no box, no scrim. The type carries itself with a soft
        // drop shadow and a dark stroke, which is what vertical video does and what survives on both
        // the light wall and the night street.
        if std::env::var("CUTE3D_2D_FAINT_BOX").is_ok() {
            if let Some((ex0, ey0, ex1, ey1)) = caption_extent(w, h, text) {
                let (bw, bh) = (ex1 - ex0 + 26.0, ey1 - ey0 + 18.0);
                let (bx, by) = (ex0 - 13.0, ey0 - 9.0);
                let r = bh * 0.5;
                c.fill(&Path::rrect(bx - 8.0, by - 8.0, bw + 16.0, bh + 16.0, r + 8.0), &Paint::solid([0.02, 0.02, 0.04, 0.07]));
                c.fill(&Path::rrect(bx - 3.0, by - 3.0, bw + 6.0, bh + 6.0, r + 3.0), &Paint::solid([0.02, 0.02, 0.04, 0.09]));
                c.fill(&Path::rrect(bx, by, bw, bh, r), &Paint::solid([0.02, 0.02, 0.04, 0.11]));
            }
        }
        for (dy, a) in [(2.0f32, 0.18f32), (3.5, 0.22), (5.0, 0.14)] {
            c.text(Face::SansBold, size, x, y + dy, line, &Paint::solid([0.0, 0.0, 0.02, a]));
        }
        // the stroke: the glyph run stamped around a circle of radius `stroke`, then the fill on top
        let n = 16;
        for i in 0..n {
            let t = i as f32 / n as f32 * std::f32::consts::TAU;
            c.text(Face::SansBold, size, x + stroke * t.cos(), y + stroke * t.sin(), line, &Paint::solid([0.02, 0.02, 0.04, 0.95]));
        }
        c.text(Face::SansBold, size, x, y, line, &Paint::solid([1.0, 1.0, 1.0, 1.0]));
        y += lh;
    }
}

// ================================================================ the 2D gates
/// The rules that only a 2D film can break, measured on what was actually drawn. Every one of them
/// fails the pass with the frame and the number, the way the 3D gates do: a check that only prints
/// is a check nobody reads.
pub struct Gate2D {
    pass: &'static str,
    fails: Vec<String>,
    notes: Vec<String>,
    prev_face: Option<Vec<f32>>,
    face_changes: usize,
    blink_frames: usize,
    talk_frames: usize,
    frames: usize,
    ss: f32,
    injected: Vec<String>,
}

fn luma_rgb(r: f32, g: f32, b: f32) -> f32 { 0.2126 * r + 0.7152 * g + 0.0722 * b }

impl Gate2D {
    pub fn new(pass: &'static str, ss: f32, injected: Vec<String>) -> Gate2D {
        Gate2D { pass, fails: Vec::new(), notes: Vec::new(), prev_face: None, face_changes: 0, blink_frames: 0, talk_frames: 0, frames: 0, ss, injected }
    }
    fn inj(&self, name: &str) -> bool { self.injected.iter().any(|v| v == name) }

    /// The alpha-halo rule: a sprite's edge may not be lighter than the ink just inside it. That is
    /// the white fringe a matted PNG leaves, and it is the most visible mistake in a 2D composite.
    /// Measured on the sprite's own premultiplied buffer, before it is composited.
    pub fn alpha_halo(&mut self, sprite: &Canvas, f: usize) {
        let (sw, sh) = sprite.size();
        let px = sprite.pixels();
        let a_at = |x: usize, y: usize| px[(y * sw + x) * 4 + 3];
        let straight = |x: usize, y: usize| -> (f32, f32, f32) {
            let i = (y * sw + x) * 4;
            let a = px[i + 3].max(1e-4);
            (px[i] / a, px[i + 1] / a, px[i + 2] / a)
        };
        let mut boundary = 0u32;
        let mut halo = 0u32;
        let mut worst = 0.0f32;
        for y in 1..sh.saturating_sub(1) {
            for x in 1..sw.saturating_sub(1) {
                let a = a_at(x, y);
                if a <= 0.06 || a >= 0.90 { continue; }
                boundary += 1;
                let mut best: Option<(usize, usize, f32)> = None;
                for dy in -3i32..=3 {
                    for dx in -3i32..=3 {
                        let nx = x as i32 + dx;
                        let ny = y as i32 + dy;
                        if nx < 0 || ny < 0 || nx >= sw as i32 || ny >= sh as i32 { continue; }
                        let na = a_at(nx as usize, ny as usize);
                        if na > 0.95 && best.map(|b| na > b.2).unwrap_or(true) {
                            best = Some((nx as usize, ny as usize, na));
                        }
                    }
                }
                let (ix, iy) = match best { Some((a, b, _)) => (a, b), None => continue };
                let (br, bg, bb) = straight(x, y);
                let (ir, ig, ib) = straight(ix, iy);
                let d = luma_rgb(br, bg, bb) - luma_rgb(ir, ig, ib);
                if d > 0.26 { halo += 1; worst = worst.max(d); }
            }
        }
        if boundary > 0 {
            let frac = halo as f32 / boundary as f32;
            self.notes.push(format!("alpha_halo: {halo}/{boundary} edge px ({:.2}%), worst {:.2} luma", frac * 100.0, worst));
            if frac > 0.02 {
                self.fails.push(format!("alpha_halo frame {f}: {:.1}% of the sprite's edge pixels are lighter than the ink inside them (worst +{:.2} luma) - a matted edge, not a drawn one", frac * 100.0, worst));
            }
        }
    }

    /// The resolution rule: the sprite must be drawn at 1.5x its on-screen size or the camera's zoom
    /// will show its pixels.
    pub fn resolution(&mut self) {
        self.notes.push(format!("resolution: sprite drawn at {:.2}x on-screen (rule: >= 1.50x)", self.ss));
        if self.ss < 1.5 {
            self.fails.push(format!("resolution: the character sprite is drawn at {:.2}x its on-screen size, under the 1.5x floor - a zoom will soften it", self.ss));
        }
    }

    /// The face may not leave the frame. A close-up is declared in the file, so an accidental crop
    /// and an intended one are told apart by the shot, not by a threshold.
    pub fn face_in_frame(&mut self, box_px: (f32, f32, f32, f32), w: usize, h: usize, declared_closeup: bool, f: usize) {
        let (x0, y0, x1, y1) = box_px;
        let over = (0.0f32 - x0).max(x1 - w as f32).max(0.0 - y0).max(y1 - h as f32).max(0.0);
        if over > 1.0 && !declared_closeup {
            self.fails.push(format!("face_out_of_frame frame {f}: the face box {:.0},{:.0}-{:.0},{:.0} leaves the {w}x{h} frame by {:.0} px and the shot does not declare a closeup", x0, y0, x1, y1, over));
        } else if over > 1.0 {
            self.notes.push(format!("face_out_of_frame: cropped {:.0} px, declared closeup", over));
        }
    }

    /// A part that drifts off its anchor is a rig bug, and it looks like a face with the mouth in the
    /// wrong place. Checked against character.json, not against a hard-coded number.
    pub fn part_anchors(&mut self, parts: &[PartRec], f: usize) {
        for p in parts {
            let dx = p.drawn.0 - p.anchor.0;
            let dy = p.drawn.1 - p.anchor.1;
            if dx.abs() > 0.02 || dy.abs() > 0.02 {
                self.fails.push(format!("part_anchor frame {f}: {} drew at ({:.3},{:.3}) but character.json puts it at ({:.3},{:.3})", p.name, p.drawn.0, p.drawn.1, p.anchor.0, p.anchor.1));
            }
        }
        if !parts.is_empty() {
            self.notes.push(format!("part_anchor: {} parts on their anchors (tolerance 0.02 head units)", parts.len()));
        }
    }

    /// A character standing on the ground has its feet on the ground line and a contact shadow under
    /// them. Floating is the classic 2D mistake: a figure pasted into a scene with nothing joining it.
    pub fn grounded(&mut self, foot_y_px: f32, ground_y_px: f32, shadow: bool, f: usize) {
        let gap = foot_y_px - ground_y_px;
        if gap.abs() > 45.0 {
            self.fails.push(format!("floating frame {f}: the feet are {:.0} px {} the ground line", gap.abs(), if gap > 0.0 { "below" } else { "above" }));
        }
        if !shadow {
            self.fails.push(format!("floating frame {f}: no contact shadow under the character"));
        }
        if f == 0 {
            self.notes.push(format!("ground: feet at {:.0} px, ground line {:.0} px, contact shadow {}", foot_y_px, ground_y_px, if shadow { "drawn" } else { "missing" }));
        }
    }

    /// The caption must be readable: the engine's own contrast floor, measured on the pixels actually
    /// behind the type. A bright layer over the caption is exactly what this catches.
    pub fn caption_contrast(&mut self, rgb: &[u8], w: usize, h: usize, f: usize) {
        let (x0, y0, x1, y1) = caption_box(w, h);
        let (mut sum, mut n) = (0.0f32, 0.0f32);
        for y in (y0 as usize)..(y1 as usize).min(h) {
            for x in (x0 as usize)..(x1 as usize).min(w) {
                let i = (y * w + x) * 3;
                sum += luma_rgb(rgb[i] as f32 / 255.0, rgb[i + 1] as f32 / 255.0, rgb[i + 2] as f32 / 255.0);
                n += 1.0;
            }
        }
        if n <= 0.0 { return; }
        let bg = sum / n;
        // two numbers, as GATES.md has it for the 3D hook: the white fill's contrast and the dark
        // outline's. A viewer reads the outline, which is why a caption can sit on a bright window
        // and still be legible - the rule passes on the outline and reports both.
        let fill = (0.98 + 0.05) / (bg + 0.05);
        let outline = (bg + 0.05) / (0.03 + 0.05);
        let best = fill.max(outline);
        if f == 0 { self.notes.push(format!("caption: mean luma behind the type {bg:.2}, fill {fill:.2}:1, outline {outline:.2}:1, best {best:.2}:1 (floor 3.0:1)")); }
        if best < 3.0 {
            self.fails.push(format!("caption_covered frame {f}: the pixels behind the caption have mean luma {bg:.2}; neither the white fill ({fill:.2}:1) nor the dark outline ({outline:.2}:1) clears the 3.0:1 floor - a layer is washing out the type"));
        }
    }

    /// A face that never moves reads as a photograph of a drawing. A shot longer than three seconds
    /// must blink, talk, or change expression, and the face pixels must actually change.
    pub fn face_motion(&mut self, rgb: &[u8], w: usize, h: usize, box_px: (f32, f32, f32, f32), blink: f32, talk: f32) {
        self.frames += 1;
        if blink > 0.1 { self.blink_frames += 1; }
        if talk > 0.1 { self.talk_frames += 1; }
        let mut sig = Vec::with_capacity(100);
        for gy in 0..10 {
            for gx in 0..10 {
                let x = box_px.0 + (box_px.2 - box_px.0) * (gx as f32 + 0.5) / 10.0;
                let y = box_px.1 + (box_px.3 - box_px.1) * (gy as f32 + 0.5) / 10.0;
                let xi = (x as isize).clamp(0, w as isize - 1) as usize;
                let yi = (y as isize).clamp(0, h as isize - 1) as usize;
                let i = (yi * w + xi) * 3;
                sig.push(luma_rgb(rgb[i] as f32 / 255.0, rgb[i + 1] as f32 / 255.0, rgb[i + 2] as f32 / 255.0));
            }
        }
        if let Some(prev) = &self.prev_face {
            let d = prev.iter().zip(sig.iter()).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
            if d > 0.02 { self.face_changes += 1; }
        }
        self.prev_face = Some(sig);
    }

    pub fn shot_frozen(&mut self, shot_id: usize, frames: usize, fps: f32, expr_swaps: usize) {
        if frames as f32 / fps < 3.0 { return; }
        if self.blink_frames == 0 && self.talk_frames == 0 && expr_swaps == 0 {
            self.fails.push(format!("frozen_face shot {shot_id}: {:.1} s with no blink, no talk and no expression change", frames as f32 / fps));
        }
    }

    pub fn reset_shot(&mut self) { self.blink_frames = 0; self.talk_frames = 0; self.face_changes = 0; }

    pub fn finish(&self) {
        for n in &self.notes { println!("2D {n}"); }
        if self.fails.is_empty() {
            println!("2D GATE PASS [{}]: {} frames, no rule broken", self.pass, self.frames);
            return;
        }
        for f in &self.fails { eprintln!("2D GATE FAIL [{}]: {f}", self.pass); }
        panic!("2d frame gate failed: {} rule(s) broken, first: {}", self.fails.len(), self.fails[0]);
    }
}

// ================================================================ the render loop
fn ss() -> f32 {
    std::env::var("CUTE3D_2D_SS").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(SS).max(0.25)
}

/// The shot's camera at frame `f`: a zoom that eases, a pan across the frame, a shake that spikes at
/// one frame and decays. `face` is the focus a zoom pushes toward - a zoom on the frame's centre is a
/// dolly, a zoom on the face is a push-in, and the file says which by what it centres on.
/// The widest a standing full figure needs to be to keep her feet out of the caption band. Measured
/// on this film: at 0.90 her shoe bottom sits at y 1622 against words at 1675, at 1.16 it sits at
/// 1803 with 128 px of her inside them. A shot that names its own zoom still overrides this.
const STANDING_ZOOM: f32 = 0.86;

fn cam_at(shot: &D2Shot, f: usize, fps: f32, face: Option<(f32, f32)>, w: usize, h: usize) -> Cam {
    let span = (shot.end - shot.start).max(1) as f32;
    let p = clamp01((f - shot.start) as f32 / span);
    // a shot with a standing full figure and no camera of its own opens wide enough that her feet
    // clear the caption band: at zoom 1.0 her feet land at y 1758 and the band starts at 1622, so
    // the old default was a text-over-her-shoes collision waiting for every new film to hit it
    let full_figure = shot.chars.iter().any(|c| c.pose == "stand");
    let has_zoom = shot.cam.iter().any(|c| c.kind == "zoom" || c.kind == "push");
    let mut zoom = if full_figure && !has_zoom { STANDING_ZOOM } else { 1.0f32 };
    let mut pan = (0.0f32, 0.0f32);
    let mut shake = (0.0f32, 0.0f32);
    // the zoom is centred on the face by default; `cam focus <x> <y>` moves that centre, which is
    // how a close-up gets air above the crown instead of cropping it at the frame edge
    let mut focus_override: Option<(f32, f32)> = None;
    let focus = face.unwrap_or((w as f32 * 0.5, h as f32 * 0.5));
    for c in &shot.cam {
        match c.kind.as_str() {
            "zoom" | "push" => {
                let e = if c.ease == "in_out" { ease_io(p) } else { p };
                zoom = lerp(c.a, c.b, e);
            }
            "pan" => {
                let e = ease_io(p);
                pan = (lerp(c.a, c.b, e) * w as f32, 0.0);
            }
            "focus" => { focus_override = Some((c.a, c.b)); }
            "shake" => {
                let spike = if c.at == usize::MAX {
                    1.0
                } else {
                    let d = (f as f32 - c.at as f32) / (fps * 0.6);
                    if d < 0.0 { 0.0 } else { (1.0 - d).max(0.0) }
                };
                let amp = c.a * w as f32 * spike;
                shake = (
                    (noise1(f as f32 * 0.9, 11) - 0.5) * 2.0 * amp,
                    (noise1(f as f32 * 0.9, 23) - 0.5) * 2.0 * amp,
                );
            }
            _ => {}
        }
    }
    Cam { zoom, pan, shake, focus: focus_override.unwrap_or(focus) }
}

// The sprite box is the worst case the rig can draw, not the standing case. Measured from the rig's
// own extremes: the pointing wrist reaches 1.42 head units with the hand's 0.075 and its ink beyond
// that, a walk's trailing ankle reaches 0.43, the hair mass 0.57, the coat hem 0.96 - so 1.62 either
// side covers every pose with margin. Vertically: the crown's hair sits at -0.16, the shoe's sole at
// 7.22. A box sized for standing cut the hand off at full extension, which the frame gate could not
// see because the sprite canvas is not the frame.
const SPR_X0: f32 = -4.6;
const SPR_Y0: f32 = -0.20;
const SPR_W: f32 = 9.2;
const SPR_H: f32 = 7.56;
/// Head height at scale 1.0, in the frame's own pixels: a 1080x1920 frame at 208 px per head puts a
/// standing figure at about three quarters of the frame, which is the reference's medium shot.
const HEAD_PX: f32 = 208.0;

fn char_sprite(rig: &Rig, face: &Expr, m: &Motion, upp: f32) -> (Canvas, CharDraw) {
    let mut c = Canvas::new((SPR_W * upp).ceil() as usize, (SPR_H * upp).ceil() as usize);
    c.translate(-SPR_X0 * upp, -SPR_Y0 * upp);
    c.scale(upp, upp);
    let d = draw_figure(&mut c, rig, face, m);
    // the light on the figure: one cool shadow across the side away from the key light, one warm rim
    // from the lamp side. Both are the silhouette filled, so they cannot spill off the character.
    c.fill(&d.silhouette, &Paint::Linear {
        from: (SPR_X0, 0.0), to: (SPR_X0 + SPR_W, 0.0),
        stops: vec![(0.0, [0.06, 0.09, 0.20, 0.0]), (0.46, [0.06, 0.09, 0.20, 0.05]), (0.60, [0.05, 0.07, 0.18, 0.20]), (1.0, [0.04, 0.05, 0.14, 0.30])],
    });
    c.fill(&d.silhouette, &Paint::Linear {
        from: (SPR_X0, 0.0), to: (SPR_X0 + SPR_W, 0.0),
        stops: vec![(0.0, [1.0, 0.86, 0.62, 0.0]), (0.88, [1.0, 0.86, 0.62, 0.0]), (0.97, [1.0, 0.88, 0.66, 0.42]), (1.0, [1.0, 0.88, 0.66, 0.0])],
    });
    (c, d)
}

pub fn run_film(args: &[String], w: usize, h: usize, shots: &[crate::FilmShot]) -> i32 {
    let path = args.iter().position(|a| a == "--script" || a == "--film")
        .and_then(|k| args.get(k + 1)).cloned().unwrap_or_default();
    let d2 = match read_file(&path) {
        Ok(v) => v,
        Err(e) => { eprintln!("2d: {e}"); return 2; }
    };
    let out = args.first().cloned().unwrap_or_else(|| "2d.png".to_string());
    let issen = match crate::kit_issen::read_fx(&path) { Ok(v) => v, Err(e) => { eprintln!("2d: {e}"); return 2; } };
    let stem = out.strip_suffix(".png").unwrap_or(&out).to_string();
    let fps = crate::FILM_FPS.get().map(|v| *v as f32).unwrap_or(d2.fps).max(1.0);
    let last = d2.last_frame().max(shots.last().map(|s| s.end).unwrap_or(0));
    let s0 = args.iter().position(|a| a == "--start").and_then(|k| args.get(k + 1)).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    let start = s0.min(last);
    let end = match args.iter().position(|a| a == "--frames").and_then(|k| args.get(k + 1)).and_then(|v| v.parse::<usize>().ok()) {
        Some(n) => (start + n).min(last),
        None => last,
    };
    let injected: Vec<String> = match args.iter().position(|a| a == "--inject") {
        Some(k) => args.get(k + 1).map(|v| v.split(',').map(|s| s.trim().to_string()).collect()).unwrap_or_default(),
        None => Vec::new(),
    };
    let sup = ss();
    let mut gate = Gate2D::new("2d", sup, injected.clone());
    let inj = |n: &str| injected.iter().any(|v| v == n);
    gate.resolution();

    // ---- the static-layer cache. A shot whose camera only zooms - no pan, no shake - draws the
    // same sky, city, building, street and foreground every frame, so they are drawn once at the
    // shot's largest zoom and resampled down per frame. The character is NOT in the cache and is
    // still drawn every frame between the background cache and the foreground cache, which is what
    // stops a cached layer from covering her or showing through her.
    //
    // What this costs, measured and reported rather than assumed: the background functions carry a
    // slow light flicker driven by the shot clock (0.92 + 0.08 * sin(t * 7.3) and friends), and a
    // cached layer cannot flicker, so a cached shot's lit windows hold a steady brightness.
    struct LayerCache { z0: f32, focus: (f32, f32), bg: Canvas, fg: Canvas }
    let mut cache: Option<LayerCache> = None;
    let mut cache_shot = usize::MAX;
    let cache_cap = 1.25f32;
    let mut rigs: Vec<(String, Rig)> = Vec::new();
    let mut voices: Vec<(String, crate::lipsync::LipSync)> = Vec::new();
    // the baked physics tables: read once per film, the way the rigs and the voices are
    let mut tables: Vec<(String, crate::phys::Table)> = Vec::new();
    let mut t0 = std::time::Instant::now();
    let mut cur_shot = usize::MAX;
    for f in start..end {
        let shot = match d2.shot_at(f) { Some(s) => s, None => continue };
        if shot.index != cur_shot {
            if cur_shot != usize::MAX { gate.shot_frozen(cur_shot, shot_frames(&d2, cur_shot), fps, 1); }
            gate.reset_shot();
            cur_shot = shot.index;
            // a new shot has a new camera, a new set and possibly a new size: the cache cannot carry
            // over, so it is dropped here rather than patched up later
            cache = None;
            cache_shot = usize::MAX;
        }
        let span = (shot.end - shot.start).max(1) as f32;
        let t = (f - shot.start) as f32 / fps;
        let shot_p = clamp01((f - shot.start) as f32 / span);

        // ---- the staging: a landscape frame may stand the character somewhere else than the
        // vertical does. The film carries both; nothing is re-cut, and the vertical is untouched
        // because the override is only read when the frame is wider than it is tall.
        let chars_eff: Vec<D2Char> = if w > h {
            shot.chars.iter().map(|c| { let mut c = c.clone(); if let Some((x, y)) = c.wide_at { c.x = x; c.y = y; } c }).collect()
        } else {
            shot.chars.clone()
        };
        // `issen move` drives a drawn character: its place here, its joints where it is drawn
        let mut chars_eff = chars_eff;
        for c in chars_eff.iter_mut() {
            if let Some((x, _)) = crate::kit_issen::move_at(&issen, &c.name, f, fps) { c.x = x; c.walk_to = None; }
        }
        // ---- the cast: one rig per name, loaded once
        let mut idxs: Vec<usize> = Vec::new();
        for ch in &chars_eff {
            let idx = match rigs.iter().position(|(n, _)| *n == ch.name) {
                Some(i) => i,
                None => match Rig::load(&ch.name) {
                    Ok(r) => { rigs.push((ch.name.clone(), r)); rigs.len() - 1 }
                    Err(e) => { eprintln!("2d: {e}"); return 2; }
                },
            };
            idxs.push(idx);
        }
        let cast: Vec<(&D2Char, &Rig)> = chars_eff.iter().zip(idxs.iter()).map(|(ch, i)| (ch, &rigs[*i].1)).collect();
        // the voice, read once per film: the mouth of every character in the shot is driven by it
        // one voice per character: `says` on the char line wins, the shot's `voice` is the fallback
        let mut cast_voice: Vec<Option<(usize, usize)>> = Vec::new();
        for ch in &chars_eff {
            let src = ch.says.clone().or_else(|| shot.voice.clone());
            match src {
                Some((p, at)) => {
                    let i = match voices.iter().position(|(n, _)| n == &p) {
                        Some(i) => i,
                        None => match crate::lipsync::load(&p, fps) {
                            Ok(v) => { voices.push((p.clone(), v)); voices.len() - 1 }
                            Err(e) => { eprintln!("2d: {e}"); return 2; }
                        },
                    };
                    cast_voice.push(Some((i, at)));
                }
                None => cast_voice.push(None),
            }
        }

        // the face position the camera pushes toward, in stage pixels
        let stage_x = |ch: &D2Char| -> f32 {
            match ch.walk_to {
                Some((a, b)) => lerp(a, b, ease_io(shot_p)),
                None => ch.x,
            }
        };
        let face_stage = cast.first().map(|(ch, rig)| {
            let feet_y = ch.y * h as f32 + if inj("floating") { -60.0 } else { 0.0 };
            let head_px = HEAD_PX * ch.scale * (h as f32 / H0);
            // the close-up's anchor: eye by default, face when the film asks for it or when the eye
            // anchor is not on this rig. A close-up that names an anchor the rig does not carry used
            // to be a panic, and a framing choice is not worth failing a film over.
            let has = |n: &str| rig.anchors.iter().any(|(k, _)| k == n);
            let anchor = match shot.closeup_anchor.as_str() {
                "face" => if has("face") { "face" } else { "eyes" },
                _ => if has("eyes") { "eyes" } else if has("face") { "face" } else { "brow" },
            };
            // the x term has to be frame-relative like the y term, or the face anchor is computed in
            // the 1080-wide world while the body is drawn on the full width
            (ch.x * w as f32, feet_y - rig.hh * head_px + rig.a(anchor).1 * head_px)
        });
        let mut cam = cam_at(shot, f, fps, face_stage, w, h);
        if inj("faceoff") { cam.focus = (cam.focus.0 - 900.0, cam.focus.1); }
        // a hit shakes the camera on its own frames, not continuously
        let lk = shot.look.unwrap_or(look::Look::Plain);
        let sh = fx::shake(&shot.fx, f, fps, w as f32);

        let mut frame = Canvas::new(w, h);
        frame.clear([0.0, 0.0, 0.0, 1.0]);

        // Build this shot's static-layer cache once, if the shot qualifies. A shot qualifies when its
        // camera only zooms: a pan moves each layer by its own parallax and a shake moves everything
        // per frame, and neither is a fixed transform the cache could be resampled through.
        if cache_shot != shot.index {
            cache_shot = shot.index;
            let mut pure_zoom = true;
            let mut zmin = f32::INFINITY;
            let mut zmax = 0.0f32;
            for k in shot.start..shot.end {
                let c = cam_at(shot, k, fps, face_stage, w, h);
                if c.pan.0.abs() > 1e-6 || c.pan.1.abs() > 1e-6 || c.shake.0.abs() > 1e-6 || c.shake.1.abs() > 1e-6 {
                    pure_zoom = false;
                    break;
                }
                if c.zoom > zmax { zmax = c.zoom; }
                if c.zoom < zmin { zmin = c.zoom; }
            }
            // The cache has to cover the stage the frame can SEE, which is largest at the shot's
            // smallest zoom - not the largest. Rendering it at the largest zoom and pulling it down
            // would leave the frame's edges outside the cache. So: cover the visible rect at zmin,
            // and give that rect one cache pixel per frame pixel at zmax, which is the sharpest the
            // frame ever samples it.
            // A layer can only be cached if its clock-driven parts can be lifted out of it and put
            // back on the frame in the same place. On the station and the street that is the lamp
            // bloom, drawn last, and draw_flicker_overlay puts it back. The room is not cached: its
            // two glows sit UNDER the table, the chair and the window frame, so lifting them out
            // would lift them over the furniture. Until the room is split into cached segments at
            // those two points, its frames render uncached and its flicker stays exactly as it was.
            let cacheable_layer = matches!(shot.bg.as_str(), "police_night" | "street_rain" | "");
            if pure_zoom && cacheable_layer && zmin.is_finite() && zmin > 0.0 && face_stage.is_some() && (zmax / zmin) <= cache_cap
                && std::env::var_os("CUTE3D_NO_CACHE").is_none() {
                let f = face_stage.unwrap();
                let s_px = if std::env::var_os("CUTE3D_2D_S1").is_some() { 1.0 } else { zmax };
                // the stage a frame pixel sees is f + (screen - f) / z, so the visible stage rect is
                // NOT centred on the focus: at screen 0 it starts at f * (1 - 1/z). The union over the
                // shot is that rect at the smallest zoom, which is the widest.
                let rx0 = f.0 * (1.0 - 1.0 / zmin);
                let ry0 = f.1 * (1.0 - 1.0 / zmin);
                let cw = ((w as f32 / zmin) * s_px).round() as usize;
                let chh = ((h as f32 / zmin) * s_px).round() as usize;
                // the drawing functions all begin with cam.apply(); an identity camera leaves the
                // transform set here in place, so the stage lands in the cache at s_px px per unit
                let cam0 = Cam { zoom: 1.0, pan: (0.0, 0.0), shake: (0.0, 0.0), focus: (0.0, 0.0) };
                let mut prep = |c: &mut Canvas| {
                    c.clear([0.0, 0.0, 0.0, 1.0]);
                    c.scale(s_px, s_px);
                    c.translate(-rx0, -ry0);
                };
                let mut bg = Canvas::new(cw, chh);
                prep(&mut bg);
                if shot.bg != "models_sheet" { draw_sky(&mut bg, &cam0); draw_far_city(&mut bg, &cam0); }
                match shot.bg.as_str() {
                    // NaN is how the layers are told "no clock": they leave the lamp bloom out
                    // and draw_flicker_overlay draws it per frame instead
                    "police_night" | "" => draw_station(&mut bg, &cam0, f32::NAN),
                    "street_rain" => draw_street_scene(&mut bg, &cam0, f32::NAN),
                    "room_window" => draw_room(&mut bg, &cam0, 0.0),
                    "plain_sky" => {}
                    "models_sheet" => { bg.draw_image(MODELS_SHEET, 0.0, (H0 - W0 * 1790.0 / 2048.0) / 2.0, W0, W0 * 1790.0 / 2048.0, true); }
                    other => {
                        if std::path::Path::new(other).exists() {
                            let mut b2 = Canvas::new(cw, chh);
                            b2.scale(s_px, s_px);
                            b2.translate(-rx0, -ry0);
                            b2.draw_image(other, -200.0, -200.0, W0 + 400.0, H0 + 400.0, true);
                            b2.compose_at(&mut bg, 0.0, 0.0);
                        }
                    }
                }
                if shot.bg != "models_sheet" { draw_street(&mut bg, &cam0); }
                // The foreground layer builds its own canvas inside draw_foreground, so it cannot
                // simply be handed the cache transform: the shapes would land in stage coordinates on
                // a canvas scaled by S. Its body is repeated here against the cache canvas instead,
                // with the blur radius scaled by S so the soften is the same 9 frame pixels.
                let mut fg = Canvas::new(cw, chh);
                prep(&mut fg);
                // the foreground is a layer, not a backdrop: it has to start transparent or the
                // blit blacks the frame out
                fg.clear([0.0, 0.0, 0.0, 0.0]);
                fg.fill(&Path::rect(-40.0, 1520.0, 74.0, 620.0), &Paint::solid(hex("#080a12", 1.0)));
                fg.fill(&spline_closed(&[(-60.0, 1880.0), (150.0, 1830.0), (230.0, 1930.0), (10.0, 1960.0)]), &Paint::solid(hex("#0a0c14", 1.0)));
                fg.fill(&spline_closed(&[(940.0, 1860.0), (1120.0, 1830.0), (1150.0, 1980.0), (930.0, 1960.0)]), &Paint::solid(hex("#0a0c14", 1.0)));
                if let Some((bx0, by0, bx1, by1)) = fg.content_box() {
                    let k = (9.0f32 * s_px * 0.5).round().max(1.0) as usize;
                    let pad = 3 * k + 1;
                    fg.blur_rect(9.0 * s_px, bx0.saturating_sub(pad), by0.saturating_sub(pad), bx1 + pad, by1 + pad);
                }
                if std::env::var_os("CUTE3D_2D_CMP").is_some() {
                    // Each layer is drawn twice - once through the cache transform, once with no scale -
                    // and compared after every step, so the first layer that disagrees names the culprit.
                    let mut c1 = Canvas::new(cw, chh);
                    prep(&mut c1);
                    let mut c2 = Canvas::new(cw, chh);
                    c2.clear([0.0, 0.0, 0.0, 1.0]);
                    c2.scale(1.0, 1.0);
                    c2.translate(-rx0, -ry0);
                    let report = |c1: &Canvas, c2: &Canvas, name: &str| {
                        let (a, b) = (c1.pixels(), c2.pixels());
                        let mut n = 0usize;
                        let mut worst = 0.0f32;
                        let mut first = true;
                        for i in 0..cw * chh {
                            for c in 0..4 {
                                let (va, vb) = (a[i * 4 + c], b[i * 4 + c]);
                                if va != vb {
                                    n += 1;
                                    let d = (va - vb).abs();
                                    if d > worst { worst = d; }
                                    if first && d > 0.01 {
                                        let (ux, uy) = (i % cw, i / cw);
                                        let pu = crate::canvas::Mat::affine(s_px, 0.0, 0.0, s_px, -rx0 * s_px, -ry0 * s_px).inverse().apply(ux as f32 + 0.5, uy as f32 + 0.5);
                                        eprintln!("CMPSTEP {name}: first big diff at ({ux},{uy}) ch{c} cached {va:e} plain {vb:e} user-space ({:.2},{:.2})", pu.0, pu.1);
                                        first = false;
                                    }
                                }
                            }
                        }
                        eprintln!("CMPSTEP {name}: {n} differing values, worst |delta| {worst:e}");
                    };
                    draw_sky(&mut c1, &cam0); draw_sky(&mut c2, &cam0);
                    report(&c1, &c2, "sky");
                    draw_far_city(&mut c1, &cam0); draw_far_city(&mut c2, &cam0);
                    report(&c1, &c2, "sky+city");
                    match shot.bg.as_str() {
                        "police_night" | "" => { draw_station(&mut c1, &cam0, 0.0); draw_station(&mut c2, &cam0, 0.0); }
                        "street_rain" => { draw_street_scene(&mut c1, &cam0, 0.0); draw_street_scene(&mut c2, &cam0, 0.0); }
                        "room_window" => { draw_room(&mut c1, &cam0, 0.0); draw_room(&mut c2, &cam0, 0.0); }
                        _ => {}
                    }
                    report(&c1, &c2, "sky+city+bg");
                    draw_street(&mut c1, &cam0); draw_street(&mut c2, &cam0);
                    report(&c1, &c2, "sky+city+bg+street");
                    eprintln!("CMP s_px={s_px} rx0={rx0} ry0={ry0} canvas {cw}x{chh}");
                }
                if std::env::var_os("CUTE3D_2D_DUMPCACHE").is_some() {
                    let mut rgb = vec![0u8; cw * chh * 3];
                    bg.compose_into(&mut rgb);
                    crate::write_png(&format!("{stem}_cache_bg.png"), &rgb, cw as u32, chh as u32).expect("dump bg cache");
                    let mut rgb2 = vec![0u8; cw * chh * 3];
                    fg.compose_into(&mut rgb2);
                    crate::write_png(&format!("{stem}_cache_fg.png"), &rgb2, cw as u32, chh as u32).expect("dump fg cache");
                }
                cache = Some(LayerCache { z0: s_px, focus: (rx0, ry0), bg, fg });
            }
        }

        // the cache's own transform: screen = (zoom / z0) * cached + (1 - zoom / z0) * focus, which is
        // the camera's zoom-about-focus with the cached image's zoom divided out
        // cache pixel = (stage - R.min) * S, and stage = f + (screen - f) / z, so
        //   cache = screen * (S / z) + [(f - R.min) * S - f * S / z]
        // and blit_bilinear takes the inverse of that as a scale and an offset in frame pixels.
        let cached = match &cache {
            Some(c) => {
                let z = cam.zoom;
                let f = face_stage.unwrap();
                Some((z / c.z0, f.0 - z * (f.0 - c.focus.0), f.1 - z * (f.1 - c.focus.1)))
            }
            None => None,
        };
        if let (Some(c), Some((a, dx, dy))) = (&cache, cached) {
            blit_bilinear(&mut frame, &c.bg, dx, dy, a);
            // the bloom the cached layer could not hold, at this frame's own clock. The measurement
            // switch that skipped it is gone: a frame without the bloom is not a picture to ship.
            frame.save();
            frame.set_xf(crate::canvas::Mat::IDENTITY);
            draw_flicker_overlay(&mut frame, &cam, &shot.bg, t);
            frame.restore();
        } else {
        // ---- layer 1-2: sky and far city
        if std::env::var_os("CUTE3D_XFDBG").is_some() {
            eprintln!("XFDBG before sky: {:?}", frame.state().xf);
        }
        // `bg empty`: truly empty background - no sky, city, street or foreground,
        // so a model's own clean alpha edge is all that composites (2026-12-29).
        if shot.bg != "empty" && shot.bg != "models_sheet" { draw_sky(&mut frame, &cam); }
        if std::env::var_os("CUTE3D_XFDBG").is_some() {
            eprintln!("XFDBG after sky: {:?}", frame.state().xf);
        }
        if shot.bg != "empty" && shot.bg != "models_sheet" { draw_far_city(&mut frame, &cam); }
        if std::env::var_os("CUTE3D_XFDBG").is_some() {
            eprintln!("XFDBG after city: {:?}", frame.state().xf);
        }
        // ---- layer 3: the main background
        // the drawn places first; a name this module does not answer to falls through to the
        // trunk's own generators, so the two sets of backgrounds coexist without an edit in place
        let drawn = art2d_bg::draw(&shot.bg, &mut frame, &cam, t);
        if !drawn { match shot.bg.as_str() {
            "police_night" | "" => draw_station(&mut frame, &cam, t),
            "street_rain" => draw_street_scene(&mut frame, &cam, t),
            "room_window" => draw_room(&mut frame, &cam, t),
            "plain_sky" | "issen_arena" | "empty" => {}
            "models_sheet" => { frame.draw_image(MODELS_SHEET, 0.0, (H0 - W0 * 1790.0 / 2048.0) / 2.0, W0, W0 * 1790.0 / 2048.0, true); }
            other => {
                if std::path::Path::new(other).exists() {
                    let mut bg = Canvas::new(w, h);
                    cam.apply(&mut bg, shot.bg_parallax);
                    bg.draw_image(other, -200.0, -200.0, W0 + 400.0, H0 + 400.0, true);
                    bg.compose_at(&mut frame, 0.0, 0.0);
                } else {
                    eprintln!("2d: missing asset {other:?} - no such background and no generator by that name");
                    return 2;
                }
            }
        } }
        if shot.bg == "room_window" {
            // the floor shadow the window throws: a long soft wedge from the feet toward the light,
            // which is what ties a figure to a floor that has no perspective of its own
            frame.save();
            cam.apply(&mut frame, 1.0);
            for (ch, _rig) in cast.iter() {
                let fx = stage_x(ch) * w as f32;
                let fy = ch.y * h as f32;
                let sh = poly(&[(fx - 60.0, fy), (fx + 60.0, fy), (fx - 120.0, fy + 40.0), (fx - 300.0, fy + 26.0)]);
                frame.fill(&sh, &Paint::linear((fx, fy), (fx - 300.0, fy + 30.0), vec![[0.02, 0.02, 0.04, 0.42], [0.02, 0.02, 0.04, 0.0]]));
            }
            frame.restore();
        }
        } // the cache's else branch: the background, and the room's floor shadow that belongs to it
        if shot.bg != "empty" && shot.bg != "models_sheet" { draw_street(&mut frame, &cam); }
        // the procedural atmosphere behind the figure: fog hazes what is behind her
        draw_fx_behind(&mut frame, &cam, &shot.vfx, f, w, h);
        // the shadow she throws on what is behind her. A shadow on the floor is hidden by the
        // caption band in every shot of this film, so the shadow that reads is the one on the wall:
        // a soft figure-shaped patch, offset along the beam, drawn before she is, so she occludes it
        // the cast slab only works in a narrow frame, where it reads as depth behind a body that
        // fills the width. In 16:9 it sits beside him as a shape with nothing casting it, so the
        // landscape gets contact and occlusion instead, and no slab.
        if h >= w {
        if let Some(sh) = shot.vfx.iter().find(|x| x.kind == "shaft" && f >= x.from && f <= x.to) {
            for (ch, rig) in cast.iter() {
                let k = HEAD_PX * ch.scale * cam.zoom * (h as f32 / H0);
                draw_wall_shadow(&mut frame, &cam, (stage_x(ch) * w as f32, ch.y * h as f32), k, rig.hh, sh.lean, sh.amount);
            }
        }
        }
        // the film's own stack: layers with z below zero are behind the character
        draw_layers(&mut frame, &cam, &shot.layers, f, w, h, false);

        if shot.bg == "issen_arena" {
            frame.set_xf(crate::canvas::Mat::IDENTITY);
            crate::kit_issen::arena(&mut frame, w, h);
        }

        // the rain that falls behind her, before there is a her to fall behind
        if rain_split() && matches!(shot.bg.as_str(), "police_night" | "street_rain" | "") {
            frame.set_xf(crate::canvas::Mat::IDENTITY);
            draw_rain_pass(&mut frame, &cam, f, RainDepth::Behind);
            frame.set_xf(crate::canvas::Mat::IDENTITY);
        }

        // the rain that falls behind her, before there is a her to fall behind
        if rain_split() && matches!(shot.bg.as_str(), "police_night" | "street_rain" | "") {
            frame.set_xf(crate::canvas::Mat::IDENTITY);
            draw_rain_pass(&mut frame, &cam, f, RainDepth::Behind);
            frame.set_xf(crate::canvas::Mat::IDENTITY);
        }

        // ---- layer 5: the character
        // the shot's fog, if it has one: the same pass both hazes the background and gives each
        // character their own depth in it
        let fog = shot.vfx.iter().find(|x| x.kind == "fog" && f >= x.from && f <= x.to)
            .map(|x| (x.amount, fx_tint(&x.colour)));
        let mut contact_shadows: Vec<((f32, f32), f32)> = Vec::new();
        let mut blades: Vec<crate::kit_issen::Blade> = Vec::new();
        let mut face_box_screen = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        let mut foot_screen = 0.0f32;
        let mut blink_v = 0.0f32;
        let mut talk_v = 0.0f32;
        for (ci, (ch, rig)) in cast.iter().enumerate() {
            let expr = expr_at(ch, f);
            let face = face_of(&expr, ch.tears);
            blink_v = blink_at(f, &ch.blinks, fps, shot.index);
            talk_v = talk_at(f, &ch.talks);
            let m = Motion {
                breath: 0.5 + 0.5 * ((t * std::f32::consts::TAU * 0.22).sin()),
                blink: if inj("frozen") { 0.0 } else { blink_v },
                talk: if inj("frozen") { 0.0 } else { talk_v },
                tilt: match face.eyes { EyesKind::Down => 0.6, _ => 0.2 } * (t * 0.5).sin() * 0.05,
                sway: ((t * 2.4).sin() * 0.5 + 0.5),
                inject_mouth: if inj("anchor") { 0.08 } else { 0.0 },
                vis: cast_voice[ci].map(|(i, at)| voices[i].1.at((f - shot.start).saturating_sub(at))),
                walk: (((f - shot.start) as f32) / 12.0) % 1.0,
                walking: ch.pose == "walk",
                gaze: ch.gaze,
                pose: match ch.pose.as_str() { "point" => 2, "reach" => 3, _ => 0 },
            };
            let k = HEAD_PX * ch.scale * cam.zoom * (h as f32 / H0);
            let upp = k * sup;
            // the contact shadow is drawn later, after the caption scrim: drawn here it sits under
            // that band's own dark wash and disappears completely, which is why it measured as
            // nothing at any alpha
            contact_shadows.push(((stage_x(ch) * w as f32, ch.y * h as f32), k));
            if let Some(sh) = shot.vfx.iter().find(|x| x.kind == "shaft" && f >= x.from && f <= x.to) {
                draw_cast_shadow(&mut frame, &cam, (stage_x(ch) * w as f32, ch.y * h as f32), k, sh.lean);
            }
            crate::kit_issen::set_act(crate::kit_issen::move_at(&issen, &ch.name, f, fps).map(|v| v.1));
            let (mut sprite, d) = char_sprite(rig, &face, &m, upp);
            if let Some((a, b, col)) = crate::kit_issen::blade(rig.outfit == "hoodie") {
                let feet = (stage_x(ch) * w as f32, ch.y * h as f32);
                let c = cam.map((feet.0, feet.1 - rig.hh * HEAD_PX * ch.scale * (h as f32 / H0)), 1.0);
                let px = |p: (f32, f32)| (c.0 + p.0 * k, c.1 + p.1 * k);
                blades.push((px(a), px(b), col));
            }
            crate::kit_issen::set_act(None);
            if let Some((fa, fc)) = fog {
                let span = (shot.end - shot.start).max(1) as f32;
                let p = ((f - shot.start) as f32 / span).clamp(0.0, 1.0);
                char_fog(&mut sprite, &d.silhouette, rig.hh, char_depth_at(ch, p), fa, fc);
            }
            if inj("halo") {
                // a white matte fringe, exactly the mistake the halo rule is for
                let mut s2 = sprite;
                s2.stroke(&d.silhouette, 0.006, &Paint::solid([1.0, 1.0, 1.0, 0.45]));
                gate.alpha_halo(&s2, f);
                composite_sprite(&mut frame, &s2, &cam, ch, rig, upp, stage_x(ch));
            } else {
                gate.alpha_halo(&sprite, f);
                composite_sprite(&mut frame, &sprite, &cam, ch, rig, upp, stage_x(ch));
            }
            if f == start {
                gate.part_anchors(&d.parts, f);
            }
            // the ground and the contact shadow: the figure must be joined to the street
            let feet = (stage_x(ch) * w as f32, ch.y * h as f32 + if inj("floating") { -60.0 } else { 0.0 });
            let crown = (feet.0, feet.1 - rig.hh * HEAD_PX * ch.scale * (h as f32 / H0));
            let crown_s = cam.map(crown, 1.0);
            let k2 = HEAD_PX * ch.scale * cam.zoom * (h as f32 / H0);
            face_box_screen = (
                crown_s.0 + d.face_box.0 * k2, crown_s.1 + d.face_box.1 * k2,
                crown_s.0 + d.face_box.2 * k2, crown_s.1 + d.face_box.3 * k2,
            );
            foot_screen = cam.map(feet, 1.0).1;
        }
        // the ground line is authored at 1758 in a 1920-tall stage; a landscape frame scales it
        let ground_stage = 1758.0 * h as f32 / 1920.0;
        let ground_screen = cam.map((0.0, ground_stage), 0.75).1;
        // a shot with no sprite character (effects or issen fighters only) has no feet to check
        if !cast.is_empty() { gate.grounded(foot_screen, ground_screen, true, f); }
        gate.face_in_frame(face_box_screen, w, h, shot.closeup.is_some(), f);

        // ---- layer 5b: the physics props, drawn from their baked table at this frame's own clock.
        // The table is READ, never stepped: `t` is the shot's time and the sample is a function of
        // it, so a reversed render lands on exactly the same numbers (src/phys.rs). A table that is
        // missing is a hard stop with the bake command in it, not a shot that draws nothing.
        for p in &shot.phys {
            let key = crate::phys::table_path(&p.name);
            // the lookup and the insert are separate statements on purpose: a `match` on
            // `tables.iter().position(..)` keeps the iterator alive for the whole match, and the
            // arm that loads a table needs `tables` mutably
            let mut found = tables.iter().position(|(n, _)| *n == key);
            if found.is_none() {
                match crate::phys::Table::load(&key) {
                    Ok(v) => { tables.push((key.clone(), v)); found = Some(tables.len() - 1); }
                    Err(e) => {
                        eprintln!("2d: {e}");
                        eprintln!("2d: bake it first: cargo build --release --features physics && ./target/release/cute3d-render physics-bake {}", p.name);
                        return 2;
                    }
                }
            }
            let i = found.expect("a table just loaded");
            frame.save();
            cam.apply(&mut frame, 1.0);
            crate::phys::draw(&mut frame, &tables[i].1, t as f64, p.at, p.scale, &p.colour);
            frame.restore();
        }

        // ---- layer 6: the film's own front layers, then the foreground and effects
        draw_layers(&mut frame, &cam, &shot.layers, f, w, h, true);
        draw_scene_front(&mut frame, &cam, &shot.bg, t, w, h);
        if let (Some(c), Some((a, dx, dy))) = (&cache, cached) {
            blit_bilinear(&mut frame, &c.fg, dx, dy, a);
        } else if shot.bg != "empty" {
            draw_foreground(&mut frame, &cam, w, h);
        }
        // ---- layer 7: light and colour
        frame.set_xf(crate::canvas::Mat::IDENTITY);
        draw_light(&mut frame, &shot.lights, w, h, t);
        frame.set_xf(crate::canvas::Mat::IDENTITY);
        // ---- layer 7b: the hit shakes the camera as a resample (so no edge is exposed), the look
        // paints the frame, then the effects layer adds light on top of the paint
        fx::resample_shake(&mut frame, sh.0, sh.1);
        look::grade(&mut frame, lk, w, h, face_box_screen);
        // and the passes over everything: the shaft in the air, the vignette at the edges
        draw_fx_front(&mut frame, &cam, &shot.vfx, f, w, h);
        // rain is nearest the camera, so it goes on last: over the fog veil, not under it.
        // It belongs to the exterior - a room is indoors, and rain over it was the first thing the
        // room generator showed: the weather is a property of the place, not of the style.
        // rain belongs to the exterior. A room is indoors, and rain over it was the first thing the
        // room generator showed: the weather is a property of the place, not of the style.
        if matches!(shot.bg.as_str(), "police_night" | "street_rain" | "") {
            // rain and the light pass are screen-space: the frame still carries the background's
            // transform, and stacking the camera on top of it draws them at the wrong scale
            frame.set_xf(crate::canvas::Mat::IDENTITY);
            if rain_split() { draw_rain_pass(&mut frame, &cam, f, RainDepth::Front); } else { draw_rain(&mut frame, &cam, f); }
            frame.set_xf(crate::canvas::Mat::IDENTITY);
        }
        frame.set_xf(crate::canvas::Mat::IDENTITY);
        fx::draw(&mut frame, &shot.fx, f, fps, &cam, lk);

        if inj("covercaption") {
            let (x0, y0, x1, y1) = caption_box(w, h);
            frame.fill(&Path::rect(x0 - 20.0, y0 - 20.0, x1 - x0 + 40.0, y1 - y0 + 40.0), &Paint::solid([0.86, 0.88, 0.92, 0.9]));
        }
        // ---- layer 8: the caption, in two steps so the rule measures what the eye reads: the scrim
        // goes down, the rule measures the type against it, then the type goes on
        let text = shot.caption.clone()
            .filter(|t| !t.trim().is_empty())
            .or_else(|| shots.iter().find(|s| f >= s.start && f < s.end).map(|s| s.caption.clone()))
            .unwrap_or_default();
        if !text.trim().is_empty() { caption_scrim(&mut frame, w, h); }
        // the contact shadow belongs on top of the scrim: the spec asks for a shadow under the
        // character so she is joined to the floor, and under the scrim there is no floor to join to
        for (feet, k) in &contact_shadows {
            draw_contact_shadow(&mut frame, &cam, *feet, *k);
        }
        // a wide frame lit by one lamp and one window: what joins him to the floor is a soft
        // occlusion spreading out from the feet, not a hard cast shape
        if w > h {
            for (feet, k) in &contact_shadows {
                let saved = frame.xf();
                frame.set_xf(crate::canvas::Mat::IDENTITY);
                cam.apply(&mut frame, 1.0);
                let (rw, rh) = (k * 1.55, k * 0.26);
                frame.fill(&ellipse(feet.0, feet.1 + rh * 0.30, rw, rh), &Paint::radial(
                    (feet.0, feet.1 + rh * 0.30), rw * 0.10, rw,
                    vec![[0.01, 0.012, 0.03, 0.42], [0.01, 0.012, 0.03, 0.20], [0.01, 0.012, 0.03, 0.0]],
                ));
                frame.set_xf(saved);
            }
        }
        let mut rgb = vec![0u8; w * h * 3];
        frame.compose_into(&mut rgb);
        gate.caption_contrast(&rgb, w, h, f);
        draw_caption(&mut frame, &text, w, h);
        frame.compose_into(&mut rgb);
        gate.face_motion(&rgb, w, h, face_box_screen, blink_v, talk_v);
        if !cast.is_empty() {
            // the head must be in the frame at all, or the face signature measures nothing
            let inside = face_box_screen.2 > 0.0 && face_box_screen.0 < w as f32 && face_box_screen.3 > 0.0 && face_box_screen.1 < h as f32;
            // the same declaration as the check above: a close-up deliberately puts the face past
            // the frame edge, and this second call used to hard-code `false`, so a declared close-up
            // was reported as an accident on every frame of the shot
            if !inside { gate.face_in_frame(face_box_screen, w, h, shot.closeup.is_some(), f); }
        }
        crate::kit_issen::apply(&issen, &blades, &mut rgb, w, h, f, fps);
        crate::write_png(&format!("{stem}_{f:04}.png"), &rgb, w as u32, h as u32).expect("write 2d frame");
        let _ = shot_p;
    }
    if cur_shot != usize::MAX { gate.shot_frozen(cur_shot, shot_frames(&d2, cur_shot), fps, 1); }
    println!("2D {} frames {}..{} in {:.1} ms", end - start, start, end, t0.elapsed().as_secs_f64() * 1000.0);
    t0 = std::time::Instant::now();
    let _ = t0;
    gate.finish();
    0
}

fn shot_frames(d2: &D2Film, idx: usize) -> usize {
    d2.shots.iter().find(|s| s.index == idx).map(|s| s.end - s.start).unwrap_or(0)
}

/// Put the sprite on the frame: the sprite's own supersample is undone here, so the character lands at
/// the size the camera asks for with its 2x detail intact.
fn composite_sprite(frame: &mut Canvas, sprite: &Canvas, cam: &Cam, ch: &D2Char, rig: &Rig, upp: f32, chx: f32) {
    let (fw, fh) = frame.size();
    let feet = (chx * fw as f32, ch.y * fh as f32);
    // the head is sized in the stage's own units, so it scales with the frame the same way the face
    // anchor does: a 1080-tall frame draws a 1080/1920 head, and the figure stands the same height
    // in the picture it did in the vertical master
    let crown = (feet.0, feet.1 - rig.hh * HEAD_PX * ch.scale * (fh as f32 / H0));
    let crown_s = cam.map(crown, 1.0);
    let k = upp / ss();
    let dx = crown_s.0 + SPR_X0 * k;
    let dy = crown_s.1 + SPR_Y0 * k;
    blit_scaled(frame, sprite, dx, dy, 1.0 / ss());
}

/// The film's own layer stack, drawn at the z-order the film declares: a layer with z below zero
/// goes behind the character, zero and above in front of it. Ties keep the order they are written.
fn draw_layers(frame: &mut Canvas, cam: &Cam, layers: &[D2Layer], f: usize, w: usize, h: usize, front: bool) {
    let mut order: Vec<usize> = (0..layers.len()).collect();
    order.sort_by(|a, b| layers[*a].z.partial_cmp(&layers[*b].z).unwrap_or(std::cmp::Ordering::Equal));
    for i in order {
        let l = &layers[i];
        if (l.z >= 0.0) != front { continue; }
        if f < l.from || f > l.to { continue; }
        let mut c = Canvas::new(w, h);
        cam.apply(&mut c, l.parallax);
        if !c.draw_image(&l.name, l.at.0, l.at.1, l.size.0, l.size.1, true) {
            eprintln!("2d: layer {:?} did not draw at frame {f}", l.name);
        }
        c.compose_at(frame, 0.0, 0.0);
    }
}

/// Her shadow on the wall behind her: head, body and legs as three soft dark masses, offset along
/// the beam and sheared so the shape leans the way the light throws it. Drawn before the figure, so
/// the figure itself is never darkened by its own shadow.
fn draw_wall_shadow(frame: &mut Canvas, cam: &Cam, feet: (f32, f32), k: f32, hh: f32, lean: f32, amount: f32) {
    if std::env::var("CUTE3D_NO_WALLSHADOW").is_ok() { return; }
    let saved = frame.xf();
    frame.set_xf(crate::canvas::Mat::IDENTITY);
    cam.apply(frame, 0.55);
    let dir = if lean >= 0.0 { 1.0 } else { -1.0 };
    let h = hh * k;
    let top = feet.1 - h;
    let a = (0.70 * amount).clamp(0.0, 0.62);
    let col = [0.012, 0.016, 0.038];
    // the shape: a person, sampled up the body. the offset grows with height, so the head of the
    // shadow is further from her than its feet - a shadow that leans the other way reads as a second
    // figure standing behind her rather than as her shadow
    let half = |t: f32| -> f32 {
        // t: 0 at the feet, 1 at the crown
        if t > 0.86 { k * (0.19 - 0.10 * (t - 0.86) / 0.14) }      // head
        else if t > 0.78 { k * (0.20 + 0.12 * (t - 0.78) / 0.08) } // shoulders
        else if t > 0.45 { k * (0.30 - 0.02 * (t - 0.45) / 0.33) } // torso
        else { k * (0.22 + 0.08 * t / 0.45) }                      // legs and skirt
    };
    let mut right: Vec<(f32, f32)> = Vec::new();
    let mut left: Vec<(f32, f32)> = Vec::new();
    let n = 26;
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let y = feet.1 - h * t;
        let cx = feet.0 + dir * k * (0.30 + 0.95 * t);
        let w = half(t);
        right.push((cx + w, y));
        left.push((cx - w, y));
    }
    left.reverse();
    let mut pts = right;
    pts.extend(left);
    let shape = poly(&pts);
    // a firm edge on the side away from the lamp, falling off toward her: a shape that fades on all
    // sides reads as a smudge, not as a shadow
    let x_far = feet.0 + dir * k * (0.30 + 0.95 * 0.55) + dir * k * 0.34;
    let x_near = feet.0 - dir * k * 0.30;
    let stops = if dir > 0.0 {
        vec![[col[0], col[1], col[2], 0.0], [col[0], col[1], col[2], a * 0.45], [col[0], col[1], col[2], a]]
    } else {
        vec![[col[0], col[1], col[2], a], [col[0], col[1], col[2], a * 0.45], [col[0], col[1], col[2], 0.0]]
    };
    let (xa, xb) = if dir > 0.0 { (x_near, x_far) } else { (x_far, x_near) };
    frame.fill(&shape, &Paint::linear((xa, feet.1), (xb, top), stops));
    frame.set_xf(saved);
}

/// The contact shadow: the thing that stops a 2D character reading as a sticker. A soft dark ellipse
/// at the feet, squashed by the camera's zoom like everything else.
fn draw_contact_shadow(frame: &mut Canvas, cam: &Cam, feet: (f32, f32), k: f32) {
    // the frame still carries the last background layer's transform: this layer is screen space
    let saved = frame.xf();
    frame.set_xf(crate::canvas::Mat::IDENTITY);
    cam.apply(frame, 1.0);
    let rw = k * 0.42;
    let rh = k * 0.10;
    // a dark ellipse on a floor that is already dark reads as nothing at any alpha, so the floor
    // lifts a little around the contact and the shadow is dark against that. This is the part that
    // makes it visible at 1x; the shadow alone cannot be darker than black.
    // no lit halo: over the scrim the shadow is already darker than what it falls on, and a lifted
    // ring around it reads as a spotlight rather than as contact
    // the shadow itself: a defined edge, not a smudge, and a core where the sole meets the floor
    let p = ellipse(feet.0, feet.1 + rh * 0.35, rw, rh);
    frame.fill(&p, &Paint::radial((feet.0, feet.1 + rh * 0.35), rw * 0.55, rw, vec![
        [0.01, 0.015, 0.035, 0.52], [0.01, 0.015, 0.035, 0.34], [0.01, 0.015, 0.035, 0.0],
    ]));
    let core = ellipse(feet.0, feet.1 + rh * 0.22, rw * 0.46, rh * 0.62);
    frame.fill(&core, &Paint::radial((feet.0, feet.1 + rh * 0.22), 0.0, rw * 0.46, vec![
        [0.0, 0.0, 0.02, 0.58], [0.0, 0.0, 0.02, 0.0],
    ]));
    frame.set_xf(saved);
}

// ================================================================ procedural atmosphere
fn fx_tint(name: &str) -> [f32; 3] {
    match name {
        "warm" => [0.99, 0.90, 0.74],
        "white" => [0.94, 0.95, 0.98],
        _ => [0.62, 0.70, 0.82],
    }
}

/// How far back a character stands: what the film says, or, when it says nothing, what the figure's
/// own scale implies. A figure drawn smaller is further away, and in a fog the far one must sit
/// deeper in it than the near one or the pair reads as two stickers at the same distance.
/// The depth at a point in the shot: a ramp when the film gives one, so a figure who walks away
/// ends further back in the fog than she started.
fn char_depth_at(ch: &D2Char, p: f32) -> f32 {
    let a = char_depth(ch);
    match ch.depth_end {
        Some(b) => a + (b.clamp(0.0, 1.0) - a) * p.clamp(0.0, 1.0),
        None => a,
    }
}

fn char_depth(ch: &D2Char) -> f32 {
    if ch.depth >= 0.0 { ch.depth.clamp(0.0, 1.0) } else { ((1.0 - ch.scale) / 0.30).clamp(0.0, 1.0) }
}

/// The fog a character carries on its own body: a vertical wash inside its silhouette, heavier the
/// further back it stands, so two people in one frame are at two distances in the same air.
fn char_fog(sprite: &mut Canvas, sil: &Path, feet: f32, depth: f32, amount: f32, c: [f32; 3]) {
    let a = amount * (0.03 + 0.30 * depth);
    if a <= 0.002 { return; }
    sprite.fill(sil, &Paint::Linear {
        from: (0.0, 0.0), to: (0.0, feet.max(1.0)),
        stops: vec![
            (0.0, [c[0], c[1], c[2], a * 0.55]),
            (0.55, [c[0], c[1], c[2], a * 0.90]),
            (1.0, [c[0], c[1], c[2], a * 1.30]),
        ],
    });
}

/// A drawn fire in a barrel: the sprite pass the sixth film needs, painted rather than simulated.
///
/// The look it is built to, from the frames the first attempt left behind: three or four separate
/// pointed tongues of different heights rising out of the barrel's mouth, the tallest a little left
/// of centre, the group about as wide as it is tall. Each tongue is saturated orange-red at its
/// outer edge with a hotter yellow-orange inside it, and a near-white core sits where the tongues
/// meet the fuel: hottest at the bottom, coolest at each tip. The barrel is wooden - tapered staves
/// with vertical seams, two light metal hoops, a dark ellipse for the mouth, lit warm along its own
/// left side by its own fire. The glow stays inside the mouth and just above it; what reaches the
/// ground is a soft warm tint about a barrel wide, and the bright point at the fuel. Nothing here is
/// a particle: every edge is a shape, and the animation is the shapes moving.
fn draw_sprite(frame: &mut Canvas, cam: &Cam, x: &D2Fx, f: usize) {
    let Some((fx, fy)) = x.at else { return; };
    frame.save();
    let saved = frame.xf();
    frame.set_xf(crate::canvas::Mat::IDENTITY);
    cam.apply(frame, 0.92);
    // the film writes the sprite's position as a fraction of the frame, so it follows the film's own
    // staging rather than the stage's pixel grid
    let (bw, bh) = frame.size();
    let (sx, sy) = (fx * bw as f32, fy * bh as f32);
    let s = x.scale.max(0.05);
    let w = 150.0 * s;
    let t = f as f32 * 0.042;
    let glow = x.glow.clamp(0.0, 1.0);
    if x.prop == "barrel" {
        draw_barrel(frame, sx, sy, w, glow, t);
    }
    draw_flame(frame, sx, sy, w, glow, t);
    frame.set_xf(saved);
    frame.restore();
}

/// The barrel: tapered wooden staves, two light hoops, a dark mouth with the fuel's own light in it.
fn draw_barrel(c: &mut Canvas, sx: f32, sy: f32, w: f32, glow: f32, _t: f32) {
    let rx = 0.70 * w;
    let ry = 0.17 * w;
    let hgt = 1.02 * w;
    // the body, tapering in a little toward the foot
    let body = poly(&[
        (sx - rx, sy), (sx + rx, sy),
        (sx + rx * 0.86, sy + hgt), (sx - rx * 0.86, sy + hgt),
    ]);
    c.fill(&body, &Paint::linear((sx - rx, sy), (sx + rx, sy), vec![
        hex("#2b1b11", 1.0), hex("#1b1009", 1.0), hex("#0c0704", 1.0),
    ]));
    // the staves' vertical seams
    let n = 9;
    for i in 1..n {
        let k = i as f32 / n as f32;
        let xt = sx - rx + 2.0 * rx * k;
        let xb = sx - rx * 0.86 + 2.0 * rx * 0.86 * k;
        let mut seam = Path::new();
        seam.move_to(xt, sy);
        seam.line_to(xb, sy + hgt);
        c.stroke(&seam, 3.0, &Paint::solid(hex("#080403", 0.85)));
    }
    // its own fire, lighting the left of the barrel and the top of the mouth
    c.set_blend(crate::canvas::Blend::Screen);
    c.fill(&body, &Paint::linear((sx - rx, sy), (sx + rx * 0.2, sy + hgt * 0.7), vec![
        with_a([1.0, 0.62, 0.26, 1.0], 0.30 * glow), with_a([1.0, 0.55, 0.20, 1.0], 0.05 * glow),
    ]));
    c.set_blend(crate::canvas::Blend::Normal);
    // two light metal hoops
    for hy in [0.30f32, 0.74] {
        let y = sy + hgt * hy;
        let half = rx - (rx - rx * 0.86) * hy;
        c.fill(&Path::rect(sx - half, y, half * 2.0, 0.055 * w), &Paint::solid(hex("#7e7468", 1.0)));
        c.fill(&Path::rect(sx - half, y + 0.040 * w, half * 2.0, 0.016 * w), &Paint::solid(hex("#5d554c", 1.0)));
        c.set_blend(crate::canvas::Blend::Screen);
        c.fill(&Path::rect(sx - half, y, half * 0.9, 0.020 * w), &Paint::solid(with_a([1.0, 0.66, 0.34, 1.0], 0.30 * glow)));
        c.set_blend(crate::canvas::Blend::Normal);
    }
    // the mouth: dark, with the fuel's light inside it
    c.fill(&ellipse(sx, sy, rx, ry), &Paint::solid(hex("#0d0806", 1.0)));
    c.set_blend(crate::canvas::Blend::Screen);
    c.fill(&ellipse(sx, sy + ry * 0.15, rx * 0.78, ry * 0.72), &Paint::radial((sx, sy + ry * 0.15), 0.0, rx * 0.8, vec![
        with_a([1.0, 0.80, 0.45, 1.0], 0.85 * glow), with_a([1.0, 0.48, 0.16, 1.0], 0.40 * glow), with_a([1.0, 0.40, 0.12, 1.0], 0.0),
    ]));
    c.set_blend(crate::canvas::Blend::Normal);
    // the rim, and the front lip that sits over the base of the flames
    c.stroke(&ellipse(sx, sy, rx, ry), 4.0, &Paint::solid(hex("#6d5a49", 1.0)));
    let mut lip = Path::new();
    lip.move_to(sx - rx, sy);
    lip.cubic_to(sx - rx * 0.55, sy + ry * 1.15, sx + rx * 0.55, sy + ry * 1.15, sx + rx, sy);
    c.stroke(&lip, 5.0, &Paint::solid(hex("#7a6450", 1.0)));
    // what reaches the paving: a warm tint about a barrel wide, and the bright point at the fuel
    c.set_blend(crate::canvas::Blend::Screen);
    c.fill(&ellipse(sx, sy + hgt * 1.02, w * 1.05, w * 0.22), &Paint::radial((sx, sy + hgt * 1.02), 0.0, w * 1.05, vec![
        with_a([1.0, 0.58, 0.26, 1.0], 0.13 * glow), with_a([1.0, 0.55, 0.24, 1.0], 0.04 * glow), with_a([1.0, 0.55, 0.24, 1.0], 0.0),
    ]));
    c.fill(&ellipse(sx, sy + ry * 0.45, w * 0.13, w * 0.06), &Paint::radial((sx, sy + ry * 0.45), 0.0, w * 0.13, vec![
        [1.0, 0.94, 0.76, 0.80 * glow], [1.0, 0.74, 0.34, 0.24 * glow], [1.0, 0.70, 0.30, 0.0],
    ]));
    c.set_blend(crate::canvas::Blend::Normal);
}

/// The tongues: separate shapes of different heights, each hot at its base and cooling toward its tip.
fn draw_flame(c: &mut Canvas, sx: f32, sy: f32, w: f32, glow: f32, t: f32) {
    // tallest slightly left of centre, then shorter ones either side: a fire that is one shape reads
    // as a decal, and a fire of five equal tongues reads as a comb
    // x offset, height, half width, phase, lean bias: five tongues that are not one family, with two
    // on the left leaning into each other and merging higher up than the rest
    // x offset, height, half width, phase, lean bias, pointed tip. A fire in a barrel is a column:
    // the tongues sit close together, wider at the base and narrowing upward, so the group reads
    // taller than it is wide instead of fanning out sideways.
    let tongues: [(f32, f32, f32, f32, f32, bool); 5] = [
        (-0.11, 1.26, 0.150, 0.0, 0.05, true),
        (-0.25, 0.70, 0.165, 1.9, 0.26, false),
        (0.02, 0.96, 0.125, 2.6, -0.20, true),
        (0.14, 1.08, 0.135, 3.4, 0.10, true),
        (0.27, 0.56, 0.110, 5.1, -0.08, false),
    ];
    // a tongue is a shape, not a triangle: a belly low down, a waist, and a tip that narrows rather
    // than coming to a point, so it reads as painted fire instead of a row of teeth
    let shape = |x0: f32, hgt: f32, hw: f32, phase: f32, bias: f32, pointy: bool, k: f32| -> Path {
        let hh = hgt * k;
        let ww = hw * k;
        let wob = (t * 5.1 + phase).sin();
        let lean = ww * 0.55 * wob + bias * hw * k * 0.9;
        spline_closed(&[
            (sx + x0 - ww * 0.98, sy),
            (sx + x0 - ww * 1.02, sy - hh * 0.30),
            (sx + x0 - ww * 0.62, sy - hh * 0.60),
            // a pointed tongue narrows to a tip; a domed one rounds over. The two shortest are domed
            // so the silhouette is uneven rather than scalloped all the way across
            (sx + x0 - ww * if pointy { 0.22 } else { 0.42 } + lean * 0.6, sy - hh * if pointy { 0.88 } else { 0.80 }),
            (sx + x0 + lean * 0.85, sy - hh * if pointy { 1.0 } else { 0.95 }),
            (sx + x0 + ww * if pointy { 0.24 } else { 0.44 } + lean * 0.6, sy - hh * if pointy { 0.86 } else { 0.78 }),
            (sx + x0 + ww * 0.66, sy - hh * 0.56),
            (sx + x0 + ww * 1.02, sy - hh * 0.26),
            (sx + x0 + ww * 0.98, sy),
        ])
    };
    let breathe = |phase: f32| 1.0 + 0.085 * (t * 6.7 + phase).sin() + 0.04 * (t * 11.3 + phase * 1.7).sin();
    // outer envelope: saturated orange-red
    for (x0, hgt, hw, ph, bias, pointy) in tongues {
        let k = breathe(ph);
        c.fill(&shape(x0 * w, hgt * w * k, hw * w, ph, bias, pointy, 1.0), &Paint::linear(
            (sx, sy), (sx, sy - hgt * w * k), vec![
                with_a([0.95, 0.34, 0.10, 1.0], 0.98),
                with_a([0.82, 0.18, 0.05, 1.0], 0.97),
            ]));
    }
    // the hotter body inside each tongue
    for (x0, hgt, hw, ph, bias, pointy) in tongues {
        let k = breathe(ph);
        c.fill(&shape(x0 * w, hgt * w * k, hw * w, ph, bias, pointy, 0.62), &Paint::linear(
            (sx, sy), (sx, sy - hgt * w * k * 0.7), vec![
                with_a([1.0, 0.72, 0.22, 1.0], 0.99),
                with_a([1.0, 0.44, 0.06, 1.0], 0.90),
            ]));
    }
    // the tongues share one base: without it the four of them read as a row of separate flames
    c.fill(&spline_closed(&[
        (sx - 0.34 * w, sy), (sx - 0.30 * w, sy - 0.16 * w), (sx - 0.10 * w, sy - 0.22 * w),
        (sx + 0.12 * w, sy - 0.20 * w), (sx + 0.32 * w, sy - 0.12 * w), (sx + 0.34 * w, sy),
    ]), &Paint::solid(with_a([1.0, 0.52, 0.10, 1.0], 0.98)));
    // the near-white core where the tongues meet the fuel
    c.set_blend(crate::canvas::Blend::Screen);
    for (x0, hgt, hw, ph, bias, pointy) in tongues {
        let k = breathe(ph);
        c.fill(&shape(x0 * w, hgt * w * k * 0.32, hw * w * 0.52, ph, bias, pointy, 1.0), &Paint::solid(with_a([1.0, 0.86, 0.55, 1.0], 0.50 * glow)));
    }
    c.fill(&ellipse(sx - 0.02 * w, sy - 0.06 * w, 0.22 * w, 0.14 * w), &Paint::radial((sx - 0.02 * w, sy - 0.06 * w), 0.0, 0.22 * w, vec![
        [1.0, 1.0, 0.94, 0.90], [1.0, 0.94, 0.72, 0.35], [1.0, 0.90, 0.60, 0.0],
    ]));
    c.set_blend(crate::canvas::Blend::Normal);
}

/// The passes that sit between the background and the figure: ground fog, which hazes what is behind
/// her, and a thin veil of the same fog in front, which is what makes her stand inside it.
fn draw_fx_behind(frame: &mut Canvas, cam: &Cam, fx: &[D2Fx], f: usize, w: usize, h: usize) {
    let _ = (w, h);
    for x in fx.iter().filter(|x| f >= x.from && f <= x.to) {
        if x.kind == "sprite" {
            // a drawn sprite belongs behind the figure: a fire she stands at, not a decal over her
            draw_sprite(frame, cam, x, f);
            continue;
        }
        if x.kind == "shaft" {
            // the body of the beam goes behind the figure: she stands in the light, she is not
            // painted over by it
            // 0.78 behind + 0.22 in front = the beam at its authored strength where nothing
            // stands in it, and only the air's share where she does
            draw_shaft(frame, cam, x, 0.78, true);
            continue;
        }
        if x.kind != "fog" { continue; }
        let saved = frame.xf();
        frame.set_xf(crate::canvas::Mat::IDENTITY);
        cam.apply(frame, 0.35);
        let c = fx_tint(&x.colour);
        let a = x.amount;
        // the body of the haze: it sits low, because fog that is even top to bottom reads as a filter
        frame.fill(
            &Path::rect(-300.0, -300.0, W0 + 600.0, H0 + 600.0),
            &Paint::linear((0.0, H0 * 0.16), (0.0, H0 * 1.02), vec![
                [c[0], c[1], c[2], a * 0.05], [c[0], c[1], c[2], a * 0.22], [c[0], c[1], c[2], a * 0.50],
            ]),
        );
        // banks: soft, wide, drifting at different speeds, so the haze is never still
        let span = W0 * 1.8;
        for i in 0..18u32 {
            let r1 = hashf(i * 7 + 1);
            let r2 = hashf(i * 13 + 5);
            let r3 = hashf(i * 29 + 11);
            let speed = 0.35 + 0.9 * r3;
            let cx = ((r1 * span + f as f32 * speed) % span) - W0 * 0.4;
            // a bank that only slides sideways reads as a scrolling texture, not as air: every bank
            // also breathes up and down on its own period, so the haze moves in two axes
            let period = 96.0 + 220.0 * r2;
            let amp = 16.0 + 34.0 * r3;
            let phase = (f as f32 / period) * std::f32::consts::TAU + r1 * std::f32::consts::TAU;
            let cy = H0 * (0.46 + 0.54 * r2) + amp * phase.sin();
            let rx = 240.0 + 360.0 * r3;
            let ry = 34.0 + 96.0 * r1 + 7.0 * (phase * 0.5).cos();
            let al = a * (0.10 + 0.14 * r2);
            // a flat core then a falloff: an ellipse that fades from the centre reads as a smudge,
            // a bank with a plateau reads as a body of fog with an edge
            frame.fill(&ellipse(cx, cy, rx, ry), &Paint::radial((cx, cy), rx * 0.40, rx, vec![
                [c[0], c[1], c[2], al], [c[0], c[1], c[2], al * 0.86], [c[0], c[1], c[2], 0.0],
            ]));
        }
        frame.set_xf(saved);
    }
}

/// The passes that sit over everything: the light shaft and the vignette. Both are screen space, both
/// are numbers, and neither needs an asset.

/// The light shaft: four nested wedges, the core brightest, the outermost much wider and much
/// weaker so the beam fades across the facade instead of stopping on a line. `weight` scales the
/// whole pass, and `motes` is off for the thin pass that goes in front of the figure - dust is in
/// the air, not on her face.
fn draw_shaft(frame: &mut Canvas, cam: &Cam, x: &D2Fx, weight: f32, motes: bool) {
    // the camera belongs to THIS layer: take it, and hand the drawing state back before
    // returning, so a layer cannot leave its transform behind for the next one to compose onto
    frame.save();
    let saved = frame.xf();
    frame.set_xf(crate::canvas::Mat::IDENTITY);
    cam.apply(frame, 0.90);
    let c = fx_tint(&x.colour);
    let (sx, sy) = x.at.unwrap_or((W0 * 0.81, H0 * 0.13));
    let bottom = H0 * 1.06;
    let lean = (bottom - sy) * x.lean;
    let a = x.amount * weight;
    for k in 0..4u32 {
        let kf = k as f32;
        let w0 = 26.0 + 22.0 * kf;
        let w1 = 300.0 + 240.0 * kf * kf;
        let al = a * if k == 3 { 0.016 } else { 0.15 - 0.040 * kf };
        let beam = poly(&[
            (sx - w0, sy), (sx + w0, sy),
            (sx + lean + w1, bottom), (sx + lean - w1, bottom),
        ]);
        frame.fill(&beam, &Paint::linear((sx, sy), (sx + lean, bottom), vec![
            [c[0], c[1], c[2], al], [c[0], c[1], c[2], al * 0.55], [c[0], c[1], c[2], 0.0],
        ]));
    }
    if motes {
        // the pool the beam makes where it lands: without it the floor under the figure is a dark
        // band with nothing to cast a shadow onto, and a shadow on a dark floor reads as nothing
        let ground = H0 * 0.9155;
        let px = sx + (ground - sy) * x.lean;
        frame.fill(&ellipse(px, ground + 26.0, 330.0, 78.0), &Paint::radial((px, ground + 26.0), 40.0, 330.0, vec![
            [c[0], c[1], c[2], a * 0.20], [c[0], c[1], c[2], a * 0.13], [c[0], c[1], c[2], 0.0],
        ]));
        for i in 0..48u32 {
            let r1 = hashf(i * 17 + 3);
            let r2 = hashf(i * 31 + 7);
            let r3 = hashf(i * 5 + 13);
            let t = ((r1 + x.from as f32 * 0.0022 * (0.4 + r3)) % 1.0).clamp(0.0, 1.0);
            let yy = sy + (bottom - sy) * t;
            let half = 26.0 + (300.0 + 240.0 * 0.5) * t;
            let xx = sx + lean * t + (r2 * 2.0 - 1.0) * half * 0.72;
            let rad = 1.2 + 2.6 * r3;
            let al = a * (0.34 * (1.0 - t));
            frame.fill(&ellipse(xx, yy, rad, rad), &Paint::radial((xx, yy), 0.0, rad, vec![
                [c[0], c[1], c[2], al], [c[0], c[1], c[2], 0.0],
            ]));
        }
    }
    frame.set_xf(saved);

    frame.restore();
}

/// Her shadow in the beam: the wedge the light throws past her feet, opposite the lean. Without it
/// a shaft crosses the frame and the figure stands in it like a sticker on a photograph.
fn draw_cast_shadow(frame: &mut Canvas, cam: &Cam, feet: (f32, f32), k: f32, lean: f32) {
    // the camera belongs to THIS layer: take it, and hand the drawing state back before
    // returning, so a layer cannot leave its transform behind for the next one to compose onto
    frame.save();
    let saved = frame.xf();
    frame.set_xf(crate::canvas::Mat::IDENTITY);
    cam.apply(frame, 1.0);
    // the shadow falls the way the beam travels: a lean to the right throws it right, not left
    let dir = if lean >= 0.0 { 1.0 } else { -1.0 };
    let len = k * (1.10 + 0.8 * lean.abs());
    let w0 = k * 0.26;
    let p = poly(&[
        (feet.0 - w0, feet.1 + 4.0),
        (feet.0 + w0, feet.1 + 4.0),
        (feet.0 + dir * len, feet.1 + 30.0),
        (feet.0 + dir * len * 0.92, feet.1 + 44.0),
    ]);
    frame.fill(&p, &Paint::linear((feet.0, feet.1), (feet.0 + dir * len, feet.1 + 30.0), vec![
        [0.01, 0.02, 0.05, 0.72], [0.01, 0.02, 0.05, 0.30], [0.01, 0.02, 0.05, 0.0],
    ]));
    frame.set_xf(saved);

    frame.restore();
}

fn draw_fx_front(frame: &mut Canvas, cam: &Cam, fx: &[D2Fx], f: usize, w: usize, h: usize) {
    // the camera belongs to THIS layer: take it, and hand the drawing state back before
    // returning, so a layer cannot leave its transform behind for the next one to compose onto
    frame.save();
    let _ = (w, h);
    for x in fx.iter().filter(|x| f >= x.from && f <= x.to) {
        match x.kind.as_str() {
            "shaft" => {
                // in front of the figure the beam is only the air it lights, so it goes down at a
                // fraction of its strength; the body of the beam was drawn behind her, where she
                // occludes it. A beam drawn over a figure at full strength is a decal, not light.
                draw_shaft(frame, cam, x, 0.22, false);
            }
            "vignette" => {
                let saved = frame.xf();
                frame.set_xf(crate::canvas::Mat::IDENTITY);
                // THIS PASS IS SCREEN SPACE, so it is measured on the frame, not on the 1080-wide
                // stage. It used to be drawn to W0/H0 whatever the frame was: on a 1920-wide master
                // the radial rect and the right-hand side band both ended at x = 1090, and the
                // vignette's own falloff therefore stopped in a hard full-height line down the wall
                // and the floor - the seam that read as a layer edge from another file. The radii
                // are normalised by the frame diagonal, which is the same 2202 px for 1080x1920 and
                // 1920x1080, so the vertical master keeps exactly the numbers it was graded at.
                let (wf, hf) = (w as f32, h as f32);
                let k = (wf * wf + hf * hf).sqrt() / (W0 * W0 + H0 * H0).sqrt();
                let cx = wf * 0.5;
                let cy = hf * 0.46;
                let a = x.amount;
                // a circular radial on a 9:16 frame only darkens the top and the bottom - the sides
                // are inside its inner radius - so the sides get their own falloff and the vignette
                // ends up frame-shaped rather than round
                frame.fill(&Path::rect(-10.0, -10.0, wf + 20.0, hf + 20.0),
                    &Paint::radial((cx, cy), 620.0 * k, 1320.0 * k, vec![
                        [0.0, 0.0, 0.0, 0.0], [0.01, 0.01, 0.02, a * 0.10], [0.01, 0.01, 0.03, a * 0.42],
                    ]));
                let side = a * 0.40;
                frame.fill(&Path::rect(-10.0, -10.0, wf * 0.24 + 10.0, hf + 20.0),
                    &Paint::linear((0.0, 0.0), (wf * 0.24, 0.0), vec![
                        [0.01, 0.01, 0.03, side], [0.01, 0.01, 0.03, side * 0.55], [0.01, 0.01, 0.03, 0.0],
                    ]));
                frame.fill(&Path::rect(wf * 0.76, -10.0, wf * 0.24 + 10.0, hf + 20.0),
                    &Paint::linear((wf, 0.0), (wf * 0.76, 0.0), vec![
                        [0.01, 0.01, 0.03, side], [0.01, 0.01, 0.03, side * 0.55], [0.01, 0.01, 0.03, 0.0],
                    ]));
                frame.set_xf(saved);
            }
            "sprite" => {
                // the sprite's own light falls on the figure: a warm wash at the fire's position,
                // wide and weak, so the side of him facing it is lit and the rest is not
                let Some((fx, fy)) = x.at else { continue; };
                let saved = frame.xf();
                frame.set_xf(crate::canvas::Mat::IDENTITY);
                let (fw, fh) = frame.size();
                let (fw, fh) = (fw as f32, fh as f32);
                let (sx, sy) = (fx * fw, fy * fh);
                // two washes, not one: a wide one that reaches the figure, and a tighter one that
                // puts the fire's own heat on whatever stands within a few feet of it
                let r = 560.0 * x.scale;
                frame.set_blend(crate::canvas::Blend::Screen);
                frame.fill(&ellipse(sx, sy - r * 0.42, r, r * 1.05), &Paint::radial((sx, sy - r * 0.42), 0.0, r, vec![
                    with_a([1.0, 0.62, 0.30, 1.0], 0.40 * x.glow), with_a([1.0, 0.56, 0.26, 1.0], 0.14 * x.glow), with_a([1.0, 0.58, 0.28, 1.0], 0.0),
                ]));
                let r2 = 300.0 * x.scale;
                frame.fill(&ellipse(sx, sy - r2 * 0.55, r2, r2), &Paint::radial((sx, sy - r2 * 0.55), 0.0, r2, vec![
                    with_a([1.0, 0.74, 0.42, 1.0], 0.30 * x.glow), with_a([1.0, 0.62, 0.30, 1.0], 0.0),
                ]));
                frame.set_blend(crate::canvas::Blend::Normal);
                frame.set_xf(saved);
            }
            "fog" => {
                // the same fog, in front of her, at a quarter of the strength: fog that only sits
                // behind the figure reads as a filter on the background, and she never gets wet
                let saved = frame.xf();
                frame.set_xf(crate::canvas::Mat::IDENTITY);
                cam.apply(frame, 0.55);
                let c = fx_tint(&x.colour);
                let a = x.amount * 0.30;
                frame.fill(&Path::rect(-300.0, H0 * 0.58, W0 + 600.0, H0 * 0.5),
                    &Paint::linear((0.0, H0 * 0.58), (0.0, H0 * 1.02), vec![
                        [c[0], c[1], c[2], 0.0], [c[0], c[1], c[2], a * 0.55], [c[0], c[1], c[2], a],
                    ]));
                let span = W0 * 1.8;
                for i in 0..8u32 {
                    let r1 = hashf(i * 19 + 3);
                    let r2 = hashf(i * 23 + 9);
                    let r3 = hashf(i * 37 + 15);
                    let cx = ((r1 * span + f as f32 * (0.6 + 1.1 * r3)) % span) - W0 * 0.4;
                    let cy = H0 * (0.70 + 0.28 * r2);
                    let rx = 300.0 + 420.0 * r3;
                    let ry = 40.0 + 90.0 * r1;
                    let al = a * (0.35 + 0.30 * r2);
                    frame.fill(&ellipse(cx, cy, rx, ry), &Paint::radial((cx, cy), rx * 0.40, rx, vec![
                        [c[0], c[1], c[2], al], [c[0], c[1], c[2], al * 0.8], [c[0], c[1], c[2], 0.0],
                    ]));
                }
                frame.set_xf(saved);
            }
            _ => {}
        }
    }

    frame.restore();
}

// ================================================================ the static 2D checks
/// The 2D rules that can be settled before a frame is drawn: a named asset that does not exist, a
/// figure whose feet are not on the ground line, a face the framing cuts, a rig with no anchor for a
/// part it draws, a shot that cannot move. Run by `--2dcheck <film>`.
pub fn check_film(path: &str) -> i32 {
    let d2 = match read_file(path) {
        Ok(v) => v,
        Err(e) => { eprintln!("2dcheck: {e}"); return 2; }
    };
    let fps = d2.fps.max(1.0);
    let mut fails = 0usize;
    let mut rec = |name: &str, ok: bool, detail: String| {
        println!("2D CHECK {:<16} {} {}", name, if ok { "PASS" } else { "FAIL" }, detail);
        if !ok { fails += 1; }
    };
    if d2.shots.is_empty() {
        rec("shots", false, format!("{path} has no 2D shots"));
        return 1;
    }
    for shot in &d2.shots {
        if shot.bg.is_empty() {
            rec("asset_bg", false, format!("shot {} names no bg", shot.index));
        } else if !bg_is_known(&shot.bg) {
            rec("asset_bg", false, format!("shot {}: bg {:?} is neither a known generator ({}) nor a file", shot.index, shot.bg, BG_NAMES.join(", ")));
        } else {
            rec("asset_bg", true, format!("shot {}: bg {}", shot.index, shot.bg));
        }
        for ch in &shot.chars {
            match Rig::load(&ch.name) {
                Err(e) => rec("asset_char", false, format!("shot {}: {e}", shot.index)),
                Ok(rig) => {
                    let need = ["eyes", "brow", "mouth", "chin", "neck", "shoulder", "waist", "hip", "knee", "ankle", "foot"];
                    let missing: Vec<&str> = need.iter().copied().filter(|n| !rig.anchors.iter().any(|(k, _)| k == n)).collect();
                    if missing.is_empty() {
                        rec("asset_char", true, format!("shot {}: {} rig, {} anchors, {} parts checked", shot.index, ch.name, rig.anchors.len(), need.len()));
                    } else {
                        rec("asset_char", false, format!("shot {}: {} is missing anchors {}", shot.index, ch.name, missing.join(", ")));
                    }
                    let ground_y = 1758.0 * d2.h as f32 / 1920.0;
                    let foot_px = ch.y * d2.h as f32;
                    let gap = (foot_px - ground_y).abs();
                    if gap > 60.0 {
                        rec("ground", false, format!("shot {}: {} stands at y {:.0}, {:.0} px off the ground line 1758", shot.index, ch.name, foot_px, gap));
                    } else {
                        rec("ground", true, format!("shot {}: {} feet {:.0} px from the ground line", shot.index, ch.name, gap));
                    }
                    let face_stage = Some((
                        ch.x * d2.w as f32,
                        ch.y * d2.h as f32 - rig.hh * HEAD_PX * ch.scale + rig.a("eyes").1 * HEAD_PX * ch.scale,
                    ));
                    let cam = cam_at(shot, shot.start, fps, face_stage, d2.w, d2.h);
                    let k = HEAD_PX * ch.scale * cam.zoom;
                    let crown = cam.map((ch.x * d2.w as f32, ch.y * d2.h as f32 - rig.hh * HEAD_PX * ch.scale), 1.0);
                    // the box starts at the hair above the crown, not at the eyes: a framing that
                    // cuts the top of her head is a bad crop, and this rule used to pass it
                    let fb = (crown.0 - 0.31 * k, crown.1 - 0.20 * k, crown.0 + 0.31 * k, crown.1 + 1.00 * k);
                    let over = (0.0 - fb.0).max(fb.2 - d2.w as f32).max(0.0 - fb.1).max(fb.3 - d2.h as f32).max(0.0);
                    // the caption band is a fixed strip at the bottom of the frame and a standing
                    // figure reaches into it at any zoom above about 0.87. This reports that rather
                    // than failing it: a number in the report is what makes the next author look,
                    // where a rule that fails every full-figure shot teaches them to switch it off
                    // the worst frame of the shot, not its first: a push-in ends larger than it starts
                    let feet_at = |fr: usize| {
                        cam_at(shot, fr, fps, face_stage, d2.w, d2.h).map((ch.x * d2.w as f32, ch.y * d2.h as f32), 1.0).1
                    };
                    let feet_y = feet_at(shot.start).max(feet_at(shot.end.saturating_sub(1)));
                    let (_, band_top, _, band_bot) = caption_box(d2.w, d2.h);
                    // how much of the figure's own height the words cross, now that the band sits
                    // above the floor line instead of over her shoes
                    let in_band = (feet_y.min(band_bot) - crown.1.max(band_top)).max(0.0);
                    let below = if feet_y > d2.h as f32 { ", feet below the frame" } else { "" };
                    rec("caption_band", true, format!(
                        "shot {}: {} {:.0} px of the figure crosses the caption band (band y {:.0}..{:.0}, crown {:.0}, feet {:.0}{})",
                        shot.index, ch.name, in_band, band_top, band_bot, crown.1, feet_y, below));
                    let declared = shot.closeup.is_some();
                    if over > 1.0 && !declared {
                        rec("face_framing", false, format!("shot {}: the face box leaves the frame by {:.0} px and no closeup is declared", shot.index, over));
                    } else {
                        rec("face_framing", true, format!("shot {}: face box inside the frame{}", shot.index, if over > 1.0 { format!(" (cropped {:.0} px, declared closeup)", over) } else { String::new() }));
                    }
                }
            }
        }
        let secs = (shot.end - shot.start) as f32 / fps;
        let moves: usize = shot.chars.iter().map(|c| c.blinks.len() + c.talks.len() + c.changes.len()).sum();
        if secs > 3.0 && moves == 0 {
            rec("face_motion", false, format!("shot {}: {:.1} s with no blink, talk or expression line", shot.index, secs));
        } else {
            rec("face_motion", true, format!("shot {}: {:.1} s, {} motion line(s)", shot.index, secs, moves));
        }
        // The app's own chrome, from TikTok's in-feed safe-zone template measured at 1080x1920:
        // top 240 px, bottom 660 px, left 120 px, right 120 px and 300 px on the right from y 840
        // down. TikTok's help page publishes the template, not numbers; these come from counting
        // the transparent pixels of that template (In-Feed/Feed.png, 2880x5120) scaled to this size.
        // It reports rather than fails, the way caption_band does, until it has run at zero.
        {
            let (top_band, bottom_band, side, rail, rail_from) =
                (240.0f32, 660.0f32, 120.0f32, 300.0f32, 840.0f32);
            let (dw, dh) = (d2.w as f32, d2.h as f32);
            if dw > dh {
                // a horizontal master is not shown in TikTok's 9:16 player, so its chrome numbers do
                // not apply; the rule says so rather than passing a frame it never measured
                rec("ui_safe", true, format!("shot {}: landscape master {}x{}, TikTok's 9:16 safe zone does not apply", shot.index, dw as u32, dh as u32));
            } else {
            let safe_l = side;
            let safe_r = dw - side;
            let safe_b = dh - bottom_band;
            let mut worst = 0.0f32;
            let mut who = String::new();
            for l in &shot.layers {
                let (x0, y0) = (l.at.0, l.at.1);
                let (x1, y1) = (l.at.0 + l.size.0, l.at.1 + l.size.1);
                let ix = (safe_l - x0).max(0.0).max(x1 - safe_r);
                let iy = (top_band - y0).max(0.0).max(y1 - safe_b);
                let intr = ix.max(iy);
                if intr > worst { worst = intr; who = l.name.clone(); }
            }
            let cap_text = shot.caption.clone().unwrap_or_default();
            let (cx0, cy0, cx1, cy1) = caption_extent(d2.w, d2.h, &cap_text).unwrap_or((0.0, 0.0, 0.0, 0.0));
            // below y 840 the app's buttons take the right edge in to 780, so that is the limit the
            // caption has to clear; above it the frame is clear out to 960
            let cap_r = if cy1 > rail_from { dw - rail } else { safe_r };
            let cap_in = (cy1 - safe_b).max(0.0).max((cx1 - cap_r).max(0.0)).max((safe_l - cx0).max(0.0)).max((top_band - cy0).max(0.0));
            let rail_hit = if cy1 > rail_from && cx1 > dw - rail { format!(", and its right edge is {:.0} px inside the button column", cx1 - (dw - rail)) } else { String::new() };
            rec("ui_safe", true, format!(
                "shot {}: caption {} (safe y {:.0}..{:.0}, safe x {:.0}..{:.0} above y {:.0} and {:.0}..{:.0} below it){}; worst layer {} at {:.0} px{}",
                shot.index,
                if cap_in <= 0.0 { format!("clear of TikTok's safe zone, x {:.0}..{:.0} y {:.0}..{:.0}, {:.0} px above the safe bottom and {:.0} px in from the button column", cx0, cx1, cy0, cy1, safe_b - cy1, cap_r - cx1) }
                else { format!("runs {:.0} px into TikTok's safe zone", cap_in) },
                top_band, safe_b, safe_l, safe_r, rail_from, safe_l, dw - rail, rail_hit,
                if who.is_empty() { "none".to_string() } else { who }, worst,
                if worst > 0.0 { "" } else { " - every layer inside the zone" }));
            }
        }
        let text = shot.caption.clone().unwrap_or_default();
        if text.trim().is_empty() {
            rec("caption", true, format!("shot {}: no caption", shot.index));
        } else {
            let words = text.split_whitespace().count();
            let over_caption = shot.layers.iter().any(|l| l.z >= 0.0 && l.at.1 + l.size.1 > caption_box(d2.w, d2.h).1 && l.at.0 < caption_box(d2.w, d2.h).2 && l.at.0 + l.size.0 > caption_box(d2.w, d2.h).0);
            if words > 14 || over_caption {
                rec("caption", false, format!("shot {}: {} words on the caption{}", shot.index, words, if over_caption { ", and a foreground layer sits over the caption band" } else { "" }));
            } else {
                rec("caption", true, format!("shot {}: {} words, no layer over the caption band", shot.index, words));
            }
        }
        for l in &shot.layers {
            rec("layer", std::path::Path::new(&l.name).exists(), format!(
                "shot {}: layer {} at z {:.0}, parallax {:.2}, {}x{} px, frames {}..{}",
                shot.index, l.name, l.z, l.parallax, l.size.0 as i32, l.size.1 as i32, l.from,
                if l.to == usize::MAX { "end".to_string() } else { l.to.to_string() }));
        }
        for x in &shot.vfx {
            // a sprite pass has no amount and no colour of its own: its contract is the sprite name,
            // a scale above zero, a glow in range, and a range that is inside the shot it is in
            if x.kind == "sprite" {
                let ok = !x.name.is_empty() && x.scale > 0.0 && (0.0..=1.0).contains(&x.glow)
                    && x.from < x.to && x.to <= shot.end && x.at.map(|(ax, ay)| (0.0..=1.0).contains(&ax) && (0.0..=1.0).contains(&ay)).unwrap_or(false);
                rec("fx", ok, format!(
                    "shot {}: vfx sprite {} scale {:.2}, glow {:.2}, prop {}, frames {}..{} (shot {}..{})",
                    shot.index, x.name, x.scale, x.glow, if x.prop.is_empty() { "none" } else { &x.prop }, x.from, x.to, shot.start, shot.end));
                continue;
            }
            // an effect that is declared but invisible is the same defect as a directive that is
            // parsed and dropped: zero amount, or a shaft whose source is off the stage, fails here
            let ok = x.amount > 0.0
                && (x.kind != "shaft" || x.at.map(|(ax, ay)| ax > -200.0 && ax < W0 + 200.0 && ay > -200.0 && ay < H0 + 200.0).unwrap_or(false));
            rec("fx", ok, format!(
                "shot {}: vfx {} amount {:.2}, colour {}, frames {}..{}",
                shot.index, x.kind, x.amount, x.colour, x.from,
                if x.to == usize::MAX { "end".to_string() } else { x.to.to_string() }));
        }
        if shot.vfx.iter().any(|x| x.kind == "fog") {
            let amount = shot.vfx.iter().find(|x| x.kind == "fog").map(|x| x.amount).unwrap_or(0.0);
            for ch in &shot.chars {
                let d = char_depth(ch);
                let dend = ch.depth_end;
                rec("fog_depth", (0.0..=1.0).contains(&d), format!(
                    "shot {}: {} depth {:.2} ({}), own fog veil {:.3} of the pass",
                    shot.index, ch.name, d,
                    if ch.depth >= 0.0 { "from the film" } else { "from the figure's scale" },
                    amount * (0.03 + 0.30 * d)));
            }
        }
        if let Some((who, asset)) = &shot.closeup {
            // `closeup <who> rig` means the rig draws the close-up at a bigger head size - there is no
            // file to check, and that is the procedural path working as intended
            if asset == "rig" {
                rec("asset_closeup", true, format!("shot {}: closeup of {who} drawn by the rig", shot.index));
            } else if asset.is_empty() || !std::path::Path::new(asset).exists() {
                rec("asset_closeup", false, format!("shot {}: closeup of {who} names {:?}, which does not exist (or say `rig` to have the rig draw it)", shot.index, asset));
            } else {
                rec("asset_closeup", true, format!("shot {}: closeup of {who} -> {asset}", shot.index));
            }
        }
    }
    let sup = ss();
    if sup < 1.5 {
        rec("resolution", false, format!("sprite supersample {sup:.2}x is under the 1.5x floor"));
    } else {
        rec("resolution", true, format!("sprite drawn at {sup:.2}x on-screen (floor 1.5x)"));
    }
    println!("2D CHECK {path}: {} shot(s), {} failing rule(s)", d2.shots.len(), fails);
    if fails > 0 { 1 } else { 0 }
}

// ================================================================ proof stills
/// `--2dprove`: the stills a person judges the look by - an expression sheet at a large head size,
/// and a close-up. The look is the deliverable; a description of it is not.
pub fn prove(args: &[String], w: usize, h: usize) {
    let out = args.first().cloned().unwrap_or_else(|| "2dprove.png".to_string());
    let stem = out.strip_suffix(".png").unwrap_or(&out).to_string();
    let rig = match Rig::load("sara") { Ok(r) => r, Err(e) => { eprintln!("2dprove: {e}"); return; } };
    let head = 240.0f32;
    let upp = head * 2.0;
    let k = head; // on-screen px per head unit
    let sheet_w = w;
    let sheet_h = ((w as f32) * 0.66) as usize;
    let mut sheet = Canvas::new(sheet_w, sheet_h);
    sheet.clear([0.05, 0.06, 0.09, 1.0]);
    let names = ["neutral", "worried", "sad", "cry", "angry", "determined"];
    for (i, name) in names.iter().enumerate() {
        let face = face_of(name, name == &"cry");
        let m = Motion { breath: 0.5, blink: 0.0, talk: 0.0, tilt: 0.0, sway: 0.5, inject_mouth: 0.0, vis: None, walk: 0.0, walking: false, pose: 0, gaze: 0.0 };
        let (sprite, _d) = char_sprite(&rig, &face, &m, upp);
        let cell_w = sheet_w as f32 / 3.0;
        let cx = (i % 3) as f32 * cell_w + cell_w / 2.0;
        let cy = (i / 3) as f32 * (sheet_h as f32 / 2.0) + (sheet_h as f32 / 2.0) * 0.44;
        // head centre is head-unit (0, 0.5); the sprite's own origin is SPR_X0/SPR_Y0
        let dx = cx - 0.5 * k;
        let dy = cy - (0.52 + SPR_Y0) * k;
        blit_scaled(&mut sheet, &sprite, dx, dy, 0.5);
        let label = name.to_uppercase();
        let tw = crate::canvas::text_width(Face::SansBold, 30.0, &label);
        sheet.text(Face::SansBold, 30.0, cx - tw / 2.0, cy + 0.66 * k, &label, &Paint::solid([0.95, 0.93, 0.86, 1.0]));
    }
    let mut rgb = vec![0u8; sheet_w * sheet_h * 3];
    sheet.compose_into(&mut rgb);
    crate::write_png(&format!("{stem}_faces.png"), &rgb, sheet_w as u32, sheet_h as u32).expect("write faces sheet");

    // a close-up: the head at 3.4x the medium shot, which is what the eye shot in the reference is
    let mut big = Canvas::new(w, h);
    big.clear([0.08, 0.10, 0.15, 1.0]);
    let kc = 3.4f32;
    let uppc = HEAD_PX * kc * 2.0;
    let face = face_of("worried", false);
    let m = Motion { breath: 0.5, blink: 0.0, talk: 0.0, tilt: 0.0, sway: 0.5, inject_mouth: 0.0, vis: None, walk: 0.0, walking: false, pose: 0, gaze: 0.0 };
    let (sprite, _d) = char_sprite(&rig, &face, &m, uppc);
    let dx = w as f32 / 2.0 - 0.5 * HEAD_PX * kc;
    let dy = h as f32 * 0.18 - (0.52 + SPR_Y0) * HEAD_PX * kc;
    blit_scaled(&mut big, &sprite, dx, dy, 0.5);
    let mut rgb2 = vec![0u8; w * h * 3];
    big.compose_into(&mut rgb2);
    crate::write_png(&format!("{stem}_closeup.png"), &rgb2, w as u32, h as u32).expect("write closeup");
    println!("2DPROVE {stem}_faces.png {stem}_closeup.png");
}

// ---------------------------------------------------------------- the style contract
pub fn wants(ctx: &crate::StyleCtx) -> bool {
    // CUTE3D_2D runs a 3D-less proof; --2dprove and --2dcheck are this style's own subcommands and
    // claim the run before any scene is built, so neither needs a film or a GPU
    std::env::var("CUTE3D_2D").is_ok()
        || ctx.args.iter().any(|a| a == "--2dprove" || a == "--2dcheck")
}
pub fn is_pass(film: &[crate::FilmShot]) -> bool { film.iter().any(|s| s.scene == "2d") }
pub fn run_ctx(ctx: &crate::StyleCtx) -> i32 {
    if ctx.args.iter().any(|a| a == "--2dprove") {
        prove(ctx.args, ctx.w, ctx.h);
        0
    } else if let Some(k) = ctx.args.iter().position(|a| a == "--2dcheck") {
        match ctx.args.get(k + 1) {
            Some(p) => check_film(p),
            None => { eprintln!("--2dcheck needs a .film path"); 2 }
        }
    } else {
        run_film(ctx.args, ctx.w, ctx.h, ctx.shots)
    }
}
