// MECHANISM KIT, ported from art-engine 0.18.0 src/canvas-core/mechanismKit.ts (444 lines).
// The technical illustrator's bench: a free-angle axonometric camera, one light locked to it, solids
// that know their own silhouettes, turned parts shaded in exact bands, a depth-sorted parts list.
// World: millimetres, z up. The camera looks down at elevation E from azimuth A; (cos A, sin A) is
// the floor direction toward the viewer. At A = 45, E = 30 it is the 2:1 dimetric of isometricKit.
//
// A face's tone is how many thresholds its light score passes (0, .2, .42, .62): five tones per
// material, darkest side to top. Near a threshold the tone crossfades, so a part that turns never
// flips colour in one frame.
//
// Divergence, named: the `Hand` table is a trait here and only `flat_hand` is ported, because the
// other hands (pencil, stipple, blueprint) are the styles' own and no plate of this kit needs them.
// `reportText`/the text manifest is not ported (a Rust plate has no manifest).
use crate::canvas::{Canvas, Paint, Path, Rgba};
use crate::gallery::{clamp, hex};
use crate::gallery::{letter_pen, LetterOpts, Align};

pub const KIT: &str = "mechanism";
pub fn plates() -> usize { 1 }
pub fn manifest() -> &'static [(&'static str, &'static str)] {
    &[("Cam", "free-angle axonometric, light locked to it"), ("level/toneColour", "five tones, crossfaded"),
      ("flatHand", "flat fills and ruled lines: the reference hand"), ("hull", "a solid's own silhouette"),
      ("prism/box", "a convex plan extruded up, toned by facing"), ("spin/faint", "a part turning too fast to see")]
}

pub type V3 = [f64; 3];
pub type P2 = [f64; 2];

pub fn add(a: V3, b: V3) -> V3 { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
pub fn sub(a: V3, b: V3) -> V3 { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
pub fn mul(a: V3, k: f64) -> V3 { [a[0] * k, a[1] * k, a[2] * k] }
pub fn dot(a: V3, b: V3) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
pub fn cross(a: V3, b: V3) -> V3 { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
pub fn unit(a: V3) -> V3 { let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt(); let l = if l == 0.0 { 1.0 } else { l }; [a[0] / l, a[1] / l, a[2] / l] }
pub fn clamp01(t: f64) -> f64 { if t <= 0.0 { 0.0 } else if t >= 1.0 { 1.0 } else { t } }
pub fn smooth(a: f64, b: f64, x: f64) -> f64 { let t = clamp01((x - a) / (b - a)); t * t * (3.0 - 2.0 * t) }

const D2R: f64 = std::f64::consts::PI / 180.0;

pub struct Cam {
    pub s_a: f64, pub c_a: f64, pub s_e: f64, pub c_e: f64,
    pub v: V3, pub l: V3,
    pub k: f64, pub ox: f64, pub oy: f64,
}

impl Cam {
    pub fn new(a_deg: f64, e_deg: f64, k: f64, ox: f64, oy: f64) -> Cam {
        let (s_a, c_a) = ((a_deg * D2R).sin(), (a_deg * D2R).cos());
        let (s_e, c_e) = ((e_deg * D2R).sin(), (e_deg * D2R).cos());
        Cam { s_a, c_a, s_e, c_e, v: [c_a * c_e, s_a * c_e, s_e], l: unit([-s_a, c_a, 1.2]), k, ox, oy }
    }
    pub fn p(&self, q: V3) -> P2 {
        [self.ox + self.k * (q[0] * self.s_a - q[1] * self.c_a),
         self.oy + self.k * ((q[0] * self.c_a + q[1] * self.s_a) * self.s_e - q[2] * self.c_e)]
    }
    /// larger is nearer the viewer
    pub fn depth(&self, q: V3) -> f64 { dot(q, self.v) }
    /// fit world points into a box: the same camera, rescaled and centred
    pub fn fit(a_deg: f64, e_deg: f64, pts: &[V3], bx: [f64; 4]) -> Cam {
        let c = Cam::new(a_deg, e_deg, 1.0, 0.0, 0.0);
        let s: Vec<P2> = pts.iter().map(|q| c.p(*q)).collect();
        let x0 = s.iter().map(|q| q[0]).fold(f64::INFINITY, f64::min);
        let x1 = s.iter().map(|q| q[0]).fold(f64::NEG_INFINITY, f64::max);
        let y0 = s.iter().map(|q| q[1]).fold(f64::INFINITY, f64::min);
        let y1 = s.iter().map(|q| q[1]).fold(f64::NEG_INFINITY, f64::max);
        let k = ((bx[2] - bx[0]) / (x1 - x0)).min((bx[3] - bx[1]) / (y1 - y0));
        Cam::new(a_deg, e_deg, k, (bx[0] + bx[2]) / 2.0 - k * (x0 + x1) / 2.0, (bx[1] + bx[3]) / 2.0 - k * (y0 + y1) / 2.0)
    }
}

pub const THRESH: [f64; 4] = [0.0, 0.2, 0.42, 0.62];
/// a continuous tone level 0..4; integer away from thresholds, a crossfade across each
pub fn level(score: f64, soft: f64) -> f64 { THRESH.iter().fold(0.0, |q, t| q + smooth(t - soft, t + soft, score)) }

#[derive(Clone)]
pub struct Material { pub ramp: [String; 5], pub ink: String, pub seam: String, pub pigment: Option<String>, pub accent: bool, pub name: Option<String> }

impl Material {
    pub fn new(ramp: [&str; 5], ink: &str, seam: &str) -> Material {
        Material { ramp: [ramp[0].into(), ramp[1].into(), ramp[2].into(), ramp[3].into(), ramp[4].into()], ink: ink.into(), seam: seam.into(), pigment: None, accent: false, name: None }
    }
}

fn hex_rgb(h: &str) -> V3 { let v = hex(h); [v[0], v[1], v[2]] }

/// the colour of level q of a material, quantised to 1/64 exactly as the TypeScript does
pub fn tone_colour(m: &Material, q: f64) -> [f64; 3] {
    let qq = (q.max(0.0).min(4.0) * 64.0).round();
    let i = ((qq / 64.0).floor() as usize).min(3);
    let f = (qq - i as f64 * 64.0) / 64.0;
    let a = hex_rgb(&m.ramp[i]);
    let b = hex_rgb(&m.ramp[i + 1]);
    [0, 1, 2].map(|j| (a[j] + (b[j] - a[j]) * f).round())
}

pub fn tone_of(c: &Cam, n: V3) -> f64 { level(dot(unit(n), c.l), 0.035) }

pub const W_OUT: f64 = 1.6;
pub const W_IN: f64 = 0.9;
pub const W_HAIR: f64 = 0.6;

fn rgba(c: [f64; 3], a: f64) -> Rgba { [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0, a as f32] }
fn rgba_s(s: &str, a: f64) -> Rgba { let c = hex_rgb(s); rgba(c, a) }

// the making order, for films that draw themselves: a part is inked first, then toned left to right.
// (1, 1) is the finished drawing, which is what a plate is.
pub struct Reveal { pub ink: f64, pub tone: f64, pub paper: String }
static REVEAL: std::sync::Mutex<Reveal> = std::sync::Mutex::new(Reveal { ink: 1.0, tone: 1.0, paper: String::new() });
pub fn set_reveal(ink: f64, tone: f64, paper: &str) {
    *REVEAL.lock().unwrap() = Reveal { ink, tone, paper: paper.to_string() };
}
fn reveal() -> (f64, f64, String) { let r = REVEAL.lock().unwrap(); (r.ink, r.tone, r.paper.clone()) }

pub fn path_of(pts: &[P2], close: bool) -> Path { crate::gallery::trace(pts, close) }

pub fn solid(c: &mut Canvas, pts: &[P2], colour: Rgba) {
    if pts.len() < 3 { return; }
    let p = path_of(pts, true);
    c.fill(&p, &Paint::solid(colour));
    c.stroke(&p, 0.45, &Paint::solid(colour));
}

pub fn fill_region(c: &mut Canvas, pts: &[P2], colour: Rgba) {
    if pts.len() < 3 { return; }
    let (ink, tone, paper) = reveal();
    if tone >= 1.0 { solid(c, pts, colour); return; }
    if ink < 1.0 { return; }
    solid(c, pts, rgba_s(&paper, colour[3] as f64));
    if tone <= 0.0 { return; }
    let x0 = pts.iter().map(|q| q[0]).fold(f64::INFINITY, f64::min);
    let x1 = pts.iter().map(|q| q[0]).fold(f64::NEG_INFINITY, f64::max);
    c.save();
    let clip = Path::rect((x0 - 1.0) as f32, -1e5, ((x1 - x0 + 2.0) * tone) as f32, 2e5);
    c.clip_path(&clip);
    solid(c, pts, colour);
    c.restore();
}

/// a ruled line; progress < 1 draws its first part only (the pen still travelling)
pub fn raw_stroke(c: &mut Canvas, pts: &[P2], colour: Rgba, w: f64, close: bool, progress: f64) {
    if pts.len() < 2 || progress <= 0.0 { return; }
    let mut p = Path::new();
    p.move_to(pts[0][0] as f32, pts[0][1] as f32);
    for q in &pts[1..] { p.line_to(q[0] as f32, q[1] as f32); }
    if close { p.close(); }
    if progress < 1.0 {
        let mut l = 0.0;
        for i in 1..pts.len() { l += (pts[i][0] - pts[i - 1][0]).hypot(pts[i][1] - pts[i - 1][1]); }
        if close { l += (pts[0][0] - pts[pts.len() - 1][0]).hypot(pts[0][1] - pts[pts.len() - 1][1]); }
        c.set_dash(&[(l * progress) as f32, (l + 1.0) as f32], 0.0);
    }
    c.stroke(&p, w as f32, &Paint::solid(colour));
    c.clear_dash();
}

/// a line that must stop on a bare face fades out over its last `fade` px instead of ending on a cap
pub fn stroke_fade(c: &mut Canvas, a: P2, b: P2, colour: [f64; 3], w: f64, fade: f64, alpha: f64) {
    let l = (b[0] - a[0]).hypot(b[1] - a[1]);
    if l < 0.5 { return; }
    // the fade as a short ladder of segments: cheaper than a gradient paint and the same picture at
    // the widths this kit uses
    let steps = 6;
    let f = (fade / l).min(0.5);
    for i in 0..steps {
        let t0 = 1.0 - f + f * i as f64 / steps as f64;
        let t1 = 1.0 - f + f * (i + 1) as f64 / steps as f64;
        let p0 = [a[0] + (b[0] - a[0]) * t0, a[1] + (b[1] - a[1]) * t0];
        let p1 = [a[0] + (b[0] - a[0]) * t1, a[1] + (b[1] - a[1]) * t1];
        let al = alpha * (1.0 - (i as f64 + 0.5) / steps as f64);
        let mut p = Path::new();
        p.move_to(p0[0] as f32, p0[1] as f32);
        p.line_to(p1[0] as f32, p1[1] as f32);
        c.stroke(&p, w as f32, &Paint::solid(rgba(colour, al)));
    }
    let mut p = Path::new();
    p.move_to(a[0] as f32, a[1] as f32);
    let t = 1.0 - f;
    p.line_to((a[0] + (b[0] - a[0]) * t) as f32, (a[1] + (b[1] - a[1]) * t) as f32);
    c.stroke(&p, w as f32, &Paint::solid(rgba(colour, alpha)));
}

pub type Role = &'static str;
fn weight(role: Role) -> f64 {
    match role { "out" => W_OUT, "lit" => W_OUT * 1.2, "in" => W_IN, "crease" => W_IN, "seam" => W_HAIR, "hair" => W_HAIR, "light" => W_IN, _ => W_HAIR }
}

pub struct Hand { pub paper: [f64; 3], pub soft: [f64; 3], pub rule: [f64; 3], pub opaque: bool }

impl Hand {
    /// the plain hand: flat tone fills and ruled lines. The kit's default and its reference.
    pub fn flat() -> Hand { Hand { paper: [243.0, 240.0, 232.0], soft: [109.0, 106.0, 112.0], rule: [154.0, 150.0, 142.0], opaque: true } }
    pub fn knock(&self, c: &mut Canvas, pts: &[P2]) { solid(c, pts, rgba(self.paper, 1.0)); }
    pub fn region(&self, c: &mut Canvas, pts: &[P2], q: f64, m: &Material, alpha: f64) { solid(c, pts, rgba(tone_colour(m, q), alpha)); }
    pub fn line(&self, c: &mut Canvas, pts: &[P2], role: Role, m: &Material, close: bool, alpha: f64, progress: f64) {
        let col = match role { "crease" | "seam" => &m.seam, "light" => return raw_stroke(c, pts, rgba([255.0, 255.0, 255.0], alpha * 0.85), weight(role), close, progress), "chain" => return {
            c.set_dash(&[9.0, 3.0, 1.5, 3.0], 0.0);
            raw_stroke(c, pts, rgba(self.soft, alpha), weight(role), close, progress);
            c.clear_dash();
        }, _ => &m.ink };
        raw_stroke(c, pts, rgba_s(col, alpha), weight(role), close, progress);
    }
    pub fn dot(&self, c: &mut Canvas, at: P2, r: f64, m: &Material, alpha: f64) {
        let p = Path::circle(at[0] as f32, at[1] as f32, r as f32);
        c.fill(&p, &Paint::solid(rgba_s(&m.ink, alpha)));
    }
    pub fn sheet(&self, c: &mut Canvas, w: f64, h: f64) { let p = Path::rect(0.0, 0.0, w as f32, h as f32); c.fill(&p, &Paint::solid(rgba(self.paper, 1.0))); }
    pub fn frame(&self, c: &mut Canvas, w: f64, h: f64, p: f64) { rule_frame(c, w, h, rgba(self.rule, 1.0), p, 34.0); }
    pub fn text(&self, c: &mut Canvas, t: &str, x: f64, y: f64, cap: f64, soft: bool, align: Align, alpha: f64) {
        let col = if soft { self.soft } else { [35.0, 34.0, 39.0] };
        let o = LetterOpts { cap, color: rgba(col, alpha), seed: 7, align, opacity: 0.95, track: 1.25, progress: 1.0, slant: 0.2 };
        letter_pen(c, t, x, y, &o);
    }
    pub fn shadow(&self, c: &mut Canvas, pts: &[P2], k: f64) {
        let cx = pts.iter().map(|q| q[0]).sum::<f64>() / pts.len() as f64;
        let cy = pts.iter().map(|q| q[1]).sum::<f64>() / pts.len() as f64;
        for i in 0..8 {
            let f = 1.0 + i as f64 * 0.012;
            let grown: Vec<P2> = pts.iter().map(|[x, y]| [cx + (x - cx) * f, cy + (y - cy) * f + 5.0 + i as f64]).collect();
            solid(c, &grown, rgba([91.0, 87.0, 79.0], 0.022 * k));
        }
    }
}

fn rule_frame(c: &mut Canvas, w: f64, h: f64, colour: Rgba, p: f64, pad: f64) {
    if p <= 0.0 { return; }
    let l = 2.0 * (w + h - 4.0 * pad) * clamp01(p);
    let segs = [[[pad, pad], [w - pad, pad]], [[w - pad, pad], [w - pad, h - pad]], [[w - pad, h - pad], [pad, h - pad]], [[pad, h - pad], [pad, pad]]];
    let mut left = l;
    for [a, b] in segs {
        if left <= 0.0 { break; }
        let li = (b[0] - a[0]).hypot(b[1] - a[1]);
        let f = (left / li).min(1.0);
        let mut path = Path::new();
        path.move_to(a[0] as f32, a[1] as f32);
        path.line_to((a[0] + (b[0] - a[0]) * f) as f32, (a[1] + (b[1] - a[1]) * f) as f32);
        c.stroke(&path, 1.2, &Paint::solid(colour));
        left -= li;
    }
}

/// Andrew's monotone chain, as the kit writes it
pub fn hull(pts: &[P2]) -> Vec<P2> {
    let mut s = pts.to_vec();
    s.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap().then(a[1].partial_cmp(&b[1]).unwrap()));
    if s.len() < 3 { return s; }
    let cr = |o: P2, a: P2, b: P2| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut lo: Vec<P2> = Vec::new();
    let mut up: Vec<P2> = Vec::new();
    for p in &s {
        while lo.len() >= 2 && cr(lo[lo.len() - 2], lo[lo.len() - 1], *p) <= 0.0 { lo.pop(); }
        lo.push(*p);
    }
    for i in (0..s.len()).rev() {
        let p = s[i];
        while up.len() >= 2 && cr(up[up.len() - 2], up[up.len() - 1], p) <= 0.0 { up.pop(); }
        up.push(p);
    }
    lo.pop();
    up.pop();
    lo.extend(up);
    lo
}

/// a rounded rectangle as a floor outline
pub fn rrect(x: f64, y: f64, w: f64, d: f64, r: f64, steps: usize) -> Vec<P2> {
    let r = r.max(0.0).min(w / 2.0).min(d / 2.0);
    if r == 0.0 { return vec![[x, y], [x + w, y], [x + w, y + d], [x, y + d]]; }
    let c: [(f64, f64, f64); 4] = [(x + w - r, y + r, -std::f64::consts::PI / 2.0), (x + w - r, y + d - r, 0.0), (x + r, y + d - r, std::f64::consts::PI / 2.0), (x + r, y + r, std::f64::consts::PI)];
    let mut out = Vec::new();
    for (cx, cy, a0) in c {
        for i in 0..=steps {
            let a = a0 + (i as f64 / steps as f64) * (std::f64::consts::PI / 2.0);
            out.push([cx + a.cos() * r, cy + a.sin() * r]);
        }
    }
    out
}

pub fn circle(cx: f64, cy: f64, r: f64, steps: usize) -> Vec<P2> {
    (0..steps).map(|i| { let a = i as f64 / steps as f64 * std::f64::consts::PI * 2.0; [cx + a.cos() * r, cy + a.sin() * r] }).collect()
}

fn ccw(ring: &[P2]) -> bool {
    let mut s = 0.0;
    for i in 0..ring.len() { let b = ring[(i + 1) % ring.len()]; s += ring[i][0] * b[1] - b[0] * ring[i][1]; }
    s > 0.0
}

pub struct PrismOpts { pub lit: bool, pub seams: Vec<f64>, pub bevel: f64, pub outline: bool }

impl Default for PrismOpts {
    fn default() -> Self { PrismOpts { lit: false, seams: Vec::new(), bevel: 0.0, outline: true } }
}

/// paints a convex floor plan extruded from z to z + h: paper, sides by tone, top, crease, bevel, seams, outline
pub fn prism(c: &mut Canvas, cam: &Cam, hand: &Hand, ring: &[P2], z: f64, h: f64, m: &Material, o: &PrismOpts) -> Vec<P2> {
    let r: Vec<P2> = if ccw(ring) { ring.to_vec() } else { let mut v = ring.to_vec(); v.reverse(); v };
    let n = r.len();
    let top: Vec<P2> = r.iter().map(|[x, y]| cam.p([*x, *y, z + h])).collect();
    let bot: Vec<P2> = r.iter().map(|[x, y]| cam.p([*x, *y, z])).collect();
    let mut out = hull(&[top.clone(), bot.clone()].concat());
    hand.knock(c, &out);
    let mut facing = vec![false; n];
    for i in 0..n {
        let a = r[i];
        let b = r[(i + 1) % n];
        let (nx, ny) = (b[1] - a[1], -(b[0] - a[0]));
        let l = nx.hypot(ny);
        let l = if l == 0.0 { 1.0 } else { l };
        let nn: V3 = [nx / l, ny / l, 0.0];
        facing[i] = nn[0] * cam.c_a + nn[1] * cam.s_a > 1e-9;
        if !facing[i] { continue; }
        let q = tone_of(cam, nn).min(3.0);
        let quad = [bot[i], bot[(i + 1) % n], top[(i + 1) % n], top[i]];
        tone(c, hand, &quad, m, q, 1.0);
    }
    tone(c, hand, &top, m, 4.0, 1.0);
    for s in &o.seams {
        for i in 0..n {
            if !facing[i] { continue; }
            let a = cam.p([r[i][0], r[i][1], z + s]);
            let b = cam.p([r[(i + 1) % n][0], r[(i + 1) % n][1], z + s]);
            hand.line(c, &[a, b], "seam", m, false, 1.0, 1.0);
        }
    }
    if o.bevel > 0.0 {
        let cx = r.iter().map(|q| q[0]).sum::<f64>() / n as f64;
        let cy = r.iter().map(|q| q[1]).sum::<f64>() / n as f64;
        let ins: Vec<P2> = r.iter().map(|[x, y]| {
            let l = (x - cx).hypot(y - cy);
            let l = if l == 0.0 { 1.0 } else { l };
            cam.p([x - ((x - cx) / l) * o.bevel, y - ((y - cy) / l) * o.bevel, z + h])
        }).collect();
        for i in 0..n { if facing[i] { hand.line(c, &[ins[i], ins[(i + 1) % n]], "light", m, false, 1.0, 1.0); } }
    }
    // the crease where the top meets the sides
    let mut runs: Vec<Vec<P2>> = Vec::new();
    for i in 0..n {
        if !facing[i] { continue; }
        if let Some(last) = runs.last_mut() {
            if facing[(i + n - 1) % n] && *last.last().unwrap() == top[i] { last.push(top[(i + 1) % n]); continue; }
        }
        runs.push(vec![top[i], top[(i + 1) % n]]);
    }
    for run in &runs { hand.line(c, run, "crease", m, false, 1.0, 1.0); }
    if o.outline { hand.line(c, &out, if o.lit { "lit" } else { "out" }, m, true, 1.0, 1.0); }
    out.drain(..);
    hull(&[top, bot].concat())
}

pub fn bx(c: &mut Canvas, cam: &Cam, hand: &Hand, x: f64, y: f64, z: f64, w: f64, d: f64, h: f64, m: &Material, o: &PrismOpts, r: f64) -> Vec<P2> {
    prism(c, cam, hand, &rrect(x, y, w, d, r, 6), z, h, m, o)
}

/// a toned region in the current hand, honouring the making order
pub fn tone(c: &mut Canvas, hand: &Hand, pts: &[P2], m: &Material, q: f64, alpha: f64) {
    if pts.len() < 3 { return; }
    let (ink, t, _) = reveal();
    if t >= 1.0 {
        if !hand.opaque { hand.knock(c, pts); }
        hand.region(c, pts, q, m, alpha);
        return;
    }
    if ink < 1.0 { return; }
    hand.knock(c, pts);
    if t <= 0.0 { return; }
    let x0 = pts.iter().map(|q| q[0]).fold(f64::INFINITY, f64::min);
    let x1 = pts.iter().map(|q| q[0]).fold(f64::NEG_INFINITY, f64::max);
    c.save();
    let clip = Path::rect((x0 - 1.0) as f32, -1e5, ((x1 - x0 + 2.0) * t) as f32, 2e5);
    c.clip_path(&clip);
    hand.region(c, pts, q, m, alpha);
    c.restore();
}

/// A part turning too fast to see clearly: fainter echoes of the blades, each a little further back
pub fn spin(angle: f64, sweep: f64, echoes: usize, mut draw: impl FnMut(f64), mut swept: impl FnMut(f64)) {
    let blur = (sweep.abs() / 1.2).min(1.0);
    if blur > 0.02 {
        swept(0.16 * blur);
        for k in (1..=echoes).rev() {
            let a = 0.42 * blur * (1.0 - k as f64 / (echoes + 1) as f64).powf(1.4);
            swept(a);
            draw(angle - (sweep * k as f64) / echoes as f64);
        }
    }
    draw(angle);
}

/// THE DRIVER PLATE: what harness/mechanism/plate.ts draws. 720x1280.
pub fn plate(w: usize, h: usize, t: f32, probe: bool) -> Vec<u8> {
    let s = w as f64 / 720.0;
    let mut c = Canvas::new(w, h);
    c.scale(s as f32, s as f32);
    let hand = Hand::flat();
    set_reveal(1.0, 1.0, "#f3f0e8");
    hand.sheet(&mut c, 720.0, 1280.0);
    hand.frame(&mut c, 720.0, 1280.0, 1.0);
    let cam = Cam::new(38.0, 32.0, 6.6, 330.0, 700.0);
    let steel = Material::new(["#5c6672", "#79848f", "#98a2ac", "#b8c0c8", "#dbe1e6"], "#20262c", "#3d454d");
    let brass = Material::new(["#7a5c1e", "#a07c2a", "#c39a3c", "#dcb95e", "#f0d99a"], "#33280c", "#5a4715");
    let cast = Material::new(["#4a4a4a", "#6a6a6a", "#8a8a8a", "#aaaaaa", "#cccccc"], "#1c1c1c", "#3a3a3a");
    // a base plate, a turned boss on it, a lever arm out to the side
    bx(&mut c, &cam, &hand, 0.0, 0.0, 0.0, 90.0, 60.0, 14.0, &cast, &PrismOpts { bevel: 2.0, ..Default::default() }, 6.0);
    prism(&mut c, &cam, &hand, &circle(45.0, 30.0, 22.0, 40), 14.0, 26.0, &steel, &PrismOpts { seams: vec![8.0, 20.0], bevel: 1.5, ..Default::default() });
    bx(&mut c, &cam, &hand, 55.0, 18.0, 14.0, 40.0, 16.0, 10.0, &brass, &PrismOpts::default(), 0.0);
    prism(&mut c, &cam, &hand, &circle(75.0, 26.0, 9.0, 32), 24.0, 8.0, &steel, &PrismOpts::default());
    // the figure: a dimension and a note, in the reference hand's own lettering
    hand.text(&mut c, "FIG 3", 90.0, 1080.0, 22.0, false, Align::Left, 1.0);
    hand.text(&mut c, "BEARING BLOCK", 90.0, 1120.0, 14.0, true, Align::Left, 1.0);
    let _ = (t, probe);
    let mut rgb = vec![255u8; w * h * 3];
    c.compose_into(&mut rgb);
    rgb
}
