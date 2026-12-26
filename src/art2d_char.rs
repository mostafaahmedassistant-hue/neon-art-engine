//! ART 2D, the character: the drawn figure the engine owns.
//!
//! The spec's build order starts with one character in one pose plus three expressions, a blink and
//! a zoom, and the note that a detailed figure behind a plain background reads cheap - so the figure
//! comes first and the backgrounds (art2d_bg.rs) are drawn to the same level.
//!
//! Nothing here is a shipped PNG. The figure is a rig of vector paths built from
//! `assets2d/char/<name>/character.json`: proportions, part anchors, palette. That is the spec's
//! consistency rule made mechanical - the head is the same drawing in every shot because there is
//! only one head, and an expression swaps a part instead of redrawing a face.
//!
//! What the art does that a flat fill does not:
//!   * line art with a weight hierarchy - one heavy contour, thin interior marks, and a line colour
//!     that is tinted rather than black (the spec's section 7);
//!   * two-step cel shading with a soft penumbra under each hard edge, so cloth and skin read as
//!     volumes and not as stickers;
//!   * gradients on skin, hair and the coat, and specular highlights on the eye, hair and buckle;
//!   * hair as colour masses with pointed locks and a shine band, never as individual strands;
//!   * automatic motion: breath lifts the chest and bobs the head, a blink is four frames, the mouth
//!     cycles visemes, the head sways, and the hem and hair lag the body by a frame or two.
//!
//! The parts are swappable by construction: `draw_face` picks a shape per expression and the body
//! never changes, which is the spec's "few assets, many combinations" rule.

use crate::canvas::{Canvas, Paint, Path, Rgba};
use super::{
    spline_closed, spline_open, ellipse, poly, merge, mixc, mul, with_a, lerp, clamp01, hashf,
    CharDraw, Expr, EyesKind, BrowKind, MouthKind, Motion, PartRec, Rig,
};

// ---------------------------------------------------------------- tone
/// The extra tones the art needs that the rig's palette does not name. Derived, not stored: a
/// character.json stays a short list of the colours that identify a character, and the engine works
/// out the rest, so every character shades the same way.
#[derive(Clone)]
struct Tones { skin_lt: Rgba, skin_dp: Rgba, hair_mid: Rgba, hair_dp: Rgba, coat_dp: Rgba, boot: Rgba, boot_lt: Rgba, metal: Rgba, metal_dk: Rgba, white: Rgba, ink: Rgba }

fn tones(rig: &Rig) -> Tones {
    let p = &rig.pal;
    let w = [1.0, 0.99, 0.97, 1.0];
    Tones {
        skin_lt: mixc(p.skin, w, 0.30),
        skin_dp: mixc(p.skin_shade, p.skin_deep, 0.45),
        hair_mid: mixc(p.hair, p.hair_light, 0.40),
        hair_dp: mul(p.hair_shade, 0.80),
        coat_dp: mul(p.coat_shade, 0.82),
        boot: mul(p.coat_shade, 0.55),
        boot_lt: mixc(mul(p.coat_shade, 0.75), p.coat_light, 0.25),
        metal: [0.80, 0.82, 0.87, 1.0],
        metal_dk: [0.46, 0.48, 0.55, 1.0],
        white: [0.99, 0.98, 0.96, 1.0],
        ink: p.line,
    }
}

// ---------------------------------------------------------------- the pen
/// A drawing pass: the canvas, the rig it draws, and the parts it has placed. Every part records the
/// anchor it was drawn on, so the gate can catch a code change that moves a mouth.
struct Pen<'a> { c: &'a mut Canvas, rig: &'a Rig, t: Tones, parts: Vec<PartRec>, sil: Path }

impl<'a> Pen<'a> {
    fn bent(&self, p: &Path) -> Path { crate::kit_issen::warp(p, self.rig.outfit == "hoodie").unwrap_or_else(|| p.clone()) }
    fn tones(&self) -> Tones { self.t.clone() }
    fn fill(&mut self, p: &Path, col: Rgba) { let p = &self.bent(p); self.c.fill(p, &Paint::solid(col)); }
    fn fillp(&mut self, p: &Path, paint: &Paint) { let p = &self.bent(p); self.c.fill(p, paint); }
    fn grad(&mut self, p: &Path, a: (f32, f32), b: (f32, f32), stops: Vec<Rgba>) { let p = &self.bent(p);
        self.c.fill(p, &Paint::linear(a, b, stops));
    }
    /// A contour. `k` is the weight in line units: 1.2 for the silhouette, 0.8 for a fold, 0.6 for a
    /// crease. The spec's rule is that the line thins as the detail gets smaller, and this is it.
    fn line(&mut self, p: &Path, k: f32, col: Rgba) { let p = &self.bent(p); self.c.stroke(p, self.rig.lw(k), &Paint::solid(col)); }
    fn line_w(&mut self, p: &Path, w: f32, col: Rgba) { let p = &self.bent(p); self.c.stroke(p, w, &Paint::solid(col)); }
    fn rec(&mut self, name: &str, dx: f32, dy: f32) {
        let a = self.rig.a(name);
        self.parts.push(PartRec { name: name.to_string(), anchor: a, drawn: (a.0 + dx, a.1 + dy) });
    }
}

/// A closed shape from landmarks, filled and outlined: the workhorse.
fn part(pen: &mut Pen, pts: &[(f32, f32)], fill: Rgba, k: f32) -> Path {
    let p = spline_closed(pts);
    pen.fill(&p, fill);
    if k > 0.0 { let ink = pen.t.ink; pen.line(&p, k, ink); }
    p
}

/// A cel shadow with a penumbra: the same shape drawn slightly larger at low alpha under the hard
/// one. A blurred edge on a 1080-wide sprite costs more than the whole figure, and at phone scale
/// the two-step edge is what the eye reads anyway.
fn cel(pen: &mut Pen, pts: &[(f32, f32)], col: Rgba, a: f32, grow: f32) {
    let big: Vec<(f32, f32)> = pts.iter().map(|(x, y)| {
        let (cx, cy) = (0.0f32, 0.0f32);
        (x + (x - cx) * grow * 0.02, y + (y - cy) * grow * 0.02)
    }).collect();
    pen.fill(&spline_closed(&big), with_a(col, a * 0.45));
    pen.fill(&spline_closed(pts), with_a(col, a));
}

// ---------------------------------------------------------------- poses
/// Which way a leg is planted. The spec's pose list is long; these are the ones the engine draws,
/// and an unknown pose is caught by the static check rather than rendered as something else.
pub const POSES: [&str; 4] = ["stand", "walk1", "walk2", "run"];

/// Per-side leg placement: how far the ankle and the knee sit from the body's centre line, and how
/// much the foot is lifted. Everything is in head units; a planted foot stays on 7.2, which is what
/// keeps the ground rule true in every pose.
fn leg_of(pose: &str, side: f32) -> (f32, f32, f32) {
    match pose {
        "walk1" => if side > 0.0 { (0.16, 0.06, 0.0) } else { (-0.14, -0.05, 0.05) },
        "walk2" => if side > 0.0 { (0.14, 0.05, 0.05) } else { (-0.16, -0.06, 0.0) },
        "run" => if side > 0.0 { (0.24, 0.10, 0.10) } else { (-0.20, -0.08, 0.0) },
        _ => (0.0, 0.0, 0.0),
    }
}

// ---------------------------------------------------------------- the body
/// Legs and boots. Only the calf and the boot show under the coat, but the thigh is drawn because
/// the knee decides where the calf goes, and a pose that moves the knee must move it.
fn legs(pen: &mut Pen, pose: &str) {
    let (pal, t) = (pen.rig.pal.clone(), pen.tones());
    for side in [-1.0f32, 1.0] {
        crate::kit_issen::begin(side, false);
        let (adx, kdx, lift) = leg_of(pose, side);
        let cx = side * 0.255;
        let ankle = (cx + adx, 6.94 - lift);
        let knee = (cx + kdx, 5.42);
        let hip = (cx, 3.76);
        let thigh = spline_closed(&[
            (hip.0 - 0.150, hip.1), (knee.0 - 0.128, knee.1 - 0.06), (knee.0 - 0.108, knee.1),
            (knee.0 + 0.108, knee.1), (knee.0 + 0.128, knee.1 - 0.06), (hip.0 + 0.150, hip.1),
        ]);
        pen.fill(&thigh, mul(pal.coat_shade, 0.62));
        let calf = spline_closed(&[
            (knee.0 - 0.104, knee.1 - 0.04), (ankle.0 - 0.084, ankle.1 - 0.30), (ankle.0 - 0.062, ankle.1),
            (ankle.0 + 0.062, ankle.1), (ankle.0 + 0.088, ankle.1 - 0.30), (knee.0 + 0.104, knee.1 - 0.04),
        ]);
        pen.grad(&calf, (knee.0, knee.1), (ankle.0, ankle.1), vec![mul(pal.coat_shade, 0.70), mul(pal.coat_shade, 0.52)]);
        pen.line(&calf, 0.85, pal.line);
        pen.fill(&spline_closed(&[
            (ankle.0 - side * 0.020, ankle.1 - 0.02), (ankle.0 - side * 0.058, ankle.1 - 0.36),
            (knee.0 - side * 0.030, knee.1), (knee.0 - side * 0.098, knee.1 - 0.02), (ankle.0 - side * 0.066, ankle.1),
        ]), with_a(t.hair_dp, 0.35));
        let boot = spline_closed(&[
            (ankle.0 - 0.082, 6.58 - lift), (ankle.0 + 0.082, 6.58 - lift), (ankle.0 + 0.092, ankle.1 - 0.02),
            (ankle.0 + 0.150, 7.10 - lift), (ankle.0 + 0.140, 7.19 - lift), (ankle.0 - 0.090, 7.19 - lift),
            (ankle.0 - 0.096, ankle.1 - 0.02),
        ]);
        pen.grad(&boot, (ankle.0, 6.58 - lift), (ankle.0, 7.19), vec![t.boot_lt, t.boot]);
        pen.line(&boot, 0.95, pal.line);
        let bent = pen.bent(&boot); merge(&mut pen.sil, &bent);
        let sole = Path::rect(ankle.0 - 0.096, 7.13 - lift, 0.250, 0.062);
        pen.fill(&sole, mul(t.boot, 0.55));
        pen.line(&sole, 0.7, pal.line);
        let mut cuff = Path::new();
        cuff.move_to(ankle.0 - 0.082, 6.60 - lift);
        cuff.cubic_to(ankle.0 - 0.020, 6.65 - lift, ankle.0 + 0.040, 6.65 - lift, ankle.0 + 0.082, 6.60 - lift);
        pen.line(&cuff, 0.7, with_a(pal.coat_light, 0.85));
        let mut cr = Path::new();
        cr.move_to(ankle.0 - 0.060, 6.86 - lift);
        cr.cubic_to(ankle.0 - 0.010, 6.92 - lift, ankle.0 + 0.040, 6.92 - lift, ankle.0 + 0.070, 6.88 - lift);
        pen.line(&cr, 0.55, with_a(t.metal_dk, 0.55));
        crate::kit_issen::end();
    }
    pen.rec("ankle", 0.0, -0.02);
    pen.rec("foot", 0.0, 0.0);
}

/// The coat: a tailored garment with a waist, not a sack. Everything the spec asks of cloth is here -
/// drawn folds, a seam, a hem shadow, a belt that gives the figure a shape, and two tones of cel.
fn coat(pen: &mut Pen, bob: f32, sway: f32) {
    let (pal, t) = (pen.rig.pal.clone(), pen.tones());
    let s = sway * 0.010;
    let body = spline_closed(&[
        (0.00, 1.36 + bob), (0.34, 1.40 + bob), (0.72, 1.50 + bob), (0.86, 1.74 + bob),
        (0.80, 2.30 + bob), (0.70, 2.78 + bob), (0.60, 3.04), (0.66, 3.60),
        (0.74, 4.35), (0.84, 5.10), (0.92 + s, 5.56), (0.30, 5.62 + s * 0.4), (-0.30, 5.62 + s * 0.4),
        (-0.92 + s, 5.56), (-0.84, 5.10), (-0.74, 4.35), (-0.66, 3.60), (-0.60, 3.04),
        (-0.70, 2.78 + bob), (-0.80, 2.30 + bob), (-0.86, 1.74 + bob), (-0.72, 1.50 + bob), (-0.34, 1.40 + bob),
    ]);
    pen.grad(&body, (0.0, 1.40 + bob), (0.0, 5.62), vec![pal.coat_light, pal.coat, mul(pal.coat, 0.86)]);
    // the shadow side: one band down the side away from the key light, following the silhouette
    cel(pen, &[
        (0.30, 1.46 + bob), (0.66, 1.58 + bob), (0.78, 2.30 + bob), (0.68, 2.80 + bob),
        (0.58, 3.10), (0.64, 3.66), (0.72, 4.40), (0.82, 5.14), (0.90, 5.56),
        (0.56, 5.58), (0.52, 4.40), (0.46, 3.60), (0.40, 3.10), (0.46, 2.70), (0.50, 2.10 + bob),
    ], pal.coat_shade, 0.72, 1.0);
    // folds: three long creases pulled from the waist to the hem, each thinner at its ends
    for (x0, y0, x1, y1, k) in [(-0.44f32, 3.10f32, -0.62f32, 5.52f32, 0.85f32), (-0.06, 3.16, -0.16, 5.56, 0.7), (0.34, 3.10, 0.50, 5.50, 0.75)] {
        let mut f = Path::new();
        f.move_to(x0, y0);
        f.cubic_to(x0 - 0.06, y0 + 0.8, x1 - 0.02, y1 - 0.9, x1, y1);
        pen.line(&f, k, with_a(t.coat_dp, 0.85));
    }
    // a knee-level crease on each side, where the coat breaks over the legs
    for side in [-1.0f32, 1.0] {
        let mut k = Path::new();
        k.move_to(side * 0.50, 5.02);
        k.cubic_to(side * 0.40, 5.16, side * 0.26, 5.20, side * 0.14, 5.18);
        pen.line(&k, 0.6, with_a(t.coat_dp, 0.6));
    }
    // the hem: a shadow band inside the edge, then the contour
    let mut hem = Path::new();
    hem.move_to(-0.92 + s, 5.40);
    hem.cubic_to(-0.30, 5.50, 0.30, 5.50, 0.92 + s, 5.40);
    pen.line(&hem, 0.9, with_a(t.coat_dp, 0.75));
    pen.line(&body, 1.25, pal.line);
    merge(&mut pen.sil, &body);
    // shoulder seams: the two lines that make a sleeve belong to the coat
    for side in [-1.0f32, 1.0] {
        let mut sh = Path::new();
        sh.move_to(side * 0.62, 1.52 + bob);
        sh.cubic_to(side * 0.70, 1.66 + bob, side * 0.74, 1.80 + bob, side * 0.74, 1.94 + bob);
        pen.line(&sh, 0.7, with_a(t.coat_dp, 0.7));
    }
}

/// The front: the opening, the shirt in it, the lapels over its edges, a belt and the buttons. This is
/// the part that tells a viewer the character is wearing clothes rather than a shape.
fn front(pen: &mut Pen, bob: f32) {
    let (pal, t) = (pen.rig.pal.clone(), pen.tones());
    // the gap, and what is behind it: a shirt at the chest, the coat's own lining below the belt
    // the opening stops at the belt: a coat that stays open to the hem reads as a hole in the
    // garment, not as a garment
    let gap = spline_closed(&[
        (0.00, 1.34 + bob), (0.17, 1.44 + bob), (0.145, 2.30 + bob), (0.135, 3.04),
        (-0.135, 3.04), (-0.145, 2.30 + bob), (-0.17, 1.44 + bob),
    ]);
    pen.fill(&gap, mul(pal.coat_shade, 0.55));
    // below the belt the two front panels overlap: one seam, and the shade of the panel underneath
    let mut close = Path::new();
    close.move_to(0.012, 3.06);
    close.cubic_to(0.010, 3.90, 0.014, 4.70, 0.010, 5.56);
    pen.line(&close, 0.7, with_a(t.coat_dp, 0.9));
    let mut overlap = Path::new();
    overlap.move_to(-0.135, 3.08);
    overlap.cubic_to(-0.10, 3.90, -0.10, 4.70, -0.12, 5.54);
    pen.line(&overlap, 0.5, with_a(t.coat_dp, 0.55));
    let shirt = spline_closed(&[
        (0.00, 1.34 + bob), (0.155, 1.46 + bob), (0.115, 2.30 + bob), (0.00, 2.52 + bob),
        (-0.115, 2.30 + bob), (-0.155, 1.46 + bob),
    ]);
    pen.grad(&shirt, (0.0, 1.34 + bob), (0.0, 2.52 + bob), vec![pal.shirt, pal.shirt_shade]);
    pen.fill(&spline_closed(&[(0.02, 1.40 + bob), (0.12, 1.48 + bob), (0.09, 2.30 + bob), (0.02, 2.40 + bob)]), with_a(pal.shirt_shade, 0.55));
    pen.line(&shirt, 0.6, with_a(pal.line_soft, 0.8));
    // the placket down the middle of the shirt, and the collar band it hangs from
    let mut placket = Path::new();
    placket.move_to(0.0, 1.60 + bob);
    placket.cubic_to(0.008, 1.95 + bob, 0.006, 2.24 + bob, 0.0, 2.50 + bob);
    pen.line(&placket, 0.45, with_a(pal.shirt_shade, 0.9));
    for k in 0..2 {
        let y = 1.78 + k as f32 * 0.26 + bob;
        pen.fillp(&Path::circle(0.024, y, 0.014), &Paint::solid(with_a(pal.shirt_shade, 0.85)));
    }
    let mut band = Path::new();
    band.move_to(-0.135, 1.42 + bob);
    band.cubic_to(-0.05, 1.50 + bob, 0.05, 1.50 + bob, 0.135, 1.42 + bob);
    pen.line(&band, 0.55, with_a(pal.shirt_shade, 0.95));
    // a collar under the throat, so the neck meets cloth and not a gap
    let collar = spline_closed(&[
        (-0.20, 1.30 + bob), (-0.06, 1.24 + bob), (0.06, 1.24 + bob), (0.20, 1.30 + bob),
        (0.14, 1.46 + bob), (-0.14, 1.46 + bob),
    ]);
    pen.fill(&collar, pal.shirt_shade);
    pen.line(&collar, 0.65, pal.line_soft);
    // lapels: two shapes with a light face and a dark under-edge, the classic coat read
    for side in [-1.0f32, 1.0] {
        let s = side;
        let lap = spline_closed(&[
            (s * 0.06, 1.36 + bob), (s * 0.30, 1.42 + bob), (s * 0.36, 1.90 + bob), (s * 0.22, 2.44 + bob),
            (s * 0.10, 2.10 + bob), (s * 0.12, 1.70 + bob),
        ]);
        pen.grad(&lap, (s * 0.06, 1.40), (s * 0.30, 2.40), vec![pal.coat_light, mixc(pal.coat_light, pal.coat, 0.5)]);
        pen.line(&lap, 0.85, pal.line);
        let mut under = Path::new();
        under.move_to(s * 0.10, 2.06 + bob);
        under.cubic_to(s * 0.18, 2.20 + bob, s * 0.22, 2.34 + bob, s * 0.22, 2.44 + bob);
        pen.line(&under, 0.7, with_a(t.coat_dp, 0.9));
        // a notch at the lapel's outer corner
        let mut notch = Path::new();
        notch.move_to(s * 0.24, 1.86 + bob);
        notch.line_to(s * 0.34, 1.92 + bob);
        pen.line(&notch, 0.55, with_a(t.coat_dp, 0.7));
    }
    // belt: a band that gives the waist a line, with a buckle and one highlight
    let belt = Path::rect(-0.615, 2.96, 1.23, 0.135);
    pen.fill(&belt, mul(pal.coat_shade, 0.80));
    pen.line(&belt, 0.8, pal.line);
    let buckle = Path::rrect(-0.10, 2.955, 0.20, 0.145, 0.02);
    pen.grad(&buckle, (-0.10, 2.95), (0.10, 3.10), vec![t.metal, t.metal_dk]);
    pen.line(&buckle, 0.6, pal.line);
    pen.fillp(&Path::rect(-0.075, 3.005, 0.15, 0.030), &Paint::solid(t.metal_dk));
    // buttons down the panel, each a small disc with its own shadow
    for y in [3.26f32, 3.80, 4.34, 4.88] {
        pen.fillp(&Path::circle(0.185, y, 0.036), &Paint::solid(mul(pal.coat_shade, 0.62)));
        pen.fillp(&Path::circle(0.180, y - 0.006, 0.022), &Paint::solid(with_a(t.metal, 0.75)));
    }
    // pocket flaps at the hip, angled the way a coat's are
    for side in [-1.0f32, 1.0] {
        let s = side;
        let p = poly(&[(s * 0.34, 3.72), (s * 0.62, 3.78), (s * 0.60, 3.90), (s * 0.33, 3.84)]);
        pen.fill(&p, mixc(pal.coat, pal.coat_shade, 0.55));
        pen.line(&p, 0.6, with_a(t.coat_dp, 0.9));
    }
}

/// A capsule along a centreline: the shape a finger or a thumb segment actually is. Two offsets of
/// the polyline, joined into one closed spline, so a bent finger still reads as one limb.
fn capsule(pen: &mut Pen, pts: &[(f32, f32)], w: f32, col: Rgba, ink: Rgba, k: f32) {
    let mut left: Vec<(f32, f32)> = Vec::new();
    let mut right: Vec<(f32, f32)> = Vec::new();
    for i in 0..pts.len() {
        let (a, b) = if i == 0 { (pts[0], pts[1]) } else if i == pts.len() - 1 { (pts[i - 1], pts[i]) } else { (pts[i - 1], pts[i + 1]) };
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l = (dx * dx + dy * dy).sqrt().max(1e-4);
        let (nx, ny) = (-dy / l * w * 0.5, dx / l * w * 0.5);
        left.push((pts[i].0 + nx, pts[i].1 + ny));
        right.push((pts[i].0 - nx, pts[i].1 - ny));
    }
    let mut ring = left;
    right.reverse();
    ring.extend(right);
    let p = spline_closed(&ring);
    pen.fill(&p, col);
    pen.line(&p, k, ink);
}

/// The hand, built as anatomy rather than as a blob: a palm with a knuckle line, four fingers of
/// three segments each with their own creases and a nail, and a thumb set off the palm at its own
/// angle. `curl` 0 is open, 1 is closed. It is drawn in head units at the wrist, so the same call
/// serves a wide shot and a close-up - which is the point: a hand that only works at phone scale is
/// a shot-by-shot workaround, and this is engine capability.
fn hand_detail(pen: &mut Pen, wrist: (f32, f32), s: f32, curl: f32, tilt: f32) {
    let pal = pen.rig.pal.clone();
    let t = pen.tones();
    let skin = mixc(pal.skin, pal.skin_shade, 0.22);
    let skin_dk = mixc(pal.skin, pal.skin_shade, 0.52);
    // the palm: narrower at the wrist, widening to the knuckles, with the outer edge straighter
    let palm = spline_closed(&[
        (wrist.0 + s * -0.055, wrist.1 - 0.010),
        (wrist.0 + s * 0.062, wrist.1 - 0.006),
        (wrist.0 + s * 0.088 + tilt * 0.012, wrist.1 + 0.075),
        (wrist.0 + s * 0.082 + tilt * 0.016, wrist.1 + 0.128),
        (wrist.0 + s * 0.010 + tilt * 0.014, wrist.1 + 0.140),
        (wrist.0 + s * -0.060 + tilt * 0.008, wrist.1 + 0.104),
        (wrist.0 + s * -0.070, wrist.1 + 0.040),
    ]);
    pen.grad(&palm, (wrist.0, wrist.1 - 0.01), (wrist.0 + s * 0.07, wrist.1 + 0.14),
             vec![mixc(skin, t.skin_lt, 0.35), skin_dk]);
    pen.line(&palm, 0.9, pal.line);
    merge(&mut pen.sil, &palm);
    // four fingers off the knuckle line. Index and middle are the longest, the ring slightly less,
    // the little finger noticeably shorter - that length order is most of what makes a hand a hand.
    let lens = [0.150f32, 0.168, 0.156, 0.124];
    for i in 0..4 {
        let f = i as f32;
        let bx = wrist.0 + s * (0.062 - f * 0.040) + tilt * 0.014;
        let by = wrist.1 + 0.132 - f * 0.004;
        let len = lens[i];
        let bend = curl * 0.85 + 0.06;
        let spread = (f - 1.5) * 0.10;
        let a1 = spread + bend * 0.6;
        let a2 = spread + bend * 1.35;
        let mid = (bx + a1.sin() * len * 0.55 * s.abs().max(0.4), by + a1.cos() * len * 0.55);
        let tip = (mid.0 + a2.sin() * len * 0.45 * s.abs().max(0.4), mid.1 + a2.cos() * len * 0.45);
        capsule(pen, &[(bx, by), mid, tip], 0.060, mixc(skin, t.skin_lt, 0.22), pal.line, 0.6);
        // the creases at the two joints, and the nail on the last segment
        for (p, q) in [((bx, by), mid), (mid, tip)] {
            let mut cr = Path::new();
            let mx = (p.0 + q.0) * 0.5;
            let my = (p.1 + q.1) * 0.5;
            cr.move_to(mx - 0.018, my - 0.006);
            cr.quad_to(mx, my + 0.008, mx + 0.018, my - 0.006);
            pen.line(&cr, 0.32, with_a(t.skin_dp, 0.75));
        }
        pen.fill(&ellipse(tip.0 + a2.sin() * 0.012, tip.1 + a2.cos() * 0.012, 0.013, 0.017),
                 with_a(mixc(pal.skin, [1.0, 1.0, 1.0, 1.0], 0.25), 0.85));
    }
    // the thumb: two segments off the inner edge, lower down and at its own angle
    let tb = (wrist.0 + s * -0.058, wrist.1 + 0.052);
    let tm = (tb.0 + s * -0.045, tb.1 + 0.030 + curl * 0.020);
    let tt = (tm.0 + s * 0.006, tm.1 + 0.052 - curl * 0.020);
    capsule(pen, &[tb, tm, tt], 0.064, mixc(skin, t.skin_lt, 0.12), pal.line, 0.6);
    // the shadow the fingers throw across the palm, so the hand has depth and not just parts
    pen.fill(&spline_closed(&[
        (wrist.0 + s * -0.050 + tilt * 0.008, wrist.1 + 0.104),
        (wrist.0 + s * 0.010 + tilt * 0.014, wrist.1 + 0.140),
        (wrist.0 + s * 0.040 + tilt * 0.014, wrist.1 + 0.126),
        (wrist.0 + s * -0.030 + tilt * 0.008, wrist.1 + 0.096),
    ]), with_a(skin_dk, 0.55));
}

/// Arms: a sleeve with a shoulder seam, an elbow wrinkle, a cuff, and a hand with a thumb and
/// knuckles. The spec puts hands in the swap list; a hand that is one blob is the giveaway.
fn arms(pen: &mut Pen, bob: f32, pose: &str) {
    let (pal, t) = (pen.rig.pal.clone(), pen.tones());
    for side in [-1.0f32, 1.0] {
        crate::kit_issen::begin(side, true);
        let s = side;
        let swing = match pose { "run" => 0.06, "walk1" | "walk2" => 0.025, _ => 0.0 } * s;
        // The wrist lands at the hip and the fingertips at mid-thigh: an arm that stops at the
        // waist makes the figure read short even when every proportion in the rig is right.
        let wrist = (s * (1.00 + swing), 4.02);
        let sleeve = spline_closed(&[
            (s * 0.60, 1.50 + bob), (s * 0.84, 1.56 + bob), (s * 0.97, 1.84 + bob), (s * 1.00, 2.40 + bob),
            (s * 1.02, 3.10), (s * (1.03 + swing), 3.88), (wrist.0 - s * 0.115, wrist.1 + 0.02),
            (s * (0.87 + swing), 3.88), (s * 0.80, 3.10), (s * 0.78, 2.40 + bob), (s * 0.69, 1.80 + bob),
        ]);
        pen.grad(&sleeve, (s * 0.64, 1.58), (s * 1.0, 3.90), vec![pal.coat, mul(pal.coat, 0.86)]);
        cel(pen, &[
            (s * 0.76, 1.70 + bob), (s * 0.84, 1.90 + bob), (s * 0.86, 2.60 + bob), (s * 0.88, 3.40),
            (s * 0.90, 3.86), (s * 0.80, 3.84), (s * 0.79, 3.10), (s * 0.78, 2.40 + bob),
        ], pal.coat_shade, 0.80, 1.0);
        // the elbow is a joint, so it gets a break: two creases on the inside, and the cloth above
        // the joint is drawn a touch wider than below it
        for (dy, k) in [(0.0f32, 0.55f32), (0.13, 0.4)] {
            let mut w = Path::new();
            w.move_to(s * 0.805, 2.94 + dy);
            w.cubic_to(s * 0.86, 2.88 + dy, s * 0.94, 2.90 + dy, s * 0.99, 2.96 + dy);
            pen.line(&w, k, with_a(t.coat_dp, 0.75));
        }
        pen.line(&sleeve, 1.15, pal.line);
        let bent = pen.bent(&sleeve); merge(&mut pen.sil, &bent);
        // the shoulder: a yoke across the top of the sleeve with a seam under it. This is the line
        // that gives the silhouette its structure - without it the shoulder is a soft bulge.
        // the shoulder line: a narrow wedge that follows the slope from the neck out to the
        // shoulder point. Thin on purpose - a thick cap over the sleeve is a puff sleeve, which is
        // the wrong garment.
        let yoke = spline_closed(&[
            (s * 0.26, 1.385 + bob), (s * 0.60, 1.410 + bob), (s * 0.82, 1.520 + bob), (s * 0.905, 1.735 + bob),
            (s * 0.865, 1.790 + bob), (s * 0.775, 1.610 + bob), (s * 0.560, 1.508 + bob), (s * 0.28, 1.487 + bob),
        ]);
        pen.grad(&yoke, (s * 0.28, 1.39), (s * 0.90, 1.79), vec![mixc(pal.coat_light, pal.coat, 0.25), mixc(pal.coat, pal.coat_shade, 0.35)]);
        pen.line(&yoke, 0.9, pal.line);
        let bent = pen.bent(&yoke); merge(&mut pen.sil, &bent);
        // the sleeve head: a short arc under the shoulder point, where the arm meets the body. This
        // is the line that stops the shoulder reading as a soft bulge.
        let mut head = Path::new();
        head.move_to(s * 0.845, 1.700 + bob);
        head.cubic_to(s * 0.930, 1.760 + bob, s * 0.960, 1.860 + bob, s * 0.955, 1.980 + bob);
        pen.line(&head, 0.75, with_a(t.coat_dp, 0.9));
        // the seam under the yoke, running from the neck toward the arm
        let mut seam = Path::new();
        seam.move_to(s * 0.40, 1.505 + bob);
        seam.cubic_to(s * 0.58, 1.545 + bob, s * 0.72, 1.630 + bob, s * 0.80, 1.760 + bob);
        pen.line(&seam, 0.55, with_a(t.coat_dp, 0.8));
        // the cuff, lighter than the sleeve, with a button
        let cuff = spline_closed(&[
            (s * 0.905, 3.80), (s * 1.045, 3.84), (s * 1.03, 4.02), (s * 0.885, 3.98),
        ]);
        pen.fill(&cuff, mixc(pal.coat_light, pal.coat, 0.35));
        pen.line(&cuff, 0.7, pal.line);
        pen.fillp(&Path::circle(s * 0.975, 3.91, 0.022), &Paint::solid(with_a(t.metal, 0.8)));
        // the hand: anatomy rather than a blob - palm, four fingers with their own creases and
        // nails, a thumb at its own angle. Drawn by hand_detail so a close-up and a wide shot get
        // the same hand; the old blob could not survive a 2.6x push-in.
        let _ = wrist;
        crate::kit_issen::end();
    }
}

/// The hands, drawn after the scarf so they sit in front of it, which is what gripping a scarf is.
/// Same call as before, just in the right place in the stack.
fn hands(pen: &mut Pen, pose: &str) {
    for side in [-1.0f32, 1.0] {
        let s = side;
        let swing = match pose { "run" => 0.06, "walk1" | "walk2" => 0.025, _ => 0.0 } * s;
        let wrist = (s * (1.00 + swing), 4.02);
        crate::kit_issen::begin(side, true);
        hand_detail(pen, (wrist.0, wrist.1 + 0.02), s, 0.10, s);
        crate::kit_issen::end();
    }
}

/// The scarf: a band at the throat with a knot and a tail that hangs and twists. It is the warm accent
/// the palette hangs on, so it gets a gradient and two folds rather than one flat red shape.
fn scarf(pen: &mut Pen, bob: f32) {
    let (pal, t) = (pen.rig.pal.clone(), pen.tones());
    // the end of the scarf: it narrows, twists once, and finishes in a point instead of a hem
    let tail = spline_closed(&[
        (-0.255, 1.34 + bob), (-0.095, 1.38 + bob), (-0.075, 1.78), (-0.105, 2.06),
        (-0.145, 2.34), (-0.205, 2.56), (-0.255, 2.30), (-0.268, 2.02), (-0.285, 1.72), (-0.335, 1.48 + bob),
    ]);
    pen.grad(&tail, (-0.33, 1.36), (-0.10, 2.56), vec![mixc(pal.scarf, t.white, 0.10), pal.scarf, pal.scarf_shade]);
    pen.line(&tail, 0.85, pal.line);
    // the twist: the strip turns over itself, so a second lobe crosses it and takes the shade
    let twist = spline_closed(&[
        (-0.250, 1.86), (-0.140, 1.92), (-0.108, 2.10), (-0.170, 2.24), (-0.258, 2.14), (-0.276, 1.98),
    ]);
    pen.fill(&twist, mixc(pal.scarf, pal.scarf_shade, 0.65));
    pen.line(&twist, 0.6, with_a(pal.line_soft, 0.9));
    for (y0, y1) in [(1.50f32, 1.80f32), (2.28f32, 2.50f32)] {
        let mut fold = Path::new();
        fold.move_to(-0.250, y0 + bob);
        fold.cubic_to(-0.180, (y0 + y1) / 2.0 + bob, -0.150, (y0 + y1) / 2.0 + bob, -0.120, y1 + bob);
        pen.line(&fold, 0.45, with_a(mul(pal.scarf_shade, 0.7), 0.9));
    }
    let band = spline_closed(&[
        (-0.33, 1.12 + bob), (-0.14, 1.06 + bob), (0.10, 1.06 + bob), (0.31, 1.14 + bob),
        (0.33, 1.42 + bob), (0.10, 1.48 + bob), (-0.12, 1.48 + bob), (-0.34, 1.42 + bob),
    ]);
    pen.grad(&band, (-0.33, 1.10), (0.33, 1.48), vec![mixc(pal.scarf, t.white, 0.14), pal.scarf, pal.scarf_shade]);
    pen.line(&band, 0.95, pal.line);
    cel(pen, &[
        (-0.02, 1.10 + bob), (0.30, 1.16 + bob), (0.32, 1.42 + bob), (0.06, 1.46 + bob), (0.04, 1.20 + bob),
    ], pal.scarf_shade, 0.8, 1.0);
    // The knot. A scarf tied at the throat is cloth crossing itself, so it is drawn as two lobes
    // with the band passing under the first and over the second, a fold where it turns, and the two
    // ends leaving at different angles. A rounded box is what a knot looks like only from the front
    // of a diagram.
    let lobe_l = spline_closed(&[
        (-0.315, 1.185 + bob), (-0.205, 1.165 + bob), (-0.135, 1.235 + bob), (-0.140, 1.345 + bob),
        (-0.215, 1.405 + bob), (-0.305, 1.375 + bob), (-0.335, 1.275 + bob),
    ]);
    pen.grad(&lobe_l, (-0.33, 1.17), (-0.14, 1.40), vec![mixc(pal.scarf, pal.scarf_shade, 0.35), pal.scarf_shade]);
    pen.line(&lobe_l, 0.75, pal.line);
    // the band passing under: a dark crescent at the lower edge of the left lobe
    let under = spline_closed(&[
        (-0.300, 1.330 + bob), (-0.225, 1.395 + bob), (-0.150, 1.345 + bob), (-0.190, 1.300 + bob),
    ]);
    pen.fill(&under, with_a(mul(pal.scarf_shade, 0.55), 0.95));
    pen.line(&under, 0.45, with_a(pal.line_soft, 0.85));
    // the right lobe crosses over the left one, so it is lighter and its outline is complete
    let lobe_r = spline_closed(&[
        (-0.185, 1.205 + bob), (-0.085, 1.180 + bob), (-0.020, 1.245 + bob), (-0.030, 1.340 + bob),
        (-0.105, 1.395 + bob), (-0.180, 1.360 + bob), (-0.205, 1.280 + bob),
    ]);
    pen.grad(&lobe_r, (-0.20, 1.18), (-0.02, 1.40), vec![mixc(pal.scarf, t.white, 0.18), pal.scarf, pal.scarf_shade]);
    pen.line(&lobe_r, 0.75, pal.line);
    // the fold where the cloth turns out of the knot, and the specular on the crest of each lobe
    let mut turn = Path::new();
    turn.move_to(-0.150, 1.235 + bob);
    turn.cubic_to(-0.120, 1.290 + bob, -0.110, 1.330 + bob, -0.128, 1.372 + bob);
    pen.line(&turn, 0.5, with_a(pal.line_soft, 0.9));
    let mut crest = Path::new();
    crest.move_to(-0.290, 1.215 + bob);
    crest.cubic_to(-0.245, 1.190 + bob, -0.200, 1.190 + bob, -0.168, 1.215 + bob);
    pen.line(&crest, 0.55, with_a([0.98, 0.90, 0.88, 1.0], 0.42));
    let mut crest2 = Path::new();
    crest2.move_to(-0.170, 1.230 + bob);
    crest2.cubic_to(-0.130, 1.205 + bob, -0.085, 1.205 + bob, -0.050, 1.232 + bob);
    pen.line(&crest2, 0.5, with_a([0.98, 0.90, 0.88, 1.0], 0.38));
    // the short end leaves the knot upward and to the right, at a different angle from the tail
    let stub = spline_closed(&[
        (-0.060, 1.240 + bob), (0.010, 1.225 + bob), (0.030, 1.300 + bob), (-0.010, 1.345 + bob),
        (-0.062, 1.320 + bob),
    ]);
    pen.grad(&stub, (-0.06, 1.23), (0.03, 1.34), vec![mixc(pal.scarf, t.white, 0.12), pal.scarf_shade]);
    pen.line(&stub, 0.65, pal.line);
}

/// The neck and the head. The head is drawn once, from the rig's own width, so a character's skull is
/// the same shape in every shot; only the parts on it change.
fn head(pen: &mut Pen, bob: f32, head_dx: f32) {
    let (pal, t) = (pen.rig.pal.clone(), pen.tones());
    let hx = head_dx;
    let neck = spline_closed(&[
        (-0.098 + hx * 0.4, 0.99 + bob), (0.098 + hx * 0.4, 0.99 + bob), (0.112 + hx * 0.4, 1.18 + bob),
        (0.126 + hx * 0.4, 1.36 + bob), (-0.126 + hx * 0.4, 1.36 + bob), (-0.112 + hx * 0.4, 1.18 + bob),
    ]);
    pen.grad(&neck, (-0.10, 0.99 + bob), (0.10, 1.30 + bob), vec![mixc(pal.skin_shade, pal.skin_deep, 0.35), pal.skin]);
    // the shadow the jaw throws on the throat: what makes a head sit on a neck
    pen.fill(&spline_closed(&[
        (-0.100 + hx * 0.4, 0.985 + bob), (0.100 + hx * 0.4, 0.985 + bob), (0.106 + hx * 0.4, 1.12 + bob),
        (0.00 + hx * 0.4, 1.20 + bob), (-0.106 + hx * 0.4, 1.12 + bob),
    ]), with_a(pal.skin_deep, 0.75));
    pen.line(&neck, 0.8, pal.line);
    pen.rec("neck", hx * 0.4, bob);

    let skull = spline_closed(&[
        (0.000 + hx, 0.004 + bob), (0.170 + hx, 0.014 + bob), (0.290 + hx, 0.075 + bob), (0.355 + hx, 0.185 + bob),
        (0.375 + hx, 0.300 + bob), (0.372 + hx, 0.400 + bob), (0.356 + hx, 0.520 + bob), (0.326 + hx, 0.640 + bob),
        (0.276 + hx, 0.780 + bob), (0.200 + hx, 0.900 + bob), (0.105 + hx, 0.976 + bob), (0.000 + hx, 1.000 + bob),
        (-0.105 + hx, 0.976 + bob), (-0.200 + hx, 0.900 + bob), (-0.276 + hx, 0.780 + bob), (-0.326 + hx, 0.640 + bob),
        (-0.356 + hx, 0.520 + bob), (-0.372 + hx, 0.400 + bob), (-0.375 + hx, 0.300 + bob), (-0.355 + hx, 0.185 + bob),
        (-0.290 + hx, 0.075 + bob), (-0.170 + hx, 0.014 + bob),
    ]);
    pen.grad(&skull, (0.0, 0.02 + bob), (0.0, 1.00 + bob), vec![pal.skin, mixc(pal.skin, pal.skin_shade, 0.45)]);
    // cheek highlight and jaw shade: one soft light, one cel step, both inside the head's own edge
    pen.fillp(&ellipse(0.20 + hx, 0.66 + bob, 0.135, 0.185), &Paint::radial((0.20 + hx, 0.66 + bob), 0.0, 0.185, vec![with_a(t.skin_lt, 0.55), with_a(t.skin_lt, 0.0)]));
    // the shade sits under the cheekbone and stops above the jaw: on the jaw it reads as stubble
    cel(pen, &[
        (0.17 + hx, 0.475 + bob), (0.345 + hx, 0.455 + bob), (0.352 + hx, 0.535 + bob), (0.318 + hx, 0.625 + bob),
        (0.262 + hx, 0.700 + bob), (0.205 + hx, 0.668 + bob), (0.186 + hx, 0.590 + bob), (0.168 + hx, 0.520 + bob),
    ], pal.skin_shade, 0.40, 1.0);
    // ear
    let ear = spline_closed(&[(0.352 + hx, 0.545 + bob), (0.398 + hx, 0.560 + bob), (0.404 + hx, 0.650 + bob), (0.372 + hx, 0.712 + bob), (0.346 + hx, 0.660 + bob)]);
    pen.fill(&ear, mixc(pal.skin, pal.skin_shade, 0.30));
    pen.line(&ear, 0.7, pal.line_soft);
    let mut inner = Path::new();
    inner.move_to(0.370 + hx, 0.585 + bob);
    inner.cubic_to(0.386 + hx, 0.610 + bob, 0.382 + hx, 0.650 + bob, 0.366 + hx, 0.672 + bob);
    pen.line(&inner, 0.45, with_a(pal.skin_deep, 0.9));
    pen.line(&skull, 1.2, pal.line);
    merge(&mut pen.sil, &skull);
    pen.rec("chin", hx, bob);
}

/// Hair, back to front: the mass behind the head, the bangs with their pointed locks, the two side
/// locks that frame the face, and the shine band. The spec is explicit that hair is colour masses
/// with gradients and a highlight, never individual strands - this is that, and the locks are what
/// make it read as drawn rather than as a helmet.
fn hair_back(pen: &mut Pen, bob: f32, sway: f32) {
    let (pal, t) = (pen.rig.pal.clone(), pen.tones());
    let s = sway * 0.02;
    let mass = spline_closed(&[
        (0.00, -0.15 + bob), (0.30, -0.10 + bob), (0.46, 0.10 + bob), (0.52, 0.50 + bob), (0.50, 0.90 + bob),
        (0.55, 1.20), (0.58 + s, 1.44), (0.46 + s, 1.34), (0.40 + s, 1.54), (0.30 + s * 0.6, 1.40),
        (0.16 + s * 0.4, 1.52), (0.00 + s * 0.2, 1.36), (-0.16 + s * 0.4, 1.52), (-0.30 + s * 0.6, 1.40),
        (-0.40 + s, 1.54), (-0.46 + s, 1.34), (-0.58 + s, 1.44), (-0.55, 1.20), (-0.50, 0.90 + bob),
        (-0.52, 0.50 + bob), (-0.46, 0.10 + bob), (-0.30, -0.10 + bob),
    ]);
    pen.grad(&mass, (0.0, -0.15), (0.0, 1.5), vec![pal.hair, mixc(pal.hair, pal.hair_shade, 0.45), t.hair_dp]);
    pen.line(&mass, 1.1, pal.line);
    merge(&mut pen.sil, &mass);
    // the inside of the mass, where the neck is: dark, so the hair reads as volume behind the head
    pen.fill(&spline_closed(&[
        (0.30, 0.30), (0.44, 0.50), (0.44, 1.10), (0.30, 1.30), (0.26, 0.90),
    ]), with_a(t.hair_dp, 0.55));
    pen.fill(&spline_closed(&[
        (-0.30, 0.30), (-0.44, 0.50), (-0.44, 1.10), (-0.30, 1.30), (-0.26, 0.90),
    ]), with_a(t.hair_dp, 0.55));
}

fn hair_front(pen: &mut Pen, bob: f32, head_dx: f32) {
    let (pal, t) = (pen.rig.pal.clone(), pen.tones());
    let hx = head_dx;
    // bangs: five locks of different lengths, cut so the forehead shows between them
    let bangs = spline_closed(&[
        (-0.386 + hx, 0.340 + bob), (-0.396 + hx, 0.120 + bob), (-0.330 + hx, -0.030 + bob), (-0.170 + hx, -0.075 + bob),
        (0.010 + hx, -0.070 + bob), (0.190 + hx, -0.030 + bob), (0.330 + hx, 0.060 + bob), (0.392 + hx, 0.240 + bob),
        (0.352 + hx, 0.286 + bob), (0.318 + hx, 0.250 + bob), (0.286 + hx, 0.316 + bob), (0.246 + hx, 0.232 + bob),
        (0.196 + hx, 0.300 + bob), (0.160 + hx, 0.236 + bob), (0.124 + hx, 0.284 + bob), (0.070 + hx, 0.238 + bob),
        (0.026 + hx, 0.372 + bob), (0.014 + hx, 0.386 + bob), (-0.020 + hx, 0.300 + bob), (-0.052 + hx, 0.268 + bob),
        (-0.088 + hx, 0.330 + bob), (-0.128 + hx, 0.246 + bob), (-0.166 + hx, 0.286 + bob), (-0.204 + hx, 0.222 + bob),
        (-0.232 + hx, 0.318 + bob), (-0.262 + hx, 0.404 + bob), (-0.276 + hx, 0.412 + bob), (-0.288 + hx, 0.300 + bob),
    ]);
    pen.grad(&bangs, (0.0, -0.07), (0.0, 0.42), vec![mixc(pal.hair, pal.hair_light, 0.30), pal.hair, pal.hair_shade]);
    pen.line(&bangs, 1.15, pal.line);
    merge(&mut pen.sil, &bangs);
    // the shine band: the spec's highlight on hair, drawn as a broken crown of wedges
    for (x0, x1, y0, y1, a) in [(-0.30f32, -0.19f32, 0.115f32, 0.085f32, 0.55f32), (-0.15, -0.05, 0.075, 0.055, 0.62), (0.02, 0.13, 0.080, 0.055, 0.58), (0.18, 0.29, 0.125, 0.095, 0.5)] {
        let w = poly(&[(x0 + hx, y0 + bob), (x1 + hx, y1 + bob), (x1 + hx, y1 + 0.038 + bob), (x0 + hx, y0 + 0.030 + bob)]);
        pen.fill(&w, with_a(pal.hair_light, a));
    }
    // strand separations: three thin marks that follow the bangs' sweep
    for (x, k) in [(-0.22f32, 0.5f32), (-0.02, 0.45), (0.20, 0.5)] {
        let mut st = Path::new();
        st.move_to(x + hx, -0.02 + bob);
        st.cubic_to(x + 0.03 + hx, 0.10 + bob, x + 0.05 + hx, 0.22 + bob, x + 0.06 + hx, 0.33 + bob);
        pen.line(&st, k, with_a(t.hair_dp, 0.75));
    }
    // side locks: the two long pieces in front of the ears, each ending in a point
    for side in [-1.0f32, 1.0] {
        let s = side;
        let lock = spline_closed(&[
            (s * 0.352 + hx, 0.06 + bob), (s * 0.400 + hx, 0.34 + bob), (s * 0.404 + hx, 0.70 + bob),
            (s * 0.372 + hx, 0.98), (s * 0.330 + hx, 1.06), (s * 0.310 + hx, 0.82), (s * 0.300 + hx, 0.44 + bob),
            (s * 0.286 + hx, 0.10 + bob),
        ]);
        pen.grad(&lock, (s * 0.30, 0.10), (s * 0.40, 1.00), vec![mixc(pal.hair, pal.hair_light, 0.22), pal.hair, pal.hair_shade]);
        pen.line(&lock, 1.0, pal.line);
        pen.fill(&spline_closed(&[
            (s * 0.386 + hx, 0.26 + bob), (s * 0.410 + hx, 0.52 + bob), (s * 0.400 + hx, 0.80), (s * 0.352 + hx, 0.96),
            (s * 0.362 + hx, 0.60), (s * 0.348 + hx, 0.30 + bob),
        ]), with_a(t.hair_dp, 0.7));
    }
}

// ---------------------------------------------------------------- the face
/// One eye. Sclera, a limbal ring, an iris lit from below, a pupil, two highlights, a heavy upper
/// lash, a crease above it and a light lower lid. `blink` closes it; `kind` changes the aperture.
fn eye(pen: &mut Pen, cx: f32, cy: f32, w: f32, h0: f32, kind: EyesKind, blink: f32, tears: bool, side: f32, bob: f32) {
    let pal = pen.rig.pal.clone();
    let t = pen.tones();
    let hw = w / 2.0;
    let mut h = h0 / 2.0;
    let mut look = (0.0f32, 0.0f32);
    match kind {
        EyesKind::Open => {}
        EyesKind::Half => { h *= 0.66; }
        EyesKind::Closed => { h = 0.0; }
        EyesKind::Wide => { h *= 1.10; }
        EyesKind::Down => { look = (0.0, 0.014); }
    }
    let shut = h * (1.0 - blink);
    if blink > 0.72 {
        let mut l = Path::new();
        l.move_to(cx - hw * 0.94, cy + 0.002 + bob);
        l.cubic_to(cx - hw * 0.4, cy + 0.026 + bob, cx + hw * 0.4, cy + 0.024 + bob, cx + hw * 1.02, cy - 0.004 + bob);
        pen.line(&l, 1.5, pal.line);
        let mut lash = Path::new();
        lash.move_to(cx + side * hw * 1.0, cy - 0.002 + bob);
        lash.line_to(cx + side * hw * 1.20, cy - 0.024 + bob);
        pen.line(&lash, 1.0, pal.line);
        return;
    }
    let sclera = spline_closed(&[
        (cx - hw, cy + 0.004 + bob), (cx - hw * 0.44, cy - shut * 0.86 + bob), (cx + hw * 0.06, cy - shut * 1.02 + bob),
        (cx + hw * 0.58, cy - shut * 0.74 + bob), (cx + hw, cy - 0.002 + bob), (cx + hw * 0.52, cy + shut * 0.60 + bob),
        (cx + hw * 0.02, cy + shut * 0.80 + bob), (cx - hw * 0.48, cy + shut * 0.58 + bob),
    ]);
    pen.fill(&sclera, mixc(pal.eye_white, [0.84, 0.87, 0.93, 1.0], 0.40));
    let r = hw * 0.80;
    let icx = cx + look.0;
    let icy = cy + look.1 + bob;
    pen.c.fill(&ellipse(icx, icy, r, shut * 0.98), &Paint::radial((icx, icy + shut * 0.35), 0.0, r, vec![
        mixc(pal.iris, [1.0, 1.0, 1.0, 1.0], 0.42), pal.iris, mixc(pal.iris, pal.iris_deep, 0.55), pal.iris_deep,
    ]));
    pen.fill(&ellipse(icx, icy, r, shut * 0.98), with_a(pal.iris_deep, 0.0));
    pen.c.fill(&ellipse(icx, icy, r, shut * 0.98), &Paint::linear((icx, icy - shut), (icx, icy + shut), vec![
        with_a(pal.iris_deep, 0.42), with_a(pal.iris_deep, 0.0), with_a(pal.iris_deep, 0.22),
    ]));
    // the limbal ring: a dark rim that separates the iris from the sclera
    let mut rim = Path::new();
    rim = ellipse(icx, icy, r, shut * 0.98);
    pen.line(&rim, 0.55, with_a(pal.iris_deep, 0.85));
    pen.fill(&ellipse(icx, icy, r * 0.40, shut * 0.44), pal.pupil);
    pen.fill(&Path::circle(icx - r * 0.34, icy - shut * 0.34, r * 0.30), with_a(t.white, 0.96));
    pen.fill(&Path::circle(icx + r * 0.30, icy + shut * 0.28, r * 0.13), with_a(t.white, 0.72));
    // the lid's shadow across the top of the eye
    pen.fill(&spline_closed(&[
        (cx - hw * 0.96, cy + bob), (cx - hw * 0.30, cy - shut * 0.96 + bob), (cx + hw * 0.50, cy - shut * 0.92 + bob),
        (cx + hw * 0.96, cy + bob), (cx + hw * 0.20, cy - shut * 0.52 + bob), (cx - hw * 0.40, cy - shut * 0.48 + bob),
    ]), with_a(mul(pal.iris_deep, 0.6), 0.40));
    // upper lash: heavy at the outer corner, thinning to the inner one, with a flick past the eye
    let mut lid = Path::new();
    lid.move_to(cx - hw * 1.00, cy + 0.002 + bob);
    lid.cubic_to(cx - hw * 0.44, cy - shut * 0.94 + bob, cx + hw * 0.06, cy - shut * 1.08 + bob, cx + hw * 0.58, cy - shut * 0.80 + bob);
    lid.cubic_to(cx + hw * 0.80, cy - shut * 0.62 + bob, cx + hw * 0.96, cy - shut * 0.24 + bob, cx + hw * 1.02, cy - 0.004 + bob);
    pen.line(&lid, 1.9, pal.line);
    let mut flick = Path::new();
    flick.move_to(cx + side * hw * 0.96, cy - 0.006 + bob);
    flick.line_to(cx + side * hw * 1.26, cy - 0.032 + bob);
    pen.line(&flick, 1.1, pal.line);
    // the crease above the lash: the line that makes a lid and not a sticker
    let mut crease = Path::new();
    crease.move_to(cx - hw * 0.70, cy - shut * 0.86 + bob);
    crease.cubic_to(cx - hw * 0.20, cy - shut * 1.30 + bob, cx + hw * 0.34, cy - shut * 1.28 + bob, cx + hw * 0.80, cy - shut * 0.94 + bob);
    pen.line(&crease, 0.45, with_a(pal.skin_deep, 0.75));
    let mut low = Path::new();
    low.move_to(cx - hw * 0.78, cy + shut * 0.52 + bob);
    low.cubic_to(cx - hw * 0.30, cy + shut * 0.88 + bob, cx + hw * 0.30, cy + shut * 0.86 + bob, cx + hw * 0.74, cy + shut * 0.50 + bob);
    pen.line(&low, 0.7, with_a(pal.line_soft, 0.9));
    if tears {
        let mut wl = Path::new();
        wl.move_to(cx - hw * 0.70, cy + shut * 0.58 + bob);
        wl.cubic_to(cx - hw * 0.28, cy + shut * 0.92 + bob, cx + hw * 0.28, cy + shut * 0.90 + bob, cx + hw * 0.66, cy + shut * 0.56 + bob);
        pen.line(&wl, 0.9, with_a([0.92, 0.97, 1.0, 1.0], 0.75));
    }
}

fn face(pen: &mut Pen, f: &Expr, m: &Motion, bob: f32, head_dx: f32) {
    let rig = pen.rig;
    let pal = rig.pal.clone();
    let t = pen.tones();
    let hx = head_dx;
    let ex = (rig.w_eye_gap + rig.w_eye) / 2.0;
    let ey = 0.605;
    let brow_y = 0.535;
    let mouth_y = 0.850 + m.inject_mouth;
    // blush: a soft wash, not a disc, and it sits under everything else on the face
    if f.blush > 0.01 {
        for side in [-1.0f32, 1.0] {
            let bx = side * 0.235 + hx;
            pen.c.fill(&ellipse(bx, 0.735 + bob, 0.105, 0.058), &Paint::radial((bx, 0.735 + bob), 0.0, 0.105, vec![with_a(pal.blush, 0.50 * f.blush), with_a(pal.blush, 0.18 * f.blush), with_a(pal.blush, 0.0)]));
        }
    }
    // brows: thin at the outer end, thick at the inner one, and four angles to choose from
    for side in [-1.0f32, 1.0] {
        let cx = side * ex + hx;
        let (inner_y, outer_y, arch) = match f.brows {
            BrowKind::Normal => (0.004, 0.014, -0.030),
            BrowKind::Worried => (0.034, -0.004, -0.010),
            BrowKind::Angry => (-0.030, 0.020, -0.008),
            BrowKind::Raised => (0.014, 0.004, -0.050),
        };
        let inner = (cx - side * 0.066, brow_y + inner_y + bob);
        let outer = (cx + side * 0.090, brow_y + outer_y + bob);
        let mid = ((inner.0 + outer.0) / 2.0, brow_y + (inner_y + outer_y) / 2.0 + arch + bob);
        let th = 0.024;
        let brow = spline_closed(&[
            (inner.0, inner.1 - th * 0.62), (mid.0, mid.1 - th * 0.40), (outer.0, outer.1 - th * 0.10),
            (outer.0, outer.1 + th * 0.16), (mid.0, mid.1 + th * 0.36), (inner.0, inner.1 + th * 0.60),
        ]);
        pen.fill(&brow, mixc(pal.hair, pal.line, 0.42));
    }
    for side in [-1.0f32, 1.0] {
        eye(pen, side * ex + hx, ey, rig.w_eye, 0.176, f.eyes, m.blink, f.tears, side, bob);
    }
    // nose: a shadow, a highlight, no outline. An outlined nose is the thing that makes a drawn face
    // read as a cartoon of a cartoon.
    let mut nose = Path::new();
    nose.move_to(0.012 + hx, 0.735 + bob);
    nose.cubic_to(0.030 + hx, 0.762 + bob, 0.030 + hx, 0.775 + bob, 0.006 + hx, 0.780 + bob);
    pen.line(&nose, 0.6, with_a(pal.skin_deep, 0.85));
    pen.fillp(&ellipse(-0.010 + hx, 0.742 + bob, 0.022, 0.030), &Paint::radial((-0.010 + hx, 0.742 + bob), 0.0, 0.030, vec![with_a(t.skin_lt, 0.5), with_a(t.skin_lt, 0.0)]));
    // mouth
    if m.talk > 0.01 {
        let (vw, vh) = match (m.talk * 4.0).round() as i32 {
            0 => (0.048, 0.014), 1 => (0.056, 0.028), 2 => (0.044, 0.040), 3 => (0.068, 0.032), _ => (0.062, 0.048),
        };
        let shape = ellipse(0.0 + hx, mouth_y + bob, vw, vh);
        pen.fill(&shape, mixc(pal.lip, pal.pupil, 0.66));
        pen.line(&shape, 0.65, with_a(pal.lip, 0.95));
        pen.fill(&ellipse(0.0 + hx, mouth_y - vh * 0.52 + bob, vw * 0.84, vh * 0.24), with_a([0.99, 0.97, 0.94, 1.0], 0.90));
        pen.fill(&ellipse(0.0 + hx, mouth_y + vh * 0.48 + bob, vw * 0.60, vh * 0.28), with_a(mixc(pal.lip, pal.pupil, 0.8), 0.85));
    } else {
        match f.mouth {
            MouthKind::Closed => {
                let mut mm = Path::new();
                mm.move_to(-0.052 + hx, mouth_y - 0.006 + bob);
                mm.cubic_to(-0.018 + hx, mouth_y + 0.014 + bob, 0.018 + hx, mouth_y + 0.014 + bob, 0.052 + hx, mouth_y - 0.006 + bob);
                pen.line(&mm, 0.75, pal.lip);
                pen.fill(&ellipse(0.0 + hx, mouth_y + 0.026 + bob, 0.030, 0.012), with_a(pal.lip, 0.35));
            }
            MouthKind::Sad => {
                let mut mm = Path::new();
                mm.move_to(-0.056 + hx, mouth_y + 0.018 + bob);
                mm.cubic_to(-0.020 + hx, mouth_y - 0.010 + bob, 0.020 + hx, mouth_y - 0.010 + bob, 0.056 + hx, mouth_y + 0.018 + bob);
                pen.line(&mm, 0.8, pal.lip);
            }
            MouthKind::Smile => {
                let mut mm = Path::new();
                mm.move_to(-0.058 + hx, mouth_y - 0.012 + bob);
                mm.cubic_to(-0.022 + hx, mouth_y + 0.024 + bob, 0.022 + hx, mouth_y + 0.024 + bob, 0.058 + hx, mouth_y - 0.012 + bob);
                pen.line(&mm, 0.85, pal.lip);
                pen.fill(&ellipse(0.0 + hx, mouth_y + 0.030 + bob, 0.026, 0.010), with_a(pal.lip, 0.30));
            }
            MouthKind::Scream => {
                let shape = ellipse(0.0 + hx, mouth_y + 0.008 + bob, 0.050, 0.070);
                pen.fill(&shape, mixc(pal.lip, pal.pupil, 0.58));
                pen.line(&shape, 0.7, pal.line);
                pen.fill(&ellipse(0.0 + hx, mouth_y - 0.026 + bob, 0.040, 0.014), with_a([0.99, 0.97, 0.94, 1.0], 0.9));
            }
            _ => {
                let shape = ellipse(0.0 + hx, mouth_y + bob, 0.046, 0.026);
                pen.fill(&shape, mixc(pal.lip, pal.pupil, 0.45));
                pen.line(&shape, 0.6, pal.line);
            }
        }
    }
    // tears: a streak from each lower lid and a drop that falls with the frame's own sway
    if f.tears {
        for side in [-1.0f32, 1.0] {
            let cx = side * ex + hx;
            let mut tr = Path::new();
            tr.move_to(cx + side * 0.008, ey + 0.062 + bob);
            tr.cubic_to(cx + side * 0.018, ey + 0.12 + bob, cx + side * 0.014, ey + 0.18 + bob, cx + side * 0.006, ey + 0.225 + bob);
            pen.line(&tr, 1.5, with_a([0.86, 0.93, 1.0, 1.0], 0.50));
            let dy = ey + 0.16 + 0.09 * m.sway + bob;
            pen.fill(&Path::circle(cx + side * 0.008, dy, 0.017), with_a([0.90, 0.96, 1.0, 1.0], 0.78));
            pen.fill(&Path::circle(cx + side * 0.013, dy - 0.006, 0.006), with_a([1.0, 1.0, 1.0, 1.0], 0.92));
        }
    }
    pen.rec("brow", hx, bob);
    pen.rec("eyes", hx, bob);
    pen.rec("mouth", hx, bob + m.inject_mouth);
}


/// Wet: what the rain does to her. A figure standing in a downpour with a dry coat reads as pasted
/// on, so when the rain crosses in front she gets the three cues a person actually sees - cloth a
/// shade darker across the shoulders where the water lands, hair stuck down in clumps instead of
/// floating in masses, and small hard speculars on the edges the light catches. Off with
/// CUTE3D_2D_RAIN_OLD=1, the same switch that puts the rain back in one sheet.
fn wet(pen: &mut Pen, bob: f32, sway: f32) {
    let (pal, t) = (pen.rig.pal.clone(), pen.tones());
    // the shoulders: the water darkens the cloth from the top edge down, heaviest at the crown of
    // the shoulder where it runs off
    for side in [-1.0f32, 1.0] {
        let s = side;
        pen.fill(&spline_closed(&[
            (s * 0.30, 1.40 + bob), (s * 0.74, 1.46 + bob), (s * 0.88, 1.70 + bob), (s * 0.86, 2.06 + bob),
            (s * 0.70, 1.92 + bob), (s * 0.52, 1.66 + bob), (s * 0.34, 1.54 + bob),
        ]), with_a(t.coat_dp, 0.42));
        // the hard edge the light catches along the shoulder line
        let mut hi = Path::new();
        hi.move_to(s * 0.34, 1.425 + bob);
        hi.cubic_to(s * 0.58, 1.44 + bob, s * 0.76, 1.52 + bob, s * 0.86, 1.70 + bob);
        pen.line(&hi, 0.55, with_a([0.86, 0.92, 1.0, 1.0], 0.34));
        // and down the outer edge of the sleeve
        let mut sh = Path::new();
        sh.move_to(s * 0.90, 1.86 + bob);
        sh.cubic_to(s * 0.99, 2.40 + bob, s * 1.01, 3.00, s * 1.00, 3.60);
        pen.line(&sh, 0.45, with_a([0.84, 0.90, 1.0, 1.0], 0.26));
    }
    // hair: stuck down in clumps. A wedge of darker hair over each of a few locks, with its own
    // highlight on the wet side, reads as weight - the thing a dry mass never has.
    for (x0, x1, y0, y1, k) in [
        (-0.30f32, -0.16f32, 0.02f32, 0.34f32, 0.55f32),
        (-0.06, 0.06, -0.03, 0.30, 0.45),
        (0.14, 0.28, 0.01, 0.36, 0.50),
        (-0.40, -0.34, 0.30, 1.00, 0.35),
    ] {
        let w = spline_closed(&[
            (x0, y0 + bob), (x1, y0 + 0.04 + bob), (x1 - 0.01, y1 + bob), ((x0 + x1) / 2.0, y1 - 0.05 + bob),
        ]);
        pen.fill(&w, with_a(t.hair_dp, 0.55));
        let mut edge = Path::new();
        edge.move_to(x0 + 0.004, y0 + 0.03 + bob);
        edge.cubic_to(x0 + 0.02, (y0 + y1) / 2.0 + bob, x1 - 0.03, (y0 + y1) / 2.0 + bob, x1 - 0.006, y1 - 0.02 + bob);
        pen.line(&edge, k, with_a([0.80, 0.86, 1.0, 1.0], 0.30));
    }
    // the crown of the head catches the light when the hair is wet: one short specular, not a band
    let mut crown = Path::new();
    crown.move_to(-0.22, 0.045 + bob);
    crown.cubic_to(-0.08, -0.012 + bob, 0.06, -0.016 + bob, 0.20, 0.030 + bob);
    pen.line(&crown, 0.7, with_a([0.90, 0.94, 1.0, 1.0], 0.30));
    // a couple of drops hanging off the ends of the side locks, so the water has somewhere to be
    for side in [-1.0f32, 1.0] {
        let s = side + sway * 0.02;
        let x = s * 0.335;
        pen.fill(&Path::circle(x, 1.075, 0.012), with_a([0.88, 0.94, 1.0, 1.0], 0.55));
        pen.fill(&Path::circle(x, 1.075, 0.005), with_a([1.0, 1.0, 1.0, 1.0], 0.8));
    }
}

// ---------------------------------------------------------------- the figure
/// The standing figure, back to front. `pose` moves the legs and the arms; `m` is what the rig does
/// on its own, so no frame of a shot is a still drawing.
pub fn figure(c: &mut Canvas, rig: &Rig, f: &Expr, m: &Motion, pose: &str) -> CharDraw {
    let t = tones(rig);
    let base = c.xf();
    c.transform(crate::kit_issen::lean());
    let mut pen = Pen { c, rig, t, parts: Vec::new(), sil: Path::new() };
    // breath lifts the chest by about a centimetre of a head and bobs the head with it; the head's
    // sway is kept inside the gate's 0.02-head anchor tolerance on purpose
    let bob = -0.010 * m.breath;
    let head_dx = (m.tilt * 0.25).clamp(-0.014, 0.014);
    hair_back(&mut pen, bob, m.sway);
    legs(&mut pen, pose);
    coat(&mut pen, bob, m.sway);
    front(&mut pen, bob);
    arms(&mut pen, bob, pose);
    head(&mut pen, bob, head_dx);
    face(&mut pen, f, m, bob, head_dx);
    hair_front(&mut pen, bob, head_dx);
    if std::env::var("CUTE3D_2D_RAIN_OLD").is_err() { wet(&mut pen, bob, m.sway); }
    scarf(&mut pen, bob);
    hands(&mut pen, pose);
    pen.c.set_xf(base);
    let sil = pen.sil.transformed(crate::kit_issen::lean());
    let parts = pen.parts;
    CharDraw {
        silhouette: sil,
        parts,
        head_box: (-0.40, -0.06 + bob, 0.40, 1.02 + bob),
        face_box: (-0.31, 0.42 + bob, 0.31, 1.00 + bob),
        foot_y: 7.20,
        hair_box: (-0.58, -0.16 + bob, 0.58, 1.56),
    }
}
