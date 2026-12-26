//! ART 2D, the character from the sheet: a lean young man in an oversized hoodie, cargo joggers and
//! white sneakers, short messy black hair.
//!
//! Built against the character sheet directly - the four full-body views give the proportions and the
//! costume, the eight expression portraits give the face. Everything the first character's art
//! established is kept, because it is the engine's and not the character's: the line hierarchy (a
//! heavy contour, thin interior marks, a tinted line colour), the two-step cel with a penumbra, the
//! parts-on-anchors rig, and the automatic breath, blink and visemes.
//!
//! What is different is the person: a bigger head on a leaner body (6.2 heads against 7.2), broader
//! shoulders because the hoodie is oversized, longer legs, a smaller and sharper eye, and clothes that
//! are streetwear rather than a coat.

use crate::canvas::{Canvas, Paint, Path, Rgba};
use super::{
    spline_closed, ellipse, poly, merge, mixc, mul, with_a, hashf,
    CharDraw, Expr, Motion, PartRec, Rig,
};
use super::art2d_expr::{self, MouthShape};

#[derive(Clone)]
struct T { skin_lt: Rgba, skin_dp: Rgba, hair_mid: Rgba, hair_dp: Rgba, cloth_dp: Rgba, shoe: Rgba, shoe_dk: Rgba, sole: Rgba, metal: Rgba, metal_dk: Rgba, white: Rgba }

fn tones(rig: &Rig) -> T {
    let p = &rig.pal;
    let w = [1.0, 0.99, 0.97, 1.0];
    T {
        skin_lt: mixc(p.skin, w, 0.28),
        skin_dp: mixc(p.skin_shade, p.skin_deep, 0.45),
        hair_mid: mixc(p.hair, p.hair_light, 0.40),
        hair_dp: mul(p.hair_shade, 0.85),
        cloth_dp: mul(p.coat_shade, 0.80),
        shoe: [0.93, 0.93, 0.91, 1.0],
        shoe_dk: [0.62, 0.63, 0.64, 1.0],
        sole: [0.80, 0.80, 0.78, 1.0],
        metal: [0.80, 0.82, 0.87, 1.0],
        metal_dk: [0.44, 0.46, 0.52, 1.0],
        white: [0.99, 0.99, 0.98, 1.0],
    }
}

struct Pen<'a> { c: &'a mut Canvas, rig: &'a Rig, t: T, parts: Vec<PartRec>, sil: Path }

impl<'a> Pen<'a> {
    fn bent(&self, p: &Path) -> Path { crate::kit_issen::warp(p, self.rig.outfit == "hoodie").unwrap_or_else(|| p.clone()) }
    fn t(&self) -> T { self.t.clone() }
    fn fill(&mut self, p: &Path, col: Rgba) { let p = &self.bent(p); self.c.fill(p, &Paint::solid(col)); }
    fn fillp(&mut self, p: &Path, paint: &Paint) { let p = &self.bent(p); self.c.fill(p, paint); }
    fn grad(&mut self, p: &Path, a: (f32, f32), b: (f32, f32), stops: Vec<Rgba>) { let p = &self.bent(p); self.c.fill(p, &Paint::linear(a, b, stops)); }
    fn line(&mut self, p: &Path, k: f32, col: Rgba) { let p = &self.bent(p); self.c.stroke(p, self.rig.lw(k), &Paint::solid(col)); }
    fn rec(&mut self, name: &str, dx: f32, dy: f32) {
        let a = self.rig.a(name);
        self.parts.push(PartRec { name: name.to_string(), anchor: a, drawn: (a.0 + dx, a.1 + dy) });
    }
}

fn cel(pen: &mut Pen, pts: &[(f32, f32)], col: Rgba, a: f32) {
    pen.fill(&spline_closed(pts), with_a(col, a * 0.45));
    pen.fill(&spline_closed(pts), with_a(col, a));
}

// ---------------------------------------------------------------- legs and shoes
fn leg_of(pose: &str, side: f32) -> (f32, f32, f32) {
    match pose {
        "walk1" => if side > 0.0 { (0.15, 0.05, 0.0) } else { (-0.13, -0.04, 0.04) },
        "walk2" => if side > 0.0 { (0.13, 0.04, 0.04) } else { (-0.15, -0.05, 0.0) },
        _ => (0.0, 0.0, 0.0),
    }
}

/// Cargo joggers: baggy through the thigh and calf, gathered into a cuff at the ankle, with a cargo
/// pocket on the outside of each thigh. The gather at the ankle is what makes them joggers.
fn legs(pen: &mut Pen, pose: &str) {
    let (pal, t) = (pen.rig.pal.clone(), pen.t());
    for side in [-1.0f32, 1.0] {
        crate::kit_issen::begin(side, false);
        let (adx, kdx, lift) = leg_of(pose, side);
        let cx = side * 0.258;
        let ankle = (cx + adx, 6.42 - lift);
        let knee = (cx + kdx, 5.30);
        let hip = (cx, 3.46);
        // baggy at the thigh, still wide at the knee, then drawn in hard to the ankle: a straight
        // tube is what a leg looks like when nobody has drawn the gather
        let leg = spline_closed(&[
            (hip.0 - 0.240, hip.1), (hip.0 - 0.252, 4.30), (knee.0 - 0.246, knee.1),
            (ankle.0 - 0.196, ankle.1 - 0.30), (ankle.0 - 0.132, ankle.1),
            (ankle.0 + 0.132, ankle.1), (ankle.0 + 0.200, ankle.1 - 0.30),
            (knee.0 + 0.248, knee.1), (hip.0 + 0.252, 4.30), (hip.0 + 0.240, hip.1),
        ]);
        pen.grad(&leg, (0.0, hip.1), (0.0, ankle.1), vec![pal.coat, mul(pal.coat, 0.86)]);
        // the shade down the inside of the leg, and the light down the outside
        cel(pen, &[
            (hip.0 - side * 0.06, hip.1 + 0.05), (knee.0 - side * 0.05, knee.1), (ankle.0 - side * 0.04, ankle.1 - 0.24),
            (ankle.0 - side * 0.17, ankle.1 - 0.24), (knee.0 - side * 0.18, knee.1), (hip.0 - side * 0.17, hip.1 + 0.05),
        ], pal.coat_shade, 0.55);
        pen.line(&leg, 1.15, pal.line);
        let bent = pen.bent(&leg); merge(&mut pen.sil, &bent);
        // knee creases, two short breaks where the cloth bunches
        for k in 0..2 {
            let mut cr = Path::new();
            let y = knee.1 - 0.10 + k as f32 * 0.14;
            cr.move_to(knee.0 - 0.15, y);
            cr.cubic_to(knee.0 - 0.04, y + 0.05, knee.0 + 0.06, y + 0.05, knee.0 + 0.16, y - 0.01);
            pen.line(&cr, 0.5, with_a(t.cloth_dp, 0.85));
        }
        // the cargo pocket: a flap and a body, on the outside of the thigh
        let px = cx + side * 0.150;
        let pk = spline_closed(&[
            (px - 0.112, 4.04), (px + 0.112, 4.04), (px + 0.118, 4.66), (px - 0.118, 4.66),
        ]);
        pen.fill(&pk, mixc(pal.coat, pal.coat_shade, 0.35));
        pen.line(&pk, 0.7, with_a(t.cloth_dp, 0.95));
        pen.fillp(&Path::rect(px - 0.118, 3.98, 0.236, 0.100), &Paint::solid(mixc(pal.coat_light, pal.coat, 0.55)));
        pen.line(&Path::rect(px - 0.118, 3.98, 0.236, 0.100), 0.55, with_a(t.cloth_dp, 0.95));
        // the cuff: a gathered band, tighter than the leg above it
        let cuff = spline_closed(&[
            (ankle.0 - 0.146, ankle.1 - 0.06), (ankle.0 + 0.146, ankle.1 - 0.06),
            (ankle.0 + 0.122, ankle.1 + 0.10), (ankle.0 - 0.122, ankle.1 + 0.10),
        ]);
        pen.fill(&cuff, mul(pal.coat_shade, 0.9));
        pen.line(&cuff, 0.7, pal.line);
        // the shoe: white, chunky, with a thick sole, a toe cap, a lace panel and a heel tab
        let sy = 6.85 - lift;
        let shoe = spline_closed(&[
            (ankle.0 - 0.150, ankle.1 + 0.06), (ankle.0 + 0.140, ankle.1 + 0.06),
            (ankle.0 + 0.230, sy - 0.10), (ankle.0 + 0.220, sy), (ankle.0 - 0.170, sy),
            (ankle.0 - 0.190, sy - 0.10),
        ]);
        pen.grad(&shoe, (0.0, ankle.1), (0.0, sy), vec![mixc(t.shoe, [1.0, 1.0, 1.0, 1.0], 0.55), mixc(t.shoe, [1.0, 1.0, 1.0, 1.0], 0.15)]);
        pen.line(&shoe, 0.95, pal.line);
        let bent = pen.bent(&shoe); merge(&mut pen.sil, &bent);
        let sole = spline_closed(&[
            (ankle.0 - 0.180, sy - 0.075), (ankle.0 + 0.225, sy - 0.075),
            (ankle.0 + 0.232, sy + 0.02), (ankle.0 - 0.188, sy + 0.02),
        ]);
        pen.fill(&sole, mixc(t.sole, [0.16, 0.16, 0.19, 1.0], 0.45));
        // the sole's contour has to hold at 1:1: a sub-pixel ink line leaves the white edge of the
        // shoe sitting straight on the ground, which the halo gate reads - correctly - as a matted edge
        pen.line(&sole, 1.2, pal.line);
        // the toe cap, the lace panel and the swoosh of a sole edge
        let mut cap = Path::new();
        cap.move_to(ankle.0 + 0.030, sy - 0.075);
        cap.cubic_to(ankle.0 + 0.120, sy - 0.10, ankle.0 + 0.180, sy - 0.10, ankle.0 + 0.220, sy - 0.075);
        pen.line(&cap, 0.55, with_a(t.metal_dk, 0.75));
        for k in 0..3 {
            let mut lace = Path::new();
            let y = ankle.1 + 0.14 + k as f32 * 0.055;
            lace.move_to(ankle.0 - 0.040, y);
            lace.line_to(ankle.0 + 0.060, y - 0.012);
            pen.line(&lace, 0.5, with_a(t.metal_dk, 0.55));
        }
        pen.fillp(&Path::rect(ankle.0 - 0.150, sy - 0.06, 0.052, 0.06), &Paint::solid(with_a(t.metal_dk, 0.35)));
        crate::kit_issen::end();
    }
    // the centre seam and the fly, so the two legs read as two legs and not one mass
    let mut seam = Path::new();
    seam.move_to(0.0, 3.48);
    seam.line_to(0.0, 4.44);
    pen.line(&seam, 0.5, with_a(t.cloth_dp, 0.9));
    let mut fly = Path::new();
    fly.move_to(0.0, 3.50);
    fly.cubic_to(0.05, 3.66, 0.05, 3.86, 0.0, 4.02);
    pen.line(&fly, 0.45, with_a(t.cloth_dp, 0.75));
    pen.rec("ankle", 0.0, -0.02);
    pen.rec("foot", 0.0, 0.0);
}

// ---------------------------------------------------------------- the hoodie
/// The hoodie: oversized, open at the front, with the hood down as a roll behind the neck, a ribbed
/// hem and cuffs, a kangaroo pocket and two drawstrings. The white tee shows through the opening.
fn hoodie(pen: &mut Pen, bob: f32) {
    let (pal, t) = (pen.rig.pal.clone(), pen.t());
    // The sheet's hoodie hangs loose but it follows the body: the shoulder is 2.1 head widths, the
    // waist 1.5, and it stops at the belt. One wide rectangle from armpit to hem is what made the
    // first full body read as a box.
    let body = spline_closed(&[
        (0.00, 1.26 + bob), (0.40, 1.28 + bob), (0.66, 1.38 + bob), (0.74, 1.62 + bob),
        (0.72, 2.10 + bob), (0.66, 2.60), (0.60, 3.00), (0.62, 3.30), (0.24, 3.36),
        (-0.24, 3.36), (-0.62, 3.30), (-0.60, 3.00), (-0.66, 2.60), (-0.72, 2.10 + bob),
        (-0.74, 1.62 + bob), (-0.66, 1.38 + bob), (-0.40, 1.28 + bob),
    ]);
    pen.grad(&body, (0.0, 1.26 + bob), (0.0, 3.36), vec![pal.coat_light, pal.coat, mul(pal.coat, 0.82)]);
    cel(pen, &[
        (0.26, 1.34 + bob), (0.58, 1.46 + bob), (0.66, 2.10 + bob), (0.60, 2.70),
        (0.56, 3.06), (0.58, 3.26), (0.34, 3.30), (0.36, 3.00), (0.40, 2.30 + bob), (0.40, 1.56 + bob),
    ], pal.coat_shade, 0.70);
    pen.line(&body, 1.25, pal.line);
    merge(&mut pen.sil, &body);
    // the tee, tucked into the pants: a broad white panel in the hoodie's opening, not a stripe
    let tee = spline_closed(&[
        (0.00, 1.24 + bob), (0.215, 1.32 + bob), (0.222, 2.10 + bob), (0.208, 2.80), (0.190, 3.34),
        (0.00, 3.40), (-0.190, 3.34), (-0.208, 2.80), (-0.222, 2.10 + bob), (-0.215, 1.32 + bob),
    ]);
    pen.grad(&tee, (0.0, 1.24), (0.0, 3.40), vec![pal.shirt, mixc(pal.shirt, pal.shirt_shade, 0.20)]);
    pen.line(&tee, 0.7, with_a(pal.line_soft, 0.85));
    // the tee's collar: a band round the throat
    let collar = spline_closed(&[
        (-0.13, 1.22 + bob), (-0.06, 1.30 + bob), (0.06, 1.30 + bob), (0.13, 1.22 + bob),
        (0.06, 1.17 + bob), (-0.06, 1.17 + bob),
    ]);
    pen.fill(&collar, mixc(pal.shirt, pal.shirt_shade, 0.30));
    pen.line(&collar, 0.55, with_a(pal.line_soft, 0.8));
    // the belt: the pants' waistband under the tee, with a metal buckle in the opening
    let belt = spline_closed(&[
        (-0.50, 3.30), (0.50, 3.30), (0.50, 3.46), (-0.50, 3.46),
    ]);
    pen.fill(&belt, mul(pal.coat_shade, 0.8));
    pen.line(&belt, 0.7, pal.line);
    pen.fillp(&Path::rect(-0.075, 3.29, 0.150, 0.180), &Paint::solid(mixc(t.metal, [0.30, 0.30, 0.34, 1.0], 0.25)));
    pen.line(&Path::rect(-0.075, 3.29, 0.150, 0.180), 0.8, pal.line);
    pen.line(&Path::rect(-0.045, 3.31, 0.090, 0.140), 0.5, with_a(t.metal_dk, 0.9));
    // the tee's folds: a main one down the middle, two that start below the chest, and the gather
    // where it is tucked
    let mut tf = Path::new();
    tf.move_to(-0.03, 1.60 + bob);
    tf.cubic_to(-0.05, 2.10, -0.02, 2.70, -0.04, 3.30);
    pen.line(&tf, 0.45, with_a(pal.shirt_shade, 0.9));
    for (x0, x1, y0, y1, k) in [(-0.145f32, -0.110f32, 2.15f32, 3.26f32, 0.40f32), (0.120, 0.085, 2.32, 3.22, 0.36)] {
        let mut f = Path::new();
        f.move_to(x0, y0 + bob);
        f.cubic_to(x0 + 0.012, (y0 + y1) * 0.5, x1 - 0.010, y1 - 0.30, x1, y1);
        pen.line(&f, k, with_a(pal.shirt_shade, 0.8));
    }
    pen.fill(&spline_closed(&[
        (-0.18, 2.98), (0.00, 3.02), (0.18, 2.98), (0.145, 3.34), (0.00, 3.40), (-0.145, 3.34),
    ]), with_a(pal.shirt_shade, 0.16));
    // the hoodie's front edges: two panels, each with its zip tape, standing proud of the tee
    for s2 in [-1.0f32, 1.0] {
        let panel = spline_closed(&[
            (s2 * 0.215, 1.26 + bob), (s2 * 0.44, 1.32 + bob), (s2 * 0.40, 2.10 + bob),
            (s2 * 0.34, 2.80), (s2 * 0.32, 3.34), (s2 * 0.175, 3.36), (s2 * 0.195, 2.80),
            (s2 * 0.210, 2.10 + bob), (s2 * 0.165, 1.34 + bob),
        ]);
        pen.fill(&panel, with_a(mul(pal.coat, 1.06), 0.55));
        pen.line(&panel, 0.6, with_a(t.cloth_dp, 0.85));
        let mut zip = Path::new();
        zip.move_to(s2 * 0.222, 1.34 + bob);
        zip.cubic_to(s2 * 0.215, 2.10 + bob, s2 * 0.200, 2.80, s2 * 0.180, 3.34);
        pen.line(&zip, 0.75, with_a(t.cloth_dp, 0.95));
        let mut edge = Path::new();
        edge.move_to(s2 * 0.252, 1.34 + bob);
        edge.cubic_to(s2 * 0.245, 2.10 + bob, s2 * 0.230, 2.80, s2 * 0.210, 3.34);
        pen.line(&edge, 0.45, with_a([0.55, 0.55, 0.62, 1.0], 0.5));
    }
    // the ribbed hem, gathered at the waistband
    let hem = Path::rect(-0.62, 3.22, 1.24, 0.13);
    pen.fill(&hem, mul(pal.coat_shade, 0.85));
    pen.line(&hem, 0.8, pal.line);
    for k in 0..9 {
        let mut r = Path::new();
        let x = -0.56 + k as f32 * 0.140;
        r.move_to(x, 3.24);
        r.line_to(x, 3.34);
        pen.line(&r, 0.35, with_a(t.cloth_dp, 0.7));
    }
    // the hood, down: a mass behind the shoulders, its lining along the inside edge, one crease
    let hood_back = spline_closed(&[
        (-0.58, 1.42 + bob), (-0.44, 1.24 + bob), (-0.22, 1.19 + bob), (0.00, 1.17 + bob), (0.22, 1.19 + bob),
        (0.46, 1.24 + bob), (0.60, 1.44 + bob), (0.56, 1.76 + bob), (0.30, 1.68 + bob), (0.00, 1.64 + bob),
        (-0.28, 1.68 + bob), (-0.54, 1.76 + bob),
    ]);
    pen.grad(&hood_back, (0.0, 1.04), (0.0, 1.68), vec![pal.coat_light, pal.coat, mul(pal.coat, 0.78)]);
    pen.line(&hood_back, 1.15, pal.line);
    merge(&mut pen.sil, &hood_back);
    let lining = spline_closed(&[
        (-0.40, 1.28 + bob), (-0.19, 1.23 + bob), (0.00, 1.22 + bob), (0.21, 1.23 + bob), (0.42, 1.28 + bob),
        (0.36, 1.40 + bob), (0.00, 1.34 + bob), (-0.34, 1.40 + bob),
    ]);
    pen.fill(&lining, mixc(pal.coat_light, pal.coat_shade, 0.35));
    pen.line(&lining, 0.5, with_a(pal.line_soft, 0.7));
    let mut hf = Path::new();
    hf.move_to(0.06, 1.10 + bob);
    hf.cubic_to(0.10, 1.28 + bob, 0.14, 1.46 + bob, 0.16, 1.64 + bob);
    pen.line(&hf, 0.7, with_a(t.cloth_dp, 0.8));
    // the drawstrings: two cords from the hood's throat, ending in aglets
    for s2 in [-1.0f32, 1.0] {
        let mut d = Path::new();
        d.move_to(s2 * 0.16, 1.32 + bob);
        d.cubic_to(s2 * 0.20, 1.58 + bob, s2 * 0.18, 1.88 + bob, s2 * 0.16, 2.06 + bob);
        pen.line(&d, 0.55, with_a(pal.shirt_shade, 0.95));
        pen.fillp(&Path::rect(s2 * 0.16 - 0.012, 2.06 + bob, 0.024, 0.055), &Paint::solid(t.metal));
    }
    // (no kangaroo pocket drawn across the front: with the hoodie open it sat on top of the tee,
    // which read as a dark band across a white shirt)
    // the small star mark on the chest, from the sheet
    let mut star = Path::new();
    for k in 0..10 {
        let a = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::PI / 5.0;
        let r = if k % 2 == 0 { 0.048 } else { 0.019 };
        let (x, y) = (0.45 + a.cos() * r, 1.78 + a.sin() * r);
        if k == 0 { star.move_to(x, y); } else { star.line_to(x, y); }
    }
    star.close();
    pen.line(&star, 0.45, with_a(pal.coat_light, 0.9));
    // the necklace: a chain from the throat to a small cross on the tee
    let mut ch = Path::new();
    ch.move_to(-0.095, 1.26 + bob);
    ch.cubic_to(-0.06, 1.48 + bob, 0.06, 1.48 + bob, 0.095, 1.26 + bob);
    pen.line(&ch, 0.45, with_a(t.metal, 0.9));
    let mut ch2 = Path::new();
    ch2.move_to(-0.052, 1.42 + bob);
    ch2.cubic_to(-0.028, 1.56 + bob, 0.028, 1.56 + bob, 0.052, 1.42 + bob);
    pen.line(&ch2, 0.4, with_a(t.metal, 0.7));
    pen.fillp(&Path::rect(-0.012, 1.55 + bob, 0.024, 0.135), &Paint::solid(t.metal));
    pen.fillp(&Path::rect(-0.042, 1.585 + bob, 0.084, 0.024), &Paint::solid(t.metal));
    pen.line(&Path::rect(-0.012, 1.55 + bob, 0.024, 0.135), 0.35, with_a(t.metal_dk, 0.85));
}

/// Arms: the hoodie's sleeves are wide and gathered at a ribbed cuff, and the hands hang out of them.
fn arms(pen: &mut Pen, bob: f32, pose: &str) {
    let (pal, t) = (pen.rig.pal.clone(), pen.t());
    for side in [-1.0f32, 1.0] {
        crate::kit_issen::begin(side, true);
        let s = side;
        let swing = match pose { "walk1" | "walk2" => 0.03, _ => 0.0 } * s;
        let wrist = (s * (0.86 + swing), 4.02);
        let sleeve = spline_closed(&[
            (s * 0.52, 1.32 + bob), (s * 0.72, 1.48 + bob), (s * 0.80, 1.90 + bob), (s * 0.82, 2.60 + bob),
            (s * 0.80, 3.40), (s * (0.79 + swing), 3.90), (wrist.0 - s * 0.10, wrist.1 + 0.02),
            (s * (0.71 + swing), 3.88), (s * 0.68, 3.30), (s * 0.67, 2.40 + bob), (s * 0.58, 1.56 + bob),
        ]);
        pen.grad(&sleeve, (s * 0.54, 1.40), (s * 0.79, 3.90), vec![pal.coat, mul(pal.coat, 0.84)]);
        cel(pen, &[
            (s * 0.64, 1.56 + bob), (s * 0.71, 1.90 + bob), (s * 0.73, 2.60 + bob), (s * 0.73, 3.30),
            (s * 0.75, 3.84), (s * 0.66, 3.82), (s * 0.64, 3.30), (s * 0.64, 2.40 + bob),
        ], pal.coat_shade, 0.75);
        // elbow crease
        let mut w = Path::new();
        w.move_to(s * 0.62, 2.72);
        w.cubic_to(s * 0.68, 2.66, s * 0.74, 2.68, s * 0.79, 2.74);
        pen.line(&w, 0.5, with_a(t.cloth_dp, 0.8));
        pen.line(&sleeve, 1.15, pal.line);
        let bent = pen.bent(&sleeve); merge(&mut pen.sil, &bent);
        // the seam: a shoulder line from the neck to the armhole, then a lit edge down the sleeve's
        // inner side. Without them the sleeve and the body are the same near-black and read as one slab.
        let mut sh = Path::new();
        sh.move_to(s * 0.30, 1.30 + bob);
        sh.cubic_to(s * 0.46, 1.34 + bob, s * 0.60, 1.42 + bob, s * 0.70, 1.56 + bob);
        pen.line(&sh, 0.55, with_a(t.cloth_dp, 0.85));
        let mut lit = Path::new();
        lit.move_to(s * 0.58, 1.56 + bob);
        lit.cubic_to(s * 0.66, 2.10 + bob, s * 0.67, 2.80, s * 0.68, 3.34);
        lit.cubic_to(s * 0.69, 3.66, s * 0.70, 3.82, s * 0.71, 3.90);
        pen.line(&lit, 0.5, with_a(pal.coat_light, 0.55));
        // The hand, built the way a hand is: the palm is one form, each finger is its own form
        // lying over the one behind it, and the thumb lies over the palm. A single outline with
        // slots cut into it reads as a comb no matter how the slots are shaped - the fingers have
        // to be in front of each other. Measured off the sheet: wrist to fingertip 0.44 of a head,
        // 0.19 wide at the knuckles, middle finger longest, pinky shortest, every tip rounded and
        // curled back toward the palm. Every form merges into the silhouette for the halo gate, and
        // all of them are wound the same way: the silhouette fills NonZero, so a form wound against
        // the others cancels their overlap and the halo behind shows through as a light block.
        let knuckle = 4.186f32;
        for (cx, w, len, curl) in [
            (0.837f32, 0.018f32, 0.112f32, -0.010f32),
            (0.816f32, 0.021f32, 0.162f32, -0.011f32),
            (0.783f32, 0.021f32, 0.190f32, -0.010f32),
            (0.750f32, 0.021f32, 0.166f32, -0.008f32),
        ] {
            let ty = knuckle + len;
            let cy = ty - w * 0.86;
            let tip = cx + curl;
            let mut fg = Path::new();
            fg.move_to(s * (cx - w), knuckle - 0.045);
            fg.cubic_to(s * (cx - w * 0.98), knuckle + len * 0.45, s * (cx - w * 0.92 + curl * 0.4), cy - 0.020,
                        s * (tip - w * 0.88), cy - 0.006);
            fg.cubic_to(s * (tip - w * 0.70), cy + w * 0.62, s * (tip + w * 0.70), cy + w * 0.62,
                        s * (tip + w * 0.88), cy - 0.004);
            fg.cubic_to(s * (cx + w * 0.94 + curl * 0.4), cy - 0.022, s * (cx + w * 0.99), knuckle + len * 0.45,
                        s * (cx + w), knuckle - 0.045);
            fg.close();
            pen.fill(&fg, mixc(pal.skin, pal.skin_shade, 0.12));
            pen.line(&fg, 0.62, mixc(pal.line, t.skin_dp, 0.24));
            let bent = pen.bent(&fg); merge(&mut pen.sil, &bent);
            // the joint creases, at a different height on each finger, and the nail behind the tip
            for (fy, a) in [(0.46f32, 0.34f32), (0.76, 0.22)] {
                let jy = knuckle + len * fy;
                let jx = cx + curl * fy;
                let mut jn = Path::new();
                jn.move_to(s * (jx - w * 0.62), jy + 0.003);
                jn.cubic_to(s * (jx - w * 0.16), jy - 0.004, s * (jx + w * 0.20), jy - 0.004,
                            s * (jx + w * 0.58), jy + 0.002);
                pen.line(&jn, 0.26, with_a(t.skin_dp, a));
            }
            let mut nl = Path::new();
            nl.move_to(s * (tip - w * 0.30), cy + w * 0.10);
            nl.cubic_to(s * (tip - w * 0.06), cy - w * 0.16, s * (tip + w * 0.40), cy - w * 0.10,
                        s * (tip + w * 0.52), cy + w * 0.16);
            pen.line(&nl, 0.30, with_a(pal.skin, 0.20));
        }
        // the palm, from explicit cubic segments: a closed spline through the corner points bulged
        // past them and its fill ran half way down the fingers. It is filled over the fingers' tops
        // so their upper edges disappear, and it is walked the same way round as the fingers.
        let mut palm = Path::new();
        palm.move_to(s * 0.726, 4.196);
        palm.cubic_to(s * 0.778, 4.194, s * 0.836, 4.190, s * 0.858, 4.168);
        palm.cubic_to(s * 0.856, 4.112, s * 0.838, 4.056, s * 0.812, 4.030);
        palm.cubic_to(s * 0.800, 4.018, s * 0.760, 4.012, s * 0.704, 4.020);
        palm.cubic_to(s * 0.692, 4.020, s * 0.688, 4.026, s * 0.690, 4.034);
        palm.cubic_to(s * 0.702, 4.092, s * 0.716, 4.150, s * 0.726, 4.196);
        palm.close();
        pen.fill(&palm, mixc(pal.skin, pal.skin_shade, 0.12));
        let bent = pen.bent(&palm); merge(&mut pen.sil, &bent);
        // its outline: both sides and the wrist, and the knuckle line only as far as the pinky's
        // outer edge, so the palm never steps in against the pinky at the top of its right side
        let mut po = Path::new();
        po.move_to(s * 0.726, 4.196);
        po.cubic_to(s * 0.716, 4.150, s * 0.702, 4.092, s * 0.690, 4.020);
        po.cubic_to(s * 0.688, 4.026, s * 0.692, 4.020, s * 0.704, 4.020);
        po.cubic_to(s * 0.760, 4.012, s * 0.800, 4.018, s * 0.812, 4.030);
        po.cubic_to(s * 0.838, 4.056, s * 0.856, 4.112, s * 0.858, 4.170);
        pen.line(&po, 0.62, mixc(pal.line, t.skin_dp, 0.24));
        // the shade under the knuckle line: the palm turns away from the light there, and without it
        // the palm's fill and the fingers' fill meet in a band
        let mut kb = Path::new();
        kb.move_to(s * 0.728, 4.090);
        kb.cubic_to(s * 0.786, 4.140, s * 0.836, 4.150, s * 0.874, 4.150);
        kb.line_to(s * 0.874, 4.178);
        kb.line_to(s * 0.728, 4.200);
        kb.close();
        pen.fillp(&kb, &Paint::linear((0.0, 4.196), (0.0, 4.090),
            vec![with_a(t.skin_dp, 0.13), with_a(t.skin_dp, 0.0)]));
        // knuckles: a low bump where each finger leaves the palm
        for (kx, kw) in [(0.750f32, 0.042f32), (0.783, 0.044), (0.816, 0.042), (0.840, 0.034)] {
            let mut kn = Path::new();
            kn.move_to(s * (kx - kw * 0.46), 4.180);
            kn.cubic_to(s * (kx - kw * 0.20), 4.164, s * (kx + kw * 0.20), 4.164, s * (kx + kw * 0.46), 4.178);
            pen.line(&kn, 0.32, with_a(t.skin_dp, 0.30));
        }
        // the tendons from the wrist to the knuckles, faint
        for (x0, x1) in [(0.714f32, 0.736f32), (0.752, 0.774), (0.792, 0.810)] {
            let mut ten = Path::new();
            ten.move_to(s * x0, 4.058);
            ten.cubic_to(s * (x0 + 0.004), 4.090, s * x1, 4.138, s * (x1 + 0.002), 4.176);
            pen.line(&ten, 0.30, with_a(t.skin_dp, 0.09));
        }
        // the thumb: a lobe laid over the palm whose inner edge is the palm's own left edge, so the
        // two share one contour. Offset a hair outside it, the thumb floated with a dark gap between
        // it and the hand. Its tip is the lowest point of the hand; the web sits where it leaves the
        // palm, below the knuckle line.
        let mut thumb = Path::new();
        thumb.move_to(s * 0.7160, 4.150);
        thumb.cubic_to(s * 0.7100, 4.120, s * 0.7040, 4.094, s * 0.6990, 4.070);
        thumb.cubic_to(s * 0.6870, 4.076, s * 0.6780, 4.104, s * 0.6760, 4.142);
        thumb.cubic_to(s * 0.6745, 4.172, s * 0.6810, 4.196, s * 0.6920, 4.198);
        thumb.cubic_to(s * 0.7020, 4.200, s * 0.7100, 4.182, s * 0.7160, 4.150);
        thumb.close();
        pen.fill(&thumb, mixc(pal.skin, pal.skin_shade, 0.16));
        let bent = pen.bent(&thumb); merge(&mut pen.sil, &bent);
        // the thumb's outer contour only: the palm's own edge is its inner edge, and stroking that
        // too would double the palm's line
        let mut to = Path::new();
        to.move_to(s * 0.6990, 4.070);
        to.cubic_to(s * 0.6870, 4.076, s * 0.6780, 4.104, s * 0.6760, 4.142);
        to.cubic_to(s * 0.6745, 4.172, s * 0.6810, 4.196, s * 0.6920, 4.198);
        to.cubic_to(s * 0.7020, 4.200, s * 0.7100, 4.182, s * 0.7160, 4.150);
        pen.line(&to, 0.62, mixc(pal.line, t.skin_dp, 0.24));
        // the crease where the thumb folds away from the palm, and the nail at its tip
        let mut tc = Path::new();
        tc.move_to(s * 0.7160, 4.150);
        tc.cubic_to(s * 0.7110, 4.144, s * 0.7060, 4.140, s * 0.7020, 4.138);
        pen.line(&tc, 0.40, with_a(t.skin_dp, 0.26));
        let mut tn = Path::new();
        tn.move_to(s * 0.6830, 4.176);
        tn.cubic_to(s * 0.6880, 4.184, s * 0.6960, 4.186, s * 0.7010, 4.180);
        pen.line(&tn, 0.28, with_a(pal.skin, 0.20));
        // the ribbed cuff, drawn after the hand: the sleeve laps over the wrist, so the palm's wrist
        // edge is covered instead of ending on a light notch under the sleeve
        let cuff = spline_closed(&[
            (s * 0.686, 3.84), (s * 0.814, 3.88), (s * 0.804, 4.075), (s * 0.674, 4.045),
        ]);
        pen.fill(&cuff, mul(pal.coat_shade, 0.9));
        pen.line(&cuff, 0.65, pal.line);
        for k in 0..3 {
            let mut r = Path::new();
            let x = s * (0.706 + k as f32 * 0.040);
            r.move_to(x, 3.90);
            r.line_to(x, 4.02);
            pen.line(&r, 0.3, with_a(t.cloth_dp, 0.7));
        }
        crate::kit_issen::end();
    }
}

// ---------------------------------------------------------------- head, hair, face
fn head(pen: &mut Pen, bob: f32, hx: f32) {
    let (pal, t) = (pen.rig.pal.clone(), pen.t());
    let neck = spline_closed(&[
        (-0.072 + hx * 0.4, 0.975 + bob), (0.072 + hx * 0.4, 0.975 + bob), (0.080 + hx * 0.4, 1.14 + bob),
        (0.092 + hx * 0.4, 1.34 + bob), (-0.092 + hx * 0.4, 1.34 + bob), (-0.080 + hx * 0.4, 1.14 + bob),
    ]);
    pen.grad(&neck, (-0.11, 0.98), (0.11, 1.24), vec![mixc(pal.skin_shade, pal.skin_deep, 0.40), pal.skin]);
    // the shade under the jaw, fading down the throat: as a flat shape it ended on a hard V across
    // the neck, and a hard edge on skin is the first thing the eye finds in a close-up
    pen.fillp(&spline_closed(&[
        (-0.072 + hx * 0.4, 0.970 + bob), (0.072 + hx * 0.4, 0.970 + bob), (0.078 + hx * 0.4, 1.14 + bob),
        (0.00 + hx * 0.4, 1.24 + bob), (-0.078 + hx * 0.4, 1.14 + bob),
    ]), &Paint::linear((0.0, 0.968 + bob), (0.0, 1.262 + bob),
        vec![with_a(pal.skin_deep, 0.66), with_a(pal.skin_deep, 0.30), with_a(pal.skin_deep, 0.0)]));
    pen.line(&neck, 0.8, pal.line);
    pen.rec("neck", hx * 0.4, bob);

    // the skull: a young man's - a squarer jaw than the first rig, a flatter cheek
    // Measured off the sheet's front view rather than carried over from the first rig: the cheekbone is
    // the widest point, the jaw is 0.71 of the cheekbone, and the chin comes to a point rather than a
    // curve. A round face is a different art style, and it reads as "not him" before any costume does.
    let skull = spline_closed(&[
        (0.000 + hx, 0.002 + bob), (0.150 + hx, 0.014 + bob), (0.246 + hx, 0.072 + bob), (0.306 + hx, 0.180 + bob),
        (0.330 + hx, 0.300 + bob), (0.336 + hx, 0.395 + bob), (0.330 + hx, 0.480 + bob), (0.312 + hx, 0.575 + bob),
        (0.278 + hx, 0.690 + bob), (0.246 + hx, 0.800 + bob), (0.196 + hx, 0.888 + bob), (0.126 + hx, 0.950 + bob),
        (0.048 + hx, 0.986 + bob), (0.000 + hx, 0.990 + bob),
        (-0.048 + hx, 0.986 + bob), (-0.126 + hx, 0.950 + bob), (-0.196 + hx, 0.888 + bob), (-0.246 + hx, 0.800 + bob),
        (-0.278 + hx, 0.690 + bob),
        (-0.312 + hx, 0.575 + bob), (-0.330 + hx, 0.480 + bob), (-0.336 + hx, 0.395 + bob), (-0.330 + hx, 0.300 + bob),
        (-0.306 + hx, 0.180 + bob), (-0.246 + hx, 0.072 + bob), (-0.150 + hx, 0.014 + bob),
    ]);
    pen.grad(&skull, (0.0, 0.01 + bob), (0.0, 1.0 + bob), vec![pal.skin, mixc(pal.skin, pal.skin_shade, 0.42)]);
    // the cheek light is clipped to the skull: unclipped, its soft edge reached past the jaw and put
    // light pixels on the sprite's own contour, which is a matted edge, not a drawn one
    pen.c.save();
    pen.c.clip_path(&skull);
    pen.fillp(&ellipse(0.20 + hx, 0.64 + bob, 0.130, 0.180), &Paint::radial((0.20 + hx, 0.64 + bob), 0.0, 0.180, vec![with_a(t.skin_lt, 0.50), with_a(t.skin_lt, 0.0)]));
    pen.c.restore();
    // The face is not one tone. Three washes, all clipped to the skull so not one of them reaches the
    // sprite's contour: the cheek plane and the temple on the side away from the sky (the light in the
    // close-up is behind and above him), the shade the jaw throws over itself, and the shade beside
    // the nose ridge that gives a drawn face a middle instead of a flat panel.
    pen.c.save();
    pen.c.clip_path(&skull);
    pen.fillp(&ellipse(-0.150 + hx, 0.640 + bob, 0.152, 0.200),
              &Paint::radial((-0.150 + hx, 0.640 + bob), 0.0, 0.200,
                             vec![with_a(pal.skin_shade, 0.26), with_a(pal.skin_shade, 0.10), with_a(pal.skin_shade, 0.0)]));
    pen.fillp(&ellipse(-0.196 + hx, 0.430 + bob, 0.120, 0.104),
              &Paint::radial((-0.196 + hx, 0.430 + bob), 0.0, 0.104,
                             vec![with_a(pal.skin_shade, 0.22), with_a(pal.skin_shade, 0.0)]));
    pen.fillp(&ellipse(0.004 + hx, 0.918 + bob, 0.208, 0.090),
              &Paint::radial((0.004 + hx, 0.918 + bob), 0.0, 0.090,
                             vec![with_a(pal.skin_deep, 0.26), with_a(pal.skin_deep, 0.0)]));
    pen.fillp(&ellipse(-0.036 + hx, 0.706 + bob, 0.030, 0.062),
              &Paint::radial((-0.036 + hx, 0.706 + bob), 0.0, 0.062,
                             vec![with_a(pal.skin_shade, 0.20), with_a(pal.skin_shade, 0.0)]));
    pen.c.restore();
    // the jaw's own shade, up under the cheekbone
    cel(pen, &[
        (0.18 + hx, 0.470 + bob), (0.352 + hx, 0.455 + bob), (0.356 + hx, 0.545 + bob), (0.320 + hx, 0.640 + bob),
        (0.262 + hx, 0.720 + bob), (0.200 + hx, 0.680 + bob), (0.186 + hx, 0.580 + bob),
    ], pal.skin_shade, 0.38);
    // the ear sits under the hair, as on the sheet: an ear outside the hair's silhouette leaves a light
    // skin edge straight on the background, which reads as a matted edge at 1:1
    let ear = spline_closed(&[(0.298 + hx, 0.582 + bob), (0.322 + hx, 0.590 + bob), (0.324 + hx, 0.650 + bob), (0.310 + hx, 0.698 + bob), (0.296 + hx, 0.664 + bob)]);
    pen.fill(&ear, mixc(pal.skin, pal.skin_shade, 0.30));
    pen.line(&ear, 0.7, pal.line_soft);
    pen.line(&skull, 1.2, pal.line);
    merge(&mut pen.sil, &skull);
    pen.rec("chin", hx, bob);
}

/// Short messy black hair: a mass with a pointed fringe over the forehead, spiky tufts at the crown,
/// and sides that stop above the jaw. The sheet's hair is drawn as clumps with points, so the shape is
/// the whole read - there is no length to carry it.
fn hair_back(pen: &mut Pen, bob: f32, hx: f32, sway: f32) {
    let (pal, t) = (pen.rig.pal.clone(), pen.t());
    let _s = sway * 0.012;
    // The sheet's hair is a mass that falls over and past the ears, not a cut that stops at them: wider
    // than the skull at the temples, longest at the sides, irregular at every edge.
    // straight segments, not a spline: the sheet's outline is broken by small wisps all the way
    // round, and a spline rounds every one of them away. The amplitude stays small - 0.010 to 0.018
    // of a head - so the edge reads as strands rather than as a saw.
    let mass = poly(&[
        (0.000 + hx, -0.142 + bob), (0.064 + hx, -0.130 + bob), (0.118 + hx, -0.144 + bob),
        (0.180 + hx, -0.128 + bob), (0.236 + hx, -0.136 + bob), (0.290 + hx, -0.100 + bob),
        (0.338 + hx, -0.050 + bob), (0.384 + hx, 0.014 + bob), (0.406 + hx, 0.080 + bob),
        (0.422 + hx, 0.144 + bob), (0.420 + hx, 0.212 + bob), (0.432 + hx, 0.286 + bob),
        (0.426 + hx, 0.372 + bob), (0.432 + hx, 0.470 + bob), (0.420 + hx, 0.556 + bob),
        (0.396 + hx, 0.612 + bob), (0.372 + hx, 0.642 + bob),
        (0.352 + hx, 0.628 + bob), (0.320 + hx, 0.598 + bob), (0.306 + hx, 0.520 + bob),
        (0.298 + hx, 0.452 + bob), (0.276 + hx, 0.376 + bob), (0.240 + hx, 0.300 + bob),
        (0.196 + hx, 0.248 + bob), (0.140 + hx, 0.222 + bob), (0.070 + hx, 0.210 + bob),
        (0.000 + hx, 0.206 + bob),
        (-0.070 + hx, 0.210 + bob), (-0.140 + hx, 0.222 + bob), (-0.196 + hx, 0.248 + bob),
        (-0.240 + hx, 0.300 + bob), (-0.276 + hx, 0.376 + bob), (-0.298 + hx, 0.452 + bob),
        (-0.306 + hx, 0.520 + bob), (-0.320 + hx, 0.598 + bob), (-0.352 + hx, 0.628 + bob),
        (-0.372 + hx, 0.642 + bob), (-0.396 + hx, 0.612 + bob), (-0.420 + hx, 0.556 + bob),
        (-0.432 + hx, 0.470 + bob), (-0.426 + hx, 0.372 + bob), (-0.432 + hx, 0.286 + bob),
        (-0.420 + hx, 0.212 + bob), (-0.422 + hx, 0.144 + bob), (-0.406 + hx, 0.080 + bob),
        (-0.384 + hx, 0.014 + bob), (-0.338 + hx, -0.050 + bob), (-0.290 + hx, -0.100 + bob),
        (-0.236 + hx, -0.136 + bob), (-0.180 + hx, -0.128 + bob), (-0.118 + hx, -0.144 + bob),
        (-0.064 + hx, -0.130 + bob),
    ]);
    // filled twice: the spline touches itself at the temples, and a single fill leaves a
    // hair's-width sliver unfilled just inside the contour, which reads as a matted edge at 1:1
    pen.grad(&mass, (0.0, -0.08), (0.0, 0.60), vec![mixc(pal.hair, pal.hair_light, 0.30), pal.hair, t.hair_dp]);
    pen.fill(&mass, pal.hair);
    pen.line(&mass, 1.6, pal.line);
    merge(&mut pen.sil, &mass);
}

fn hair_front(pen: &mut Pen, bob: f32, hx: f32) {
    let (pal, t) = (pen.rig.pal.clone(), pen.t());
    // The fringe is overlapping locks over a continuous base, not one polygon with a zigzag bottom
    // edge: a zigzag can only make even points, and even points read as a saw blade. The base keeps
    // hair, not forehead, in the gap between two lock tips; it is filled flat and never stroked, so no
    // line runs across the fringe.
    let locks: [(f32, f32, f32, f32); 7] = [
        (-0.268, 0.135, 0.398, -0.026),
        (-0.150, 0.118, 0.286, 0.014),
        (-0.052, 0.130, 0.470, 0.026),
        (0.048, 0.116, 0.322, -0.018),
        (0.148, 0.134, 0.408, 0.018),
        (0.244, 0.120, 0.300, -0.012),
        (0.318, 0.108, 0.368, 0.014),
    ];
    let band = spline_closed(&[
        (0.386 + hx, 0.116 + bob), (0.348 + hx, 0.268 + bob), (0.300 + hx, 0.232 + bob), (0.246 + hx, 0.286 + bob),
        (0.190 + hx, 0.236 + bob), (0.126 + hx, 0.292 + bob), (0.062 + hx, 0.240 + bob), (0.000 + hx, 0.300 + bob),
        (-0.062 + hx, 0.242 + bob), (-0.128 + hx, 0.294 + bob), (-0.192 + hx, 0.234 + bob), (-0.248 + hx, 0.288 + bob),
        (-0.302 + hx, 0.230 + bob), (-0.350 + hx, 0.266 + bob),
        (-0.386 + hx, 0.116 + bob),
    ]);
    pen.fill(&band, t.hair_dp);
    merge(&mut pen.sil, &band);
    for (cx, w, tip, lean) in locks {
        // a lock keeps its width down to two thirds of its length and only then tapers: tapering from
        // the hairline opens a V of forehead between every pair, which is what read as spikes
        let shoulder = 0.120 + (tip - 0.120) * 0.55;
        let lock = spline_closed(&[
            (cx + hx - w, 0.120 + bob),
            (cx + hx + w, 0.120 + bob),
            (cx + hx + w * 0.96 + lean * 0.4, shoulder + bob),
            (cx + hx + w * 0.70 + lean, shoulder + (tip - shoulder) * 0.6 + bob),
            (cx + hx + lean, tip + bob),
            (cx + hx - w * 0.60 + lean, shoulder + (tip - shoulder) * 0.55 + bob),
            (cx + hx - w * 0.92 + lean * 0.4, shoulder + bob),
        ]);
        pen.grad(&lock, (0.0, 0.09), (0.0, tip), vec![mixc(pal.hair, pal.hair_light, 0.12), pal.hair, t.hair_dp]);
        pen.line(&lock, 0.85, pal.line);
        merge(&mut pen.sil, &lock);
        // two or three fine strands inside the lock's own contour, running with its sweep: a mass of
        // flat black clumps reads as a silhouette, and the strand is what makes it hair
        for k in 0..3 {
            let off = (k as f32 - 1.0) * w * 0.62;
            let mut sl = Path::new();
            sl.move_to(cx + hx + off, 0.150 + bob);
            sl.cubic_to(cx + hx + off * 0.94, 0.150 + (tip - 0.150) * 0.42 + bob,
                        cx + hx + off * 0.62 + lean * 0.55, 0.150 + (tip - 0.150) * 0.74 + bob,
                        cx + hx + lean * 0.86 + off * 0.18, tip - 0.026 + bob);
            pen.line(&sl, 0.30, with_a(pal.hair_light, 0.20 + 0.04 * k as f32));
        }
    }
    // strand lines running with the sweep: the mass needs a direction, not only a shape.
    for (x0, y0, x1, y1, x2, y2, a) in [
        (-0.300f32, 0.070f32, -0.180f32, 0.020f32, -0.060f32, 0.055f32, 0.32f32),
        (-0.230, 0.130, -0.080, 0.070, 0.070, 0.100, 0.26),
        (-0.120, 0.180, 0.010, 0.120, 0.130, 0.150, 0.22),
        (0.060, 0.140, 0.180, 0.090, 0.290, 0.120, 0.24),
        (0.180, 0.080, 0.280, 0.040, 0.360, 0.080, 0.28),
    ] {
        let mut st = Path::new();
        st.move_to(x0 + hx, y0 + bob);
        st.cubic_to(x0 + hx + (x1 - x0) * 0.7, y0 + bob - 0.02, x1 + hx, y1 + bob, x2 + hx, y2 + bob);
        pen.line(&st, 0.45, with_a(pal.hair_light, a));
    }
    // fine strands over the hem: the sheet's fringe does not end in a clean scallop but in wisps of
    // different lengths, and a few of them hang past the locks
    for (cx, w, tip, lean) in [(-0.250f32, 0.046f32, 0.372f32, -0.046f32), (-0.040, 0.042, 0.404, 0.030),
                               (0.190, 0.040, 0.360, -0.030)] {
        let wisp = poly(&[
            (cx + hx - w, 0.150 + bob), (cx + hx + w, 0.150 + bob),
            (cx + hx + w * 0.55 + lean * 0.4, 0.150 + (tip - 0.150) * 0.55 + bob),
            (cx + hx + lean, tip + bob),
            (cx + hx - w * 0.70 + lean * 0.4, 0.150 + (tip - 0.150) * 0.60 + bob),
        ]);
        pen.grad(&wisp, (0.0, 0.15), (0.0, tip), vec![pal.hair, t.hair_dp]);
        pen.line(&wisp, 0.6, with_a(pal.line, 0.55));
        merge(&mut pen.sil, &wisp);
    }
    // the sheen: one crescent that follows the crown's arc, thicker on the lit side and fading
    // before the part. A row of level dashes reads as a scratch across the hair, not as light.
    let sheen = poly(&[
        (-0.286 + hx, 0.104 + bob), (-0.196 + hx, 0.020 + bob), (-0.070 + hx, -0.036 + bob),
        (0.052 + hx, -0.028 + bob), (0.150 + hx, 0.026 + bob), (0.108 + hx, 0.024 + bob),
        (0.020 + hx, -0.006 + bob), (-0.086 + hx, 0.002 + bob), (-0.190 + hx, 0.060 + bob),
    ]);
    pen.fill(&sheen, with_a(pal.hair_light, 0.18));
    // the sky along the crown, clipped to the hair already laid down: the top of the head and the wall
    // behind it met with no separation at all, which is what flattens a close-up first
    // the sky along the crown, as a soft wash rather than a line: a stroke read as a band worn in the
    // hair. This is a crescent that tapers to nothing at both ends, filled with a gradient that is
    // light along the top of the head and gone by the time it reaches the fringe, and clipped to the
    // hair already laid down so it cannot leak onto the background.
    let laid = pen.sil.clone();
    pen.c.save();
    pen.c.clip_path(&laid);
    let rim = spline_closed(&[
        (-0.330 + hx, 0.090 + bob), (-0.292 + hx, 0.012 + bob), (-0.196 + hx, -0.044 + bob),
        (-0.058 + hx, -0.058 + bob), (0.060 + hx, -0.070 + bob), (0.196 + hx, -0.030 + bob),
        (0.304 + hx, 0.046 + bob), (0.256 + hx, 0.128 + bob), (0.150 + hx, 0.074 + bob),
        (0.030 + hx, 0.040 + bob), (-0.070 + hx, 0.052 + bob), (-0.180 + hx, 0.064 + bob),
        (-0.268 + hx, 0.108 + bob), (-0.310 + hx, 0.164 + bob),
    ]);
    pen.fillp(&rim, &Paint::linear((0.0, -0.072 + bob), (0.0, 0.150 + bob),
        vec![with_a(mixc(pal.hair_light, [0.74, 0.82, 0.94, 1.0], 0.5), 0.20),
             with_a(mixc(pal.hair_light, [0.74, 0.82, 0.94, 1.0], 0.5), 0.08),
             with_a(mixc(pal.hair_light, [0.74, 0.82, 0.94, 1.0], 0.5), 0.0)]));
    pen.c.restore();

}

fn face(pen: &mut Pen, f: &Expr, m: &Motion, bob: f32, hx: f32) {
    let rig = pen.rig;
    let pal = rig.pal.clone();
    let t = pen.t();
    let ex = (rig.w_eye_gap + rig.w_eye) / 2.0;
    let ey = 0.585;
    let brow_y = 0.500;
    let mouth_y = 0.825 + m.inject_mouth;
    let x = art2d_expr::get(f.key);
    if x.blush > 0.01 {
        for side in [-1.0f32, 1.0] {
            let bx = side * 0.208 + hx;
            pen.c.fill(&ellipse(bx, 0.715 + bob, 0.062, 0.040), &Paint::radial((bx, 0.715 + bob), 0.0, 0.062, vec![with_a(pal.blush, 0.42 * x.blush), with_a(pal.blush, 0.12 * x.blush), with_a(pal.blush, 0.0)]));
        }
    }
    // brows: a young man's - straight, thick at the inner end, and the four kinds differ in angle
    for side in [-1.0f32, 1.0] {
        let cx = side * ex + hx;
        // the shared table's numbers, not this character's opinion: + angle drops the inner end
        let (inner_y, outer_y, arch) = (x.brow_angle + x.brow_lift, x.brow_lift, x.brow_arch);
        let inner = (cx - side * 0.070, brow_y + inner_y + bob);
        let outer = (cx + side * 0.094, brow_y + outer_y + bob);
        let mid = ((inner.0 + outer.0) / 2.0, brow_y + (inner_y + outer_y) / 2.0 + arch + bob);
        let th = 0.030;
        let brow = spline_closed(&[
            (inner.0, inner.1 - th * 0.55), (mid.0, mid.1 - th * 0.36), (outer.0, outer.1 - th * 0.12),
            (outer.0, outer.1 + th * 0.14), (mid.0, mid.1 + th * 0.34), (inner.0, inner.1 + th * 0.58),
        ]);
        pen.fill(&brow, mixc(pal.hair, pal.line, 0.40));
    }
    for side in [-1.0f32, 1.0] {
        eye(pen, side * ex + hx, ey, rig.w_eye, 0.098, x.lid_upper, x.lid_tilt, x.lid_lower, x.pupil, m.blink, x.tears, side, bob);
    }
    // nose: a shadow and a highlight, no outline
    let mut nose = Path::new();
    nose.move_to(0.010 + hx, 0.700 + bob);
    nose.cubic_to(0.028 + hx, 0.726 + bob, 0.026 + hx, 0.740 + bob, 0.004 + hx, 0.745 + bob);
    pen.line(&nose, 0.6, with_a(pal.skin_deep, 0.85));
    pen.fillp(&ellipse(-0.014 + hx, 0.708 + bob, 0.020, 0.028), &Paint::radial((-0.014 + hx, 0.708 + bob), 0.0, 0.028, vec![with_a(t.skin_lt, 0.45), with_a(t.skin_lt, 0.0)]));
    // mouth
    // the mouth speaks from the voice when there is one: the same five visemes the trunk's own
    // figure uses, so a voice line opens and closes this mouth too, and the timed `talk` cycle is
    // only the fallback for a shot with no voice
    let (open, viseme) = match m.vis { Some(v) => (v.open, v.shape), None => (m.talk, 0u8) };
    if open > 0.01 {
        let (vw, vh) = match if viseme > 0 { viseme } else { ((open * 4.0).round() as u8).max(1) } {
            1 => (0.052, 0.026),   // I, narrow
            2 => (0.042, 0.038),   // U, round
            3 => (0.062, 0.032),   // E, mid
            _ => (0.060, 0.048),   // A, the widest
        };
        let vh = vh * (0.55 + 0.45 * open);
        let shape = ellipse(0.0 + hx, mouth_y + bob, vw, vh);
        pen.fill(&shape, mixc(pal.lip, pal.pupil, 0.66));
        pen.line(&shape, 0.6, with_a(pal.lip, 0.95));
        pen.fill(&ellipse(0.0 + hx, mouth_y - vh * 0.52 + bob, vw * 0.84, vh * 0.24), with_a([0.99, 0.98, 0.96, 1.0], 0.92));
        pen.fill(&ellipse(0.0 + hx, mouth_y + vh * 0.48 + bob, vw * 0.58, vh * 0.28), with_a(mixc(pal.lip, pal.pupil, 0.8), 0.85));
    } else {
        match x.mouth {
            MouthShape::Line => {
                let mut mm = Path::new();
                mm.move_to(-0.048 + hx, mouth_y - 0.004 + bob);
                mm.cubic_to(-0.016 + hx, mouth_y + 0.010 + bob, 0.016 + hx, mouth_y + 0.010 + bob, 0.048 + hx, mouth_y - 0.004 + bob);
                pen.line(&mm, 0.75, pal.lip);
            }
            MouthShape::Frown => {
                let mut mm = Path::new();
                mm.move_to(-0.052 + hx, mouth_y + 0.016 + bob);
                mm.cubic_to(-0.018 + hx, mouth_y - 0.008 + bob, 0.018 + hx, mouth_y - 0.008 + bob, 0.052 + hx, mouth_y + 0.016 + bob);
                pen.line(&mm, 0.8, pal.lip);
            }
            MouthShape::Smile => {
                let mut mm = Path::new();
                mm.move_to(-0.054 + hx, mouth_y - 0.010 + bob);
                mm.cubic_to(-0.020 + hx, mouth_y + 0.022 + bob, 0.020 + hx, mouth_y + 0.022 + bob, 0.054 + hx, mouth_y - 0.010 + bob);
                pen.line(&mm, 0.85, pal.lip);
            }
            MouthShape::Open => {
                let shape = ellipse(0.0 + hx, mouth_y + 0.006 + bob, 0.046, 0.062);
                pen.fill(&shape, mixc(pal.lip, pal.pupil, 0.55));
                pen.line(&shape, 0.7, pal.line);
                pen.fill(&ellipse(0.0 + hx, mouth_y - 0.022 + bob, 0.036, 0.013), with_a([0.99, 0.98, 0.96, 1.0], 0.92));
                pen.fill(&ellipse(0.0 + hx, mouth_y + 0.040 + bob, 0.024, 0.012), with_a(pal.lip, 0.9));
            }
            // the sheet's gritted teeth: a wide, flat opening with a row of teeth and a hard line
            MouthShape::Gritted => {
                let shape = Path::rrect(-0.070 + hx, mouth_y - 0.024 + bob, 0.140, 0.048, 0.008);
                pen.fill(&shape, mixc(pal.lip, pal.pupil, 0.50));
                pen.line(&shape, 0.7, pal.line);
                pen.fillp(&Path::rect(-0.062 + hx, mouth_y - 0.018 + bob, 0.124, 0.024), &Paint::solid([0.99, 0.98, 0.95, 1.0]));
                for k in 0..6 {
                    let mut d = Path::new();
                    let x = -0.062 + hx + k as f32 * 0.0248;
                    d.move_to(x, mouth_y - 0.018 + bob);
                    d.line_to(x, mouth_y + 0.006 + bob);
                    pen.line(&d, 0.35, with_a(pal.line_soft, 0.8));
                }
                pen.fill(&Path::rect(-0.062 + hx, mouth_y + 0.006 + bob, 0.124, 0.014), with_a(mixc(pal.lip, pal.pupil, 0.8), 0.9));
            }
            // laughing: open, teeth at the top, the tongue low
            MouthShape::Grin => {
                let shape = ellipse(0.0 + hx, mouth_y + 0.010 + bob, 0.058, 0.046);
                pen.fill(&shape, mixc(pal.lip, pal.pupil, 0.55));
                pen.line(&shape, 0.7, pal.line);
                pen.fillp(&Path::rect(-0.048 + hx, mouth_y - 0.022 + bob, 0.096, 0.020), &Paint::solid([0.99, 0.98, 0.95, 1.0]));
                pen.fill(&ellipse(0.0 + hx, mouth_y + 0.034 + bob, 0.030, 0.014), with_a(pal.lip, 0.9));
            }
        }
    }
    if x.tears {
        for side in [-1.0f32, 1.0] {
            let cx = side * ex + hx;
            let mut tr = Path::new();
            tr.move_to(cx + side * 0.008, ey + 0.060 + bob);
            tr.cubic_to(cx + side * 0.016, ey + 0.116 + bob, cx + side * 0.012, ey + 0.174 + bob, cx + side * 0.006, ey + 0.216 + bob);
            pen.line(&tr, 1.4, with_a([0.86, 0.93, 1.0, 1.0], 0.50));
            let dy = ey + 0.154 + 0.085 * m.sway + bob;
            pen.fill(&Path::circle(cx + side * 0.008, dy, 0.016), with_a([0.90, 0.96, 1.0, 1.0], 0.78));
        }
    }
    pen.rec("brow", hx, bob);
    pen.rec("eyes", hx, bob);
    pen.rec("mouth", hx, bob + m.inject_mouth);
}

/// One eye: smaller and sharper than the first character's, with a heavier upper lash and a lower
/// waterline. The sheet's eyes are the thing that carries every expression, so the lid does the work.
fn eye(pen: &mut Pen, cx: f32, cy: f32, w: f32, h0: f32, lid_upper: f32, lid_tilt: f32, lid_lower: f32, pupil: f32, blink: f32, tears: bool, side: f32, bob: f32) {
    let pal = pen.rig.pal.clone();
    let t = pen.t();
    let hw = w / 2.0;
    // the opening is the table's: the upper lid's height, the lower lid's flatness and the outer
    // corner's tilt, so one eye shape carries every expression
    let h = h0 / 2.0 * lid_upper;
    let look = (0.0f32, 0.0f32);
    let shut = h * (1.0 - blink);
    if blink > 0.72 {
        let mut l = Path::new();
        l.move_to(cx - hw * 0.94, cy + 0.002 + bob);
        l.cubic_to(cx - hw * 0.4, cy + 0.022 + bob, cx + hw * 0.4, cy + 0.020 + bob, cx + hw * 1.02, cy - 0.004 + bob);
        pen.line(&l, 1.5, pal.line);
        return;
    }
    // the outer corner's tilt and the lower lid's flatness both come from the table: a flat lower lid
    // is what makes the eye read narrow rather than round, and a tilt is what makes it read sad
    let tilt = side * lid_tilt;
    let low = 1.0 - 0.55 * lid_lower.clamp(0.0, 1.0);
    let sclera = spline_closed(&[
        (cx - hw, cy + 0.002 - tilt + bob), (cx - hw * 0.44, cy - shut * 0.84 + bob), (cx + hw * 0.06, cy - shut * 1.00 + bob),
        (cx + hw * 0.58, cy - shut * 0.72 + bob), (cx + hw, cy - 0.004 + tilt + bob), (cx + hw * 0.52, cy + shut * 0.58 * low + tilt * 0.6 + bob),
        (cx + hw * 0.02, cy + shut * 0.78 * low + bob), (cx - hw * 0.48, cy + shut * 0.56 * low - tilt * 0.4 + bob),
    ]);
    pen.fill(&sclera, mixc(pal.eye_white, [0.86, 0.88, 0.92, 1.0], 0.35));
    let r = hw * 0.78 * pupil;
    let icx = cx + look.0;
    let icy = cy + look.1 + bob;
    pen.c.fill(&ellipse(icx, icy, r, shut * 0.96), &Paint::radial((icx, icy + shut * 0.30), 0.0, r, vec![
        mixc(pal.iris, [1.0, 1.0, 1.0, 1.0], 0.38), pal.iris, mixc(pal.iris, pal.iris_deep, 0.55), pal.iris_deep,
    ]));
    pen.line(&ellipse(icx, icy, r, shut * 0.96), 0.5, with_a(pal.iris_deep, 0.85));
    pen.fill(&ellipse(icx, icy, r * 0.40, shut * 0.44), pal.pupil);
    pen.fill(&Path::circle(icx - r * 0.32, icy - shut * 0.32, r * 0.26), with_a(t.white, 0.95));
    pen.fill(&Path::circle(icx + r * 0.28, icy + shut * 0.26, r * 0.11), with_a(t.white, 0.65));
    pen.fill(&spline_closed(&[
        (cx - hw * 0.96, cy + bob), (cx - hw * 0.30, cy - shut * 0.94 + bob), (cx + hw * 0.50, cy - shut * 0.90 + bob),
        (cx + hw * 0.96, cy + bob), (cx + hw * 0.20, cy - shut * 0.50 + bob), (cx - hw * 0.40, cy - shut * 0.46 + bob),
    ]), with_a(mul(pal.iris_deep, 0.6), 0.40));
    // the upper lash: heavy, and it dips at the outer corner - the sheet's eyes are hooded
    let mut lid = Path::new();
    lid.move_to(cx - hw * 1.00, cy + 0.002 + bob);
    lid.cubic_to(cx - hw * 0.44, cy - shut * 0.92 + bob, cx + hw * 0.06, cy - shut * 1.06 + bob, cx + hw * 0.58, cy - shut * 0.78 + bob);
    lid.cubic_to(cx + hw * 0.80, cy - shut * 0.60 + bob, cx + hw * 0.96, cy - shut * 0.22 + bob, cx + hw * 1.02, cy - 0.006 + bob);
    pen.line(&lid, 2.0, pal.line);
    let mut flick = Path::new();
    flick.move_to(cx + side * hw * 0.98, cy - 0.008 + bob);
    flick.line_to(cx + side * hw * 1.20, cy - 0.030 + bob);
    pen.line(&flick, 1.0, pal.line);
    let mut crease = Path::new();
    crease.move_to(cx - hw * 0.66, cy - shut * 0.84 + bob);
    crease.cubic_to(cx - hw * 0.18, cy - shut * 1.26 + bob, cx + hw * 0.34, cy - shut * 1.24 + bob, cx + hw * 0.78, cy - shut * 0.92 + bob);
    pen.line(&crease, 0.42, with_a(pal.skin_deep, 0.7));
    let mut low = Path::new();
    low.move_to(cx - hw * 0.76, cy + shut * 0.50 + bob);
    low.cubic_to(cx - hw * 0.30, cy + shut * 0.84 + bob, cx + hw * 0.30, cy + shut * 0.82 + bob, cx + hw * 0.72, cy + shut * 0.48 + bob);
    pen.line(&low, 0.65, with_a(pal.line_soft, 0.9));
    if tears {
        let mut wl = Path::new();
        wl.move_to(cx - hw * 0.70, cy + shut * 0.56 + bob);
        wl.cubic_to(cx - hw * 0.28, cy + shut * 0.88 + bob, cx + hw * 0.28, cy + shut * 0.86 + bob, cx + hw * 0.66, cy + shut * 0.54 + bob);
        pen.line(&wl, 0.9, with_a([0.92, 0.97, 1.0, 1.0], 0.75));
    }
}


// ---------------------------------------------------------------- the figure
pub fn figure(c: &mut Canvas, rig: &Rig, f: &Expr, m: &Motion, pose: &str) -> CharDraw {
    let t = tones(rig);
    let base = c.xf();
    c.transform(crate::kit_issen::lean());
    let mut pen = Pen { c, rig, t, parts: Vec::new(), sil: Path::new() };
    let bob = -0.010 * m.breath;
    let head_dx = (m.tilt * 0.22).clamp(-0.013, 0.013);
    legs(&mut pen, pose);
    hoodie(&mut pen, bob);
    arms(&mut pen, bob, pose);
    head(&mut pen, bob, head_dx);
    face(&mut pen, f, m, bob, head_dx);
    hair_back(&mut pen, bob, head_dx, m.sway);
    hair_front(&mut pen, bob, head_dx);
    pen.c.set_xf(base);
    let sil = pen.sil.transformed(crate::kit_issen::lean());
    let parts = pen.parts;
    CharDraw {
        silhouette: sil,
        parts,
        head_box: (-0.42, -0.08 + bob, 0.42, 1.02 + bob),
        face_box: (-0.33, 0.40 + bob, 0.33, 1.00 + bob),
        foot_y: 6.85,
        hair_box: (-0.50, -0.30 + bob, 0.50, 0.66),
    }
}
