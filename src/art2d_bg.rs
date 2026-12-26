//! ART 2D, the places: procedural backgrounds drawn to the same level as the character.
//!
//! The spec's rule is blunt about why this file exists - a plain background behind a detailed figure
//! reads cheap, so the background has to carry the same weight as the person in front of it. Every
//! location here is drawn, not loaded: no PNG set to license, lose or ship beside the binary.
//!
//! Additive on purpose. These are NEW `bg` names beside the ones the trunk already generates
//! (`police_night`, `room_window`, `street_rain`, `plain_sky`), and the dispatch asks this module
//! first and falls through to the trunk's own generators when the name is not one of mine. That way a
//! merge never has to choose between two edits to the same function.
//!
//! Two rules learned the hard way in this file, both about large empty areas:
//!   * the biggest area in the frame needs texture and a gradient, or it reads as a colour field;
//!   * a mark that is a symbol at phone scale (a zigzag, a row of identical ticks) reads as that
//!     symbol, not as the thing it is meant to be.

use crate::canvas::{Canvas, Mat, Paint, Path, Rgba};
use super::{spline_closed, ellipse, poly, mixc, mul, with_a, hex, hashf, Cam};

/// The names this module answers to. Anything else returns false and the trunk keeps looking.
pub const NAMES: [&str; 2] = ["road_day", "station_day"];

pub fn draw(name: &str, c: &mut Canvas, cam: &Cam, t: f32) -> bool {
    // the frame the scene is going into, not the constants it was authored at: a landscape frame
    // gets its own composition, a vertical one gets the world every number below was measured in
    let st = Stage::of(c);
    match name {
        "road_day" => { if st.wide() { road_day_wide(c, cam, t, &st) } else { road_day(c, cam, t, &st) }; true }
        "station_day" => { if st.wide() { station_day_wide(c, cam, t, &st) } else { station_day(c, cam, t, &st) }; true }
        _ => false,
    }
}

// ---------------------------------------------------------------- shared parts
/// A cloud: overlapping ellipses, lit on top, with a soft shaded underside. No straight edge
/// anywhere - a straight edge across a cloud is what makes it read as a shape.
fn cloud(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, lit: Rgba, shade: Rgba) {
    let mut p = Path::new();
    let n = 6;
    for i in 0..n {
        let k = i as f32 / (n - 1) as f32;
        let cx = x + (k - 0.5) * w;
        let cy = y + (1.0 - (k * std::f32::consts::PI).sin()) * h * 0.30;
        let rx = w * (0.30 - 0.13 * (k - 0.5).abs());
        let ry = h * (0.66 - 0.26 * (k - 0.5).abs());
        for sp in ellipse(cx, cy, rx, ry).subpaths.iter() { p.subpaths.push(sp.clone()); }
    }
    c.fill(&p, &Paint::linear((x, y - h * 0.7), (x, y + h * 0.6), vec![lit, mixc(lit, shade, 0.45), shade]));
    for (dx, dy, rx, ry, a) in [(0.0f32, 0.24f32, 0.38f32, 0.15f32, 0.45f32), (-0.15, 0.20, 0.18, 0.10, 0.35), (0.19, 0.18, 0.16, 0.09, 0.30)] {
        c.fill(&ellipse(x + dx * w, y + dy * h, rx * w, ry * h), &Paint::solid(with_a(shade, a)));
    }
}

/// A tree: a trunk that forks, then four crowns built as a lit mass with a shadow side. A tree drawn
/// as one flat blob is the reason a drawn background reads cheap, so the crowns get two tones and an
/// edge.
fn tree(c: &mut Canvas, x: f32, base_y: f32, h: f32, leaf: Rgba, leaf_dk: Rgba, trunk: Rgba, seed: u32) {
    let tw = h * 0.048;
    let mut t = Path::new();
    t.move_to(x - tw * 0.6, base_y);
    t.line_to(x - tw * 0.35, base_y - h * 0.40);
    t.line_to(x + tw * 0.35, base_y - h * 0.40);
    t.line_to(x + tw * 0.6, base_y);
    t.close();
    c.fill(&t, &Paint::linear((x - tw, base_y), (x + tw, base_y), vec![mixc(trunk, [1.0, 1.0, 1.0, 1.0], 0.12), trunk, mul(trunk, 0.6)]));
    // two limbs, so the trunk is not a stick
    for side in [-1.0f32, 1.0] {
        let mut b = Path::new();
        b.move_to(x, base_y - h * 0.34);
        b.line_to(x + side * h * 0.13, base_y - h * 0.50);
        c.stroke(&b, tw * 0.7, &Paint::solid(mul(trunk, 0.85)));
    }
    let crowns = [(0.0f32, 0.60f32, 0.34f32), (-0.19, 0.70, 0.26), (0.18, 0.68, 0.25), (0.02, 0.82, 0.22)];
    for (i, (dx, dy, r)) in crowns.iter().enumerate() {
        let jx = (hashf(seed + i as u32) - 0.5) * 0.05;
        let cxp = x + (dx + jx) * h;
        let cyp = base_y - dy * h;
        let rr = r * h;
        c.fill(&ellipse(cxp, cyp, rr, rr * 0.90), &Paint::linear(
            (cxp - rr * 0.8, cyp - rr), (cxp + rr * 0.9, cyp + rr),
            vec![mixc(leaf, [1.0, 1.0, 1.0, 1.0], 0.18), leaf, leaf_dk],
        ));
        // the shade inside the crown: one crescent on the light's far side
        c.fill(&spline_closed(&[
            (cxp + rr * 0.10, cyp + rr * 0.30), (cxp + rr * 0.70, cyp + rr * 0.10),
            (cxp + rr * 0.62, cyp + rr * 0.62), (cxp + rr * 0.14, cyp + rr * 0.72),
        ]), &Paint::solid(with_a(leaf_dk, 0.55)));
    }
    c.fill(&ellipse(x, base_y - h * 0.40, h * 0.19, h * 0.07), &Paint::solid(with_a(mul(leaf_dk, 0.7), 0.45)));
}

// ---------------------------------------------------------------- the road, day
/// The reference's first shot: a wide road with the sky doing most of the work, and the asphalt doing
/// the rest. Layers back to front: sky, hills, tree line, road, verge, guardrail, near grass.
fn road_day(c: &mut Canvas, cam: &Cam, t: f32, st: &Stage) {
    let (w0, h0) = (st.w, st.h);   // the frame, not the constant
    // ---- sky
    cam.apply(c, 0.0);
    c.fill(&Path::rect(-500.0, -500.0, w0 + 1000.0, h0 + 1000.0), &Paint::linear(
        (0.0, -300.0), (0.0, 1150.0),
        vec![hex("#4d76ad", 1.0), hex("#7ea6cb", 1.0), hex("#b6cddd", 1.0), hex("#e3ded0", 1.0)],
    ));
    cloud(c, 280.0, 360.0, 640.0, 160.0, hex("#f6f8fa", 1.0), hex("#aebccb", 1.0));
    cloud(c, 830.0, 270.0, 470.0, 115.0, hex("#eef3f7", 1.0), hex("#a8b6c6", 1.0));
    cloud(c, 560.0, 545.0, 940.0, 130.0, hex("#dde5ee", 1.0), hex("#9fadbf", 1.0));

    // ---- far hills in haze
    cam.apply(c, 0.10);
    let mut hills = Path::new();
    hills.move_to(-200.0, 980.0);
    hills.cubic_to(120.0, 858.0, 330.0, 906.0, 520.0, 938.0);
    hills.cubic_to(700.0, 972.0, 900.0, 876.0, 1300.0, 948.0);
    hills.line_to(1300.0, 1120.0);
    hills.line_to(-200.0, 1120.0);
    hills.close();
    c.fill(&hills, &Paint::linear((-200.0, 860.0), (-200.0, 1120.0), vec![hex("#93a7b2", 1.0), hex("#b3c0c6", 1.0)]));

    // ---- the tree line: two ranks, the far one hazier, so the edge of the world is not one row
    cam.apply(c, 0.16);
    for i in 0..11u32 {
        let x = -40.0 + i as f32 * 112.0 + hashf(i * 5 + 1) * 44.0;
        tree(c, x, 1035.0, 130.0 + hashf(i * 7 + 3) * 70.0, hex("#7d9179", 1.0), hex("#5d7261", 1.0), hex("#6a6156", 1.0), i * 11);
    }
    cam.apply(c, 0.22);
    for i in 0..13u32 {
        let x = -70.0 + i as f32 * 96.0 + hashf(i * 9 + 5) * 38.0;
        tree(c, x, 1062.0, 150.0 + hashf(i * 7 + 3) * 110.0, hex("#5f7c53", 1.0), hex("#3e5a3b", 1.0), hex("#4a3a2c", 1.0), i * 13);
    }

    // ---- the road: a surface with a crown, a worn centre, patches, and grain
    cam.apply(c, 0.55);
    let road_top = 1052.0;
    c.fill(&Path::rect(-300.0, road_top, w0 + 600.0, 1900.0 - road_top), &Paint::linear(
        (0.0, road_top), (0.0, 1900.0),
        vec![hex("#77797d", 1.0), hex("#63666b", 1.0), hex("#4b4e54", 1.0), hex("#3f4248", 1.0)],
    ));
    // the crown: the road is highest in the middle, so the light runs down its centre
    c.fill(&Path::rect(-300.0, road_top, w0 + 600.0, 300.0), &Paint::linear(
        (0.0, road_top), (0.0, road_top + 300.0),
        vec![with_a(hex("#a2a5a9", 1.0), 0.30), with_a(hex("#a2a5a9", 1.0), 0.0)],
    ));
    // patches: three mended areas, each a slightly different grey, because asphalt is never one grey
    for (px, py, pw, ph, col, a) in [
        (-60.0f32, 1180.0f32, 620.0f32, 210.0f32, "#6c6f74", 0.55f32),
        (520.0, 1420.0, 700.0, 300.0, "#585b61", 0.55),
        (-140.0, 1620.0, 560.0, 340.0, "#6a6d72", 0.45),
    ] {
        let p = spline_closed(&[
            (px, py), (px + pw * 0.5, py - 18.0), (px + pw, py + 10.0), (px + pw - 26.0, py + ph),
            (px + pw * 0.4, py + ph + 14.0), (px + 18.0, py + ph - 8.0),
        ]);
        c.fill(&p, &Paint::solid(with_a(hex(col, 1.0), a)));
    }
    // grain: short strokes and specks in two directions. This is what stops the road being a field.
    // The grain marks are stroked one at a time on purpose. Batching them into two paths with 130
    // subpaths each is slower, not faster: the canvas rasterises a stroked path over its bounding
    // box, and one path spanning the whole road costs more than 130 paths the size of a grain mark.
    // Measured, not assumed - the batched version was 10-28 ms a frame worse.
    for i in 0..260u32 {
        let x = -60.0 + hashf(i * 3 + 1) * (w0 + 120.0);
        let f = hashf(i * 3 + 2);
        let y = road_top + 10.0 + f * f * (1900.0 - road_top);
        let len = 6.0 + hashf(i * 3 + 3) * 26.0;
        let dark = hashf(i * 5 + 7) > 0.5;
        let mut g = Path::new();
        g.move_to(x, y);
        g.line_to(x + len, y + len * 0.10);
        c.stroke(&g, 1.0 + hashf(i * 7 + 2) * 2.2, &Paint::solid(with_a(
            if dark { hex("#33363b", 1.0) } else { hex("#9a9da2", 1.0) }, 0.10 + hashf(i * 11 + 3) * 0.16,
        )));
    }
    // cracks: thin, wandering, forking at shallow angles. Not zigzags - a zigzag at this scale reads
    // as a lightning symbol.
    for (x0, seed, len) in [(150.0f32, 17u32, 1.0f32), (890.0, 41, 0.8)] {
        let mut cr = Path::new();
        cr.move_to(x0, road_top + 30.0);
        let mut px = x0;
        for k in 1..12 {
            let f = k as f32 / 11.0;
            let y = road_top + 30.0 + f * 700.0 * len;
            px += (hashf(seed + k) - 0.5) * 34.0;
            cr.line_to(px, y);
        }
        c.stroke(&cr, 2.2, &Paint::solid(with_a(hex("#2b2e33", 1.0), 0.65)));
        // a fork, leaving at a shallow angle
        let mut fk = Path::new();
        fk.move_to(x0 + (hashf(seed) - 0.5) * 30.0, road_top + 260.0);
        fk.line_to(x0 + 90.0 + (hashf(seed + 2) - 0.5) * 40.0, road_top + 420.0);
        fk.line_to(x0 + 150.0 + (hashf(seed + 3) - 0.5) * 30.0, road_top + 500.0);
        c.stroke(&fk, 1.4, &Paint::solid(with_a(hex("#2b2e33", 1.0), 0.45)));
    }
    // the lane markings: the centre line plus a lane edge on the right, because the figure stands at
    // 0.42 and hides the centre - a road whose only line is behind the actor has no depth cue at all
    for (lx, alpha) in [(540.0f32, 0.92f32), (812.0, 0.80)] {
        for k in 0..9 {
            let f = k as f32 / 8.0;
            let y = road_top + 40.0 + f * f * 820.0;
            let h = 74.0 - f * 46.0;
            let w = 46.0 - f * 24.0;
            c.fill(&Path::rect(lx - w / 2.0, y, w, h), &Paint::solid(with_a(hex("#efe9d2", 1.0), alpha - f * 0.22)));
            // the dash's own shadow on the asphalt, which is what seats it on the surface
            c.fill(&Path::rect(lx - w / 2.0 + 3.0, y + h - 3.0, w, 3.0), &Paint::solid(with_a(hex("#2b2e33", 1.0), 0.25)));
        }
    }
    // the verge's shadow on the asphalt, so the two surfaces meet instead of abutting
    c.fill(&Path::rect(-300.0, road_top, w0 + 600.0, 26.0), &Paint::linear(
        (0.0, road_top), (0.0, road_top + 26.0),
        vec![with_a(hex("#26292e", 1.0), 0.45), with_a(hex("#26292e", 1.0), 0.0)],
    ));
    // ---- the verge
    cam.apply(c, 0.72);
    c.fill(&Path::rect(-300.0, 992.0, w0 + 600.0, 62.0), &Paint::linear(
        (0.0, 992.0), (0.0, 1054.0),
        vec![hex("#8f8776", 1.0), hex("#6b6659", 1.0)],
    ));
    c.fill(&Path::rect(-300.0, 936.0, w0 + 600.0, 58.0), &Paint::linear(
        (0.0, 936.0), (0.0, 994.0),
        vec![hex("#84a05c", 1.0), hex("#5d7040", 1.0)],
    ));
    // grass: clumps of three or four blades with different lean, not a row of vertical hairs
    for i in 0..90u32 {
        let cx = -60.0 + hashf(i * 3 + 1) * (w0 + 120.0);
        let cy = 940.0 + hashf(i * 3 + 2) * 52.0;
        let tall = 14.0 + hashf(i * 3 + 3) * 30.0;
        for b in 0..4u32 {
            let lean = (hashf(i * 13 + b) - 0.5) * 0.9;
            let hh = tall * (0.55 + hashf(i * 17 + b) * 0.65);
            let bx = cx + b as f32 * 2.4 - 4.0;
            let mut g = Path::new();
            g.move_to(bx, cy);
            g.cubic_to(bx + lean * 6.0, cy - hh * 0.5, bx + lean * 11.0, cy - hh * 0.8, bx + lean * 15.0, cy - hh);
            c.stroke(&g, 1.9, &Paint::solid(with_a(if b % 2 == 0 { hex("#9cb066", 1.0) } else { hex("#4b5e34", 1.0) }, 0.9)));
        }
    }
    // ---- the guardrail
    cam.apply(c, 0.85);
    for i in 0..6u32 {
        let x = 40.0 + i as f32 * 205.0;
        c.fill(&Path::rect(x, 852.0, 14.0, 138.0), &Paint::linear((x, 852.0), (x + 14.0, 852.0), vec![hex("#8d9298", 1.0), hex("#5f646a", 1.0)]));
        c.fill(&Path::rect(x + 3.0, 852.0, 4.0, 138.0), &Paint::solid(with_a(hex("#b8bdc3", 1.0), 0.75)));
    }
    c.fill(&Path::rect(-40.0, 864.0, w0 + 80.0, 18.0), &Paint::linear((0.0, 864.0), (0.0, 882.0), vec![hex("#c2c7cd", 1.0), hex("#7b8087", 1.0)]));
    c.fill(&Path::rect(-40.0, 902.0, w0 + 80.0, 13.0), &Paint::linear((0.0, 902.0), (0.0, 915.0), vec![hex("#9ba0a6", 1.0), hex("#6b7076", 1.0)]));

    // ---- near grass in the bottom corners, out of focus
    cam.apply(c, 1.15);
    for (x, w, h) in [(-40.0f32, 430.0f32, 200.0f32), (740.0, 420.0, 160.0)] {
        let mut clump = Path::new();
        clump.move_to(x, 1970.0);
        clump.cubic_to(x + w * 0.2, 1830.0, x + w * 0.6, 1790.0, x + w, 1806.0);
        clump.line_to(x + w, 1970.0);
        clump.close();
        c.fill(&clump, &Paint::linear((x, 1800.0), (x, 1970.0), vec![hex("#4e6034", 1.0), hex("#2f3d20", 1.0)]));
    }
    let _ = t;
}

// ---------------------------------------------------------------- the police station, day
/// A police station, not a residential block. The design carries the read before the drawing does:
/// a raised entrance on a plinth with a canopy and a sign band, a heavier ground floor, and something
/// at street level - bollards, a lamp, a car. Windows get reflections, one gets an interior, and one
/// has a blind at a different height, because a facade of identical pale rectangles is cardboard.
fn station_day(c: &mut Canvas, cam: &Cam, t: f32, st: &Stage) {
    let (w0, h0) = (st.w, st.h);   // the frame, not the constant
    cam.apply(c, 0.0);
    c.fill(&Path::rect(-500.0, -500.0, w0 + 1000.0, h0 + 1000.0), &Paint::linear(
        (0.0, -300.0), (0.0, 1400.0),
        vec![hex("#6b93bb", 1.0), hex("#a9c0d2", 1.0), hex("#d9d6c8", 1.0)],
    ));
    cloud(c, 230.0, 290.0, 540.0, 140.0, hex("#fbfcfd", 1.0), hex("#bcc9d5", 1.0));
    cloud(c, 830.0, 210.0, 430.0, 105.0, hex("#f7fafc", 1.0), hex("#b6c2d0", 1.0));

    // ---- the facade
    cam.apply(c, 0.45);
    let stone = hex("#c9bda9", 1.0);
    let stone_dk = hex("#a2937d", 1.0);
    let stone_lt = hex("#e4d9c6", 1.0);
    let joint = hex("#6b6055", 1.0);
    c.fill(&Path::rect(20.0, 430.0, 1040.0, 1330.0), &Paint::linear(
        (20.0, 430.0), (1060.0, 430.0),
        vec![stone_lt, stone, stone_dk],
    ));
    // the ground floor is heavier: rusticated courses, each with a joint under it
    c.fill(&Path::rect(20.0, 1180.0, 1040.0, 580.0), &Paint::linear(
        (20.0, 1180.0), (1060.0, 1180.0),
        vec![mixc(stone_lt, stone, 0.4), stone, mixc(stone, stone_dk, 0.6)],
    ));
    for k in 0..7 {
        let y = 1200.0 + k as f32 * 80.0;
        c.fill(&Path::rect(20.0, y, 1040.0, 6.0), &Paint::solid(with_a(joint, 0.30)));
        c.fill(&Path::rect(20.0, y + 6.0, 1040.0, 3.0), &Paint::solid(with_a(stone_lt, 0.35)));
    }
    // the string course that divides the ground floor from the floors above
    c.fill(&Path::rect(10.0, 1160.0, 1060.0, 22.0), &Paint::solid(stone_lt));
    c.fill(&Path::rect(10.0, 1182.0, 1060.0, 8.0), &Paint::solid(with_a(joint, 0.40)));
    // cornice: three stepped bands, each shadowed
    for (y, h, col) in [(418.0f32, 36.0f32, stone_lt), (454.0, 20.0, stone), (474.0, 12.0, stone_dk)] {
        c.fill(&Path::rect(0.0, y, 1080.0, h), &Paint::solid(col));
        c.fill(&Path::rect(0.0, y + h - 4.0, 1080.0, 4.0), &Paint::solid(with_a(joint, 0.45)));
    }
    // pilasters between the bays, with capitals and bases
    for i in 0..5 {
        let x = 56.0 + i as f32 * 238.0;
        c.fill(&Path::rect(x, 494.0, 28.0, 666.0), &Paint::linear((x, 494.0), (x + 28.0, 494.0), vec![stone_lt, stone, stone_dk]));
        c.fill(&Path::rect(x + 28.0, 494.0, 5.0, 666.0), &Paint::solid(with_a(joint, 0.28)));
        c.fill(&Path::rect(x - 6.0, 494.0, 40.0, 16.0), &Paint::solid(stone_lt));
        c.fill(&Path::rect(x - 6.0, 1144.0, 40.0, 18.0), &Paint::solid(stone_dk));
    }
    // windows: upper floors. Each has a reveal, a sky reflection, a mullion, a sill and a cast shadow.
    for row in 0..2u32 {
        for col in 0..4u32 {
            let x = 96.0 + col as f32 * 238.0;
            let y = 580.0 + row as f32 * 290.0;
            let w = 158.0;
            let h = 200.0;
            c.fill(&Path::rect(x - 11.0, y - 11.0, w + 22.0, h + 22.0), &Paint::solid(hex("#b0a48f", 1.0)));
            c.fill(&Path::rect(x, y, w, h), &Paint::linear(
                (x, y), (x + w * 0.7, y + h),
                vec![hex("#4a5b68", 1.0), hex("#7d8f9c", 1.0), hex("#a9bcc6", 1.0)],
            ));
            // the sky reflected across the top pane, at an angle
            c.fill(&spline_closed(&[
                (x + 6.0, y + 6.0), (x + w * 0.62, y + 6.0), (x + w * 0.30, y + h * 0.46), (x + 6.0, y + h * 0.40),
            ]), &Paint::solid(with_a(hex("#dbe8ef", 1.0), 0.50)));
            // the interior: one lit ceiling, one with a blind down, one with a desk lamp
            let kind = (row * 4 + col) % 4;
            if kind == 0 {
                c.fill(&Path::rect(x + 10.0, y + h * 0.52, w - 20.0, h * 0.44), &Paint::solid(with_a(hex("#6f6659", 1.0), 0.45)));
                c.fill(&Path::rect(x + 10.0, y + h * 0.50, w - 20.0, 7.0), &Paint::solid(with_a(hex("#e8e2cf", 1.0), 0.55)));
            } else if kind == 1 {
                c.fill(&Path::rect(x + 8.0, y + 8.0, w - 16.0, h * 0.34), &Paint::solid(with_a(hex("#d8d2c0", 1.0), 0.65)));
                for b in 0..5 {
                    c.fill(&Path::rect(x + 8.0, y + 8.0 + b as f32 * h * 0.068, w - 16.0, 3.0), &Paint::solid(with_a(hex("#8d8474", 1.0), 0.30)));
                }
            } else if kind == 2 {
                c.fill(&ellipse(x + w * 0.62, y + h * 0.34, 26.0, 18.0), &Paint::solid(with_a(hex("#f3e2b4", 1.0), 0.55)));
                c.fill(&Path::rect(x + 8.0, y + h * 0.66, w - 16.0, h * 0.30), &Paint::solid(with_a(hex("#4a4238", 1.0), 0.40)));
            } else {
                c.fill(&Path::rect(x + 12.0, y + h * 0.30, w - 24.0, h * 0.62), &Paint::solid(with_a(hex("#2f3a42", 1.0), 0.30)));
            }
            // mullions, then the sill and the shadow it throws
            c.fill(&Path::rect(x + w / 2.0 - 4.0, y, 8.0, h), &Paint::solid(hex("#eae2d3", 1.0)));
            c.fill(&Path::rect(x, y + h * 0.46, w, 7.0), &Paint::solid(hex("#eae2d3", 1.0)));
            c.fill(&Path::rect(x - 17.0, y + h + 5.0, w + 34.0, 17.0), &Paint::solid(stone_lt));
            c.fill(&Path::rect(x - 17.0, y + h + 22.0, w + 34.0, 11.0), &Paint::solid(with_a(joint, 0.28)));
        }
    }
    // ---- the entrance: a hole cut into the facade, not an object standing in front of it.
    // The wall breaks. Two reveals run back into its thickness, the soffit above is in shadow, the
    // door sits at the back of the recess, and the steps come down out of the opening to the
    // pavement. The canopy hangs off the wall above it and throws its own shadow up the wall, which
    // is what ties it on. The sign is a panel recessed into the wall, not a box hung on it.
    let cx = 792.0;      // right of her, with the whole recess and its reveals inside the frame
    let hw = 100.0;      // half the width of the opening
    let oy = 1234.0;     // the top of the opening
    let gy = 1688.0;     // where the opening meets the top step
    // the back of the recess, darker than the facade
    c.fill(&Path::rect(cx - hw, oy, hw * 2.0, gy - oy), &Paint::linear(
        (cx - hw, oy), (cx + hw, oy), vec![hex("#5e5c56", 1.0), hex("#403f3b", 1.0)],
    ));
    // the reveals: the wall's thickness, a shadow band down each side of the opening
    c.fill(&Path::rect(cx - hw, oy, 34.0, gy - oy), &Paint::linear(
        (cx - hw, oy), (cx - hw + 34.0, oy), vec![hex("#8a8375", 1.0), hex("#4b473f", 1.0)],
    ));
    c.fill(&Path::rect(cx + hw - 34.0, oy, 34.0, gy - oy), &Paint::linear(
        (cx + hw - 34.0, oy), (cx + hw, oy), vec![hex("#4b473f", 1.0), hex("#8a8375", 1.0)],
    ));
    // the soffit: the underside of the wall above the opening
    c.fill(&Path::rect(cx - hw, oy, hw * 2.0, 30.0), &Paint::linear(
        (0.0, oy), (0.0, oy + 30.0), vec![hex("#2d2e2b", 1.0), hex("#575651", 1.0)],
    ));
    // the door, at the back of the recess: two leaves, glazed above the lock rail, with a lit lobby
    // behind the glass, a handle and a threshold. It is what the eye lands on after the steps, so it
    // gets the detail a window gets.
    let dw = 66.0;
    let dy0 = oy + 34.0;
    let dy1 = gy - 6.0;
    c.fill(&Path::rect(cx - dw - 4.0, dy0 - 4.0, dw * 2.0 + 8.0, dy1 - dy0 + 4.0), &Paint::solid(hex("#7d7566", 1.0)));
    c.fill(&Path::rect(cx - dw, dy0, dw * 2.0, dy1 - dy0), &Paint::linear(
        (cx - dw, dy0), (cx + dw, dy1), vec![hex("#2f383f", 1.0), hex("#4b5862", 1.0)],
    ));
    // the glazed upper half: a lit lobby behind it, with a ceiling line and a floor line, so the
    // glass has depth instead of being a grey panel
    let gl = 104.0;
    c.fill(&Path::rect(cx - dw + 5.0, dy0 + 6.0, dw * 2.0 - 10.0, gl), &Paint::linear(
        (0.0, dy0 + 6.0), (0.0, dy0 + 6.0 + gl),
        vec![hex("#e8dcc0", 1.0), hex("#c9b993", 1.0), hex("#8d8264", 1.0)],
    ));
    c.fill(&Path::rect(cx - dw + 5.0, dy0 + 6.0, dw * 2.0 - 10.0, 9.0), &Paint::solid(hex("#f4ecd8", 1.0)));
    c.fill(&Path::rect(cx - dw + 5.0, dy0 + 6.0 + gl - 22.0, dw * 2.0 - 10.0, 22.0), &Paint::solid(with_a(hex("#5d5342", 1.0), 0.55)));
    // a counter edge and one dark figure behind the glass: a lobby with someone at the desk
    c.fill(&Path::rect(cx - dw + 12.0, dy0 + 6.0 + gl - 46.0, dw * 2.0 - 24.0, 8.0), &Paint::solid(with_a(hex("#6b6049", 1.0), 0.60)));
    c.fill(&spline_closed(&[
        (cx + 10.0, dy0 + 6.0 + gl - 42.0), (cx + 34.0, dy0 + 6.0 + gl - 42.0),
        (cx + 38.0, dy0 + 6.0 + gl - 6.0), (cx + 6.0, dy0 + 6.0 + gl - 6.0),
    ]), &Paint::solid(with_a(hex("#4a4238", 1.0), 0.55)));
    // the two leaves, the meeting stile, the lock rail and the kick plate
    c.fill(&Path::rect(cx - 4.0, dy0, 8.0, dy1 - dy0), &Paint::solid(hex("#8d8478", 1.0)));
    c.fill(&Path::rect(cx - dw, dy0 + gl + 8.0, dw * 2.0, 6.0), &Paint::solid(hex("#8d8478", 1.0)));
    c.fill(&Path::rect(cx - dw, dy1 - 34.0, dw * 2.0, 30.0), &Paint::solid(hex("#6d747a", 1.0)));
    c.fill(&Path::rect(cx - dw, dy1 - 34.0, dw * 2.0, 3.0), &Paint::solid(with_a(hex("#b8bdc2", 1.0), 0.55)));
    // the handles: two, back to back at the meeting stile
    for sgn in [-1.0f32, 1.0] {
        c.fill(&Path::rect(cx + sgn * 6.0 - (if sgn > 0.0 { 0.0 } else { 14.0 }), dy0 + gl + 26.0, 14.0, 6.0), &Paint::solid(hex("#d8d2c2", 1.0)));
        c.fill(&Path::rect(cx + sgn * 6.0 - (if sgn > 0.0 { 0.0 } else { 8.0 }), dy0 + gl + 18.0, 8.0, 26.0), &Paint::solid(hex("#b7b1a2", 1.0)));
    }
    // the threshold: a stone sill across the foot of the opening, lit on its tread
    c.fill(&Path::rect(cx - hw + 8.0, dy1, hw * 2.0 - 16.0, 12.0), &Paint::solid(hex("#e2d9c6", 1.0)));
    c.fill(&Path::rect(cx - hw + 8.0, dy1 + 12.0, hw * 2.0 - 16.0, 5.0), &Paint::solid(with_a(joint, 0.45)));
    // the steps come out of the opening: four treads, each wider and lower than the last
    for k in 0..4 {
        let w = hw * 2.0 - 6.0 + k as f32 * 36.0;
        let y = gy + k as f32 * 27.0;
        c.fill(&Path::rect(cx - w / 2.0, y, w, 27.0), &Paint::solid(if k % 2 == 0 { stone_lt } else { stone }));
        c.fill(&Path::rect(cx - w / 2.0, y, w, 6.0), &Paint::solid(with_a(hex("#f2ebde", 1.0), 0.55)));
        c.fill(&Path::rect(cx - w / 2.0, y + 23.0, w, 4.0), &Paint::solid(with_a(joint, 0.38)));
        // the ends of each step are in shadow, which is what gives the flight its sides
        c.fill(&Path::rect(cx - w / 2.0, y, 12.0, 27.0), &Paint::solid(with_a(joint, 0.18)));
        c.fill(&Path::rect(cx + w / 2.0 - 12.0, y, 12.0, 27.0), &Paint::solid(with_a(joint, 0.18)));
    }
    // the canopy: fixed to the wall above the opening, and its shadow falls up the wall
    c.fill(&Path::rect(cx - hw - 24.0, oy - 44.0, hw * 2.0 + 48.0, 32.0), &Paint::solid(stone_lt));
    c.fill(&Path::rect(cx - hw - 24.0, oy - 12.0, hw * 2.0 + 48.0, 12.0), &Paint::solid(with_a(joint, 0.55)));
    c.fill(&Path::rect(cx - hw - 24.0, oy - 44.0, hw * 2.0 + 48.0, 6.0), &Paint::solid(with_a(hex("#f8f2e6", 1.0), 0.92)));
    c.fill(&Path::rect(cx - hw - 18.0, oy - 98.0, hw * 2.0 + 36.0, 54.0), &Paint::linear(
        (0.0, oy - 98.0), (0.0, oy - 44.0),
        vec![with_a(hex("#4a4238", 1.0), 0.0), with_a(hex("#4a4238", 1.0), 0.32)],
    ));
    // the sign: a panel recessed into the wall above the canopy
    c.fill(&Path::rect(cx - 150.0, oy - 198.0, 300.0, 80.0), &Paint::solid(with_a(joint, 0.38)));
    c.fill(&Path::rect(cx - 143.0, oy - 191.0, 286.0, 66.0), &Paint::linear(
        (cx - 143.0, oy - 191.0), (cx + 143.0, oy - 125.0), vec![hex("#3d5466", 1.0), hex("#243a48", 1.0)],
    ));
    c.fill(&Path::rect(cx - 143.0, oy - 191.0, 286.0, 5.0), &Paint::solid(with_a(hex("#93aab9", 1.0), 0.45)));
    for k in 0..3 {
        let x = cx - 104.0 + k as f32 * 74.0;
        c.fill(&Path::rect(x, oy - 174.0, 56.0, 21.0), &Paint::solid(with_a(hex("#dbe5ec", 1.0), 0.88)));
    }
    // ---- the left of the facade, which was dying: a glazed notice case, a bench, and a bay with
    // its light on. Three things, all of them things a police station has.
    // the notice case: a frame, a sheet of notices behind glass, and a lit reflection across it
    let nx = 150.0;
    let ny = 940.0;
    c.fill(&Path::rect(nx - 10.0, ny - 10.0, 200.0, 268.0), &Paint::solid(hex("#6f6a5e", 1.0)));
    c.fill(&Path::rect(nx, ny, 180.0, 248.0), &Paint::linear(
        (nx, ny), (nx + 180.0, ny + 248.0), vec![hex("#3f4a52", 1.0), hex("#6d7b85", 1.0)],
    ));
    for (dx, dy, w, h) in [(10.0f32, 14.0f32, 74.0f32, 96.0f32), (96.0, 14.0, 74.0, 60.0), (10.0, 122.0, 74.0, 60.0), (96.0, 84.0, 74.0, 98.0)] {
        c.fill(&Path::rect(nx + dx, ny + dy, w, h), &Paint::solid(with_a(hex("#e7e3d6", 1.0), 0.90)));
        c.fill(&Path::rect(nx + dx + 6.0, ny + dy + 8.0, w - 12.0, 5.0), &Paint::solid(with_a(hex("#6b6a62", 1.0), 0.55)));
        c.fill(&Path::rect(nx + dx + 6.0, ny + dy + 18.0, w - 20.0, 4.0), &Paint::solid(with_a(hex("#6b6a62", 1.0), 0.40)));
    }
    c.fill(&spline_closed(&[(nx, ny), (nx + 96.0, ny), (nx + 40.0, ny + 248.0), (nx, ny + 248.0)]), &Paint::solid(with_a(hex("#cfdde6", 1.0), 0.16)));
    // the bench under the left window
    let bx = 120.0;
    let by = 1706.0;
    for sx in [0.0f32, 150.0] {
        c.fill(&Path::rect(bx + sx, by, 10.0, 52.0), &Paint::solid(hex("#4c4a44", 1.0)));
    }
    c.fill(&Path::rect(bx - 6.0, by, 172.0, 12.0), &Paint::linear((0.0, by), (0.0, by + 12.0), vec![hex("#9a8f7c", 1.0), hex("#6d6455", 1.0)]));
    c.fill(&Path::rect(bx - 6.0, by - 34.0, 172.0, 10.0), &Paint::solid(hex("#8a8170", 1.0)));
    for sx in [6.0f32, 152.0] {
        c.fill(&Path::rect(bx + sx, by - 34.0, 8.0, 34.0), &Paint::solid(hex("#4c4a44", 1.0)));
    }
    // the bay on the left with its light on: a warm interior behind the glass
    c.fill(&Path::rect(96.0, 580.0, 158.0, 200.0), &Paint::linear(
        (96.0, 580.0), (254.0, 780.0), vec![hex("#8a7a58", 1.0), hex("#5d5342", 1.0)],
    ));
    c.fill(&Path::rect(104.0, 588.0, 142.0, 184.0), &Paint::solid(with_a(hex("#f0d9a4", 1.0), 0.42)));
    c.fill(&Path::rect(96.0 + 79.0 - 4.0, 580.0, 8.0, 200.0), &Paint::solid(hex("#eae2d3", 1.0)));
    c.fill(&Path::rect(96.0, 580.0 + 92.0, 158.0, 7.0), &Paint::solid(hex("#eae2d3", 1.0)));
    c.fill(&Path::rect(96.0 - 17.0, 580.0 + 205.0, 158.0 + 34.0, 17.0), &Paint::solid(stone_lt));
    // the downpipe and its brackets
    c.fill(&Path::rect(1002.0, 494.0, 17.0, 666.0), &Paint::linear((1002.0, 494.0), (1019.0, 494.0), vec![hex("#b6bcc0", 1.0), hex("#7d8388", 1.0)]));
    for k in 0..6 {
        c.fill(&Path::rect(996.0, 560.0 + k as f32 * 190.0, 29.0, 9.0), &Paint::solid(hex("#6f7479", 1.0)));
    }
    // ---- street level: pavement, bollards, a lamp, and a car at the kerb
    cam.apply(c, 0.75);
    c.fill(&Path::rect(-300.0, 1756.0, w0 + 600.0, 280.0), &Paint::linear(
        (0.0, 1756.0), (0.0, 1980.0),
        vec![hex("#bdb6a8", 1.0), hex("#948d80", 1.0)],
    ));
    for k in 0..6 {
        c.fill(&Path::rect(-300.0, 1776.0 + k as f32 * 38.0, w0 + 600.0, 2.0), &Paint::solid(with_a(joint, 0.30)));
    }
    // the pavement's edge and the kerb
    c.fill(&Path::rect(-300.0, 1744.0, w0 + 600.0, 14.0), &Paint::solid(hex("#cfc8b9", 1.0)));
    // bollards: three, with a lit side and a shadow at the base
    for bx in [180.0f32, 420.0, 900.0] {
        c.fill(&Path::rect(bx, 1640.0, 26.0, 120.0), &Paint::linear((bx, 1640.0), (bx + 26.0, 1640.0), vec![hex("#3f464d", 1.0), hex("#232a30", 1.0)]));
        c.fill(&ellipse(bx + 13.0, 1636.0, 15.0, 9.0), &Paint::solid(hex("#4a5259", 1.0)));
        c.fill(&ellipse(bx + 13.0, 1762.0, 24.0, 7.0), &Paint::solid(with_a(hex("#3a3630", 1.0), 0.45)));
    }
    // the lamp: the one warm thing, and the reason the pavement has a gradient
    c.fill(&Path::rect(300.0, 1200.0, 9.0, 560.0), &Paint::solid(hex("#2f353b", 1.0)));
    c.fill(&spline_closed(&[(288.0, 1196.0), (322.0, 1196.0), (318.0, 1214.0), (292.0, 1214.0)]), &Paint::solid(hex("#2f353b", 1.0)));
    c.fill(&Path::circle(305.0, 1218.0, 13.0), &Paint::solid([1.0, 0.93, 0.74, 1.0]));
    c.fill(&Path::circle(305.0, 1222.0, 130.0), &Paint::radial((305.0, 1222.0), 10.0, 130.0, vec![[1.0, 0.90, 0.66, 0.22], [1.0, 0.90, 0.66, 0.0]]));
    // a car at the kerb, cropped by the frame edge: one object that is not architecture
    let car = spline_closed(&[
        (-120.0, 1798.0), (-70.0, 1758.0), (60.0, 1748.0), (150.0, 1762.0), (196.0, 1798.0), (196.0, 1832.0), (-120.0, 1832.0),
    ]);
    c.fill(&car, &Paint::linear((-120.0, 1750.0), (-120.0, 1832.0), vec![hex("#4c5a66", 1.0), hex("#2c363e", 1.0)]));
    c.fill(&spline_closed(&[(-44.0, 1792.0), (8.0, 1762.0), (96.0, 1758.0), (128.0, 1792.0)]), &Paint::solid(with_a(hex("#8fa3b0", 1.0), 0.55)));
    for wx in [10.0f32, 150.0] {
        c.fill(&Path::circle(wx, 1832.0, 26.0), &Paint::solid(hex("#20262b", 1.0)));
        c.fill(&Path::circle(wx, 1832.0, 11.0), &Paint::solid(hex("#7b828a", 1.0)));
    }
    let _ = t;
}

// ---------------------------------------------------------------- the frame the scene is drawn in
/// What the scene is being drawn into. The vertical stage is the authored world (1080 x 1920) and it
/// is what every number below was measured in; a landscape frame is not that world with more room at
/// the sides, it is its own composition, so the wide versions place their own anchors.
pub struct Stage { pub w: f32, pub h: f32 }
impl Stage {
    fn of(c: &Canvas) -> Stage { let (w, h) = c.size(); Stage { w: w as f32, h: h as f32 } }
    /// true when the frame is wider than the authored 9:16 stage, i.e. it needs its own composition
    fn wide(&self) -> bool { self.w / self.h > 0.75 }
    /// the scale an object keeps across frames: its size relative to the frame's height
    fn k(&self) -> f32 { self.h / 1080.0 }
}

// ---------------------------------------------------------------- the station, landscape
/// The same building composed for 16:9. The facade runs the full width with seven bays instead of
/// four, the entrance moves to 0.30 so the door leads the eye into the frame, the right third stays
/// open - that is where the person stands - and the pavement runs to both edges with the car cropped
/// by the right one. Nothing is stretched: the bays keep the width they have in the vertical.
fn station_day_wide(c: &mut Canvas, cam: &Cam, t: f32, st: &Stage) {
    let (w, h) = (st.w, st.h);
    let k = st.k();
    let ground = 0.862 * h;
    let top = 0.235 * h;
    let stone = hex("#c9bda9", 1.0);
    let stone_dk = hex("#a2937d", 1.0);
    let stone_lt = hex("#e4d9c6", 1.0);
    let joint = hex("#6b6055", 1.0);

    // ---- sky: a band above the cornice, not a field
    layer(c, cam, 0.0);
    c.fill(&Path::rect(-0.5 * w, -0.5 * h, w * 2.0, h * 2.2), &Paint::linear(
        (0.0, -0.25 * h), (0.0, 0.60 * h),
        vec![hex("#6b93bb", 1.0), hex("#a9c0d2", 1.0), hex("#d9d6c8", 1.0)],
    ));
    cloud(c, w * 0.10, 0.108 * h, 560.0 * k, 128.0 * k, hex("#fbfcfd", 1.0), hex("#bcc9d5", 1.0));
    cloud(c, w * 0.70, 0.088 * h, 430.0 * k, 100.0 * k, hex("#f7fafc", 1.0), hex("#b6c2d0", 1.0));
    cloud(c, w * 0.93, 0.150 * h, 300.0 * k, 78.0 * k, hex("#f4f8fb", 1.0), hex("#bcc9d5", 1.0));

    // ---- the facade, full width
    layer(c, cam, 0.45);
    let bay = 240.0 * k;                       // the bay pitch the vertical uses
    let bays = (w / bay).ceil() as i32 + 1;
    c.fill(&Path::rect(-0.1 * w, top, w * 1.2, ground - top + 30.0 * k), &Paint::linear(
        (0.0, top), (w, top), vec![stone_lt, stone, stone_dk],
    ));
    // the cornice, three stepped bands, each with its shadow line
    for (dy, dh, col) in [(-18.0f32, 34.0f32, stone_lt), (16.0, 20.0, stone), (36.0, 12.0, stone_dk)] {
        c.fill(&Path::rect(-0.1 * w, top + dy * k, w * 1.2, dh * k), &Paint::solid(col));
        c.fill(&Path::rect(-0.1 * w, top + (dy + dh - 4.0) * k, w * 1.2, 4.0 * k), &Paint::solid(with_a(joint, 0.45)));
    }
    // the ground floor is heavier, and the string course divides it
    let string_y = 0.60 * h;
    c.fill(&Path::rect(-0.1 * w, string_y + 8.0 * k, w * 1.2, ground - string_y), &Paint::linear(
        (0.0, string_y), (w, string_y), vec![mixc(stone_lt, stone, 0.4), stone, mixc(stone, stone_dk, 0.6)],
    ));
    for kk in 0..5 {
        let y = string_y + 22.0 * k + kk as f32 * 46.0 * k;
        c.fill(&Path::rect(-0.1 * w, y, w * 1.2, 4.0 * k), &Paint::solid(with_a(joint, 0.28)));
        c.fill(&Path::rect(-0.1 * w, y + 4.0 * k, w * 1.2, 2.0 * k), &Paint::solid(with_a(stone_lt, 0.30)));
    }
    c.fill(&Path::rect(-0.1 * w, string_y - 14.0 * k, w * 1.2, 14.0 * k), &Paint::solid(stone_lt));
    c.fill(&Path::rect(-0.1 * w, string_y, w * 1.2, 8.0 * k), &Paint::solid(with_a(joint, 0.40)));

    // pilasters between the bays, capitals and bases
    for i in 0..=bays {
        let x = i as f32 * bay;
        c.fill(&Path::rect(x, top + 44.0 * k, 24.0 * k, string_y - top - 52.0 * k), &Paint::linear(
            (x, top), (x + 24.0 * k, top), vec![stone_lt, stone, stone_dk],
        ));
        c.fill(&Path::rect(x + 24.0 * k, top + 44.0 * k, 5.0 * k, string_y - top - 52.0 * k), &Paint::solid(with_a(joint, 0.26)));
        c.fill(&Path::rect(x - 6.0 * k, top + 44.0 * k, 36.0 * k, 14.0 * k), &Paint::solid(stone_lt));
        c.fill(&Path::rect(x - 6.0 * k, string_y - 26.0 * k, 36.0 * k, 16.0 * k), &Paint::solid(stone_dk));
    }

    // ---- the ground floor: a run of tall windows with stone surrounds, a plinth under them and a
    // shadow where the string course throws down the wall. Left blank it was the emptiest band in the
    // frame, and it is at eye level.
    for i in 0..bays {
        let x = i as f32 * bay + 44.0 * k;
        let ww = 156.0 * k;
        let y = string_y + 46.0 * k;
        let wh = (ground - 70.0 * k) - y;
        if wh < 40.0 * k { continue; }
        c.fill(&Path::rect(x - 12.0 * k, y - 12.0 * k, ww + 24.0 * k, wh + 24.0 * k), &Paint::solid(stone_lt));
        c.fill(&Path::rect(x - 12.0 * k, y - 12.0 * k, ww + 24.0 * k, 5.0 * k), &Paint::solid(with_a(hex("#f8f2e6", 1.0), 0.75)));
        c.fill(&Path::rect(x - 16.0 * k, y + wh + 10.0 * k, ww + 32.0 * k, 6.0 * k), &Paint::solid(with_a(joint, 0.30)));
        c.fill(&Path::rect(x, y, ww, wh), &Paint::linear(
            (x, y), (x + ww * 0.6, y + wh),
            vec![hex("#3b444c", 1.0), hex("#5b6770", 1.0), hex("#7f8d96", 1.0)],
        ));
        c.fill(&Path::rect(x + 8.0 * k, y + wh * 0.46, ww - 16.0 * k, wh * 0.20), &Paint::solid(with_a(hex("#e8dcc0", 1.0), 0.30)));
        c.fill(&spline_closed(&[
            (x + 5.0 * k, y + 5.0 * k), (x + ww * 0.58, y + 5.0 * k),
            (x + ww * 0.26, y + wh * 0.42), (x + 5.0 * k, y + wh * 0.34),
        ]), &Paint::solid(with_a(hex("#cfdde6", 1.0), 0.28)));
        c.fill(&Path::rect(x + ww * 0.5 - 3.0 * k, y, 6.0 * k, wh), &Paint::solid(hex("#d8d2c2", 1.0)));
        c.fill(&Path::rect(x, y + wh * 0.42, ww, 5.0 * k), &Paint::solid(hex("#d8d2c2", 1.0)));
        c.fill(&Path::rect(x - 16.0 * k, y + wh + 4.0 * k, ww + 32.0 * k, 10.0 * k), &Paint::solid(stone_lt));
    }
    c.fill(&Path::rect(-0.1 * w, ground - 44.0 * k, w * 1.2, 44.0 * k), &Paint::solid(mixc(stone, stone_dk, 0.55)));
    c.fill(&Path::rect(-0.1 * w, ground - 44.0 * k, w * 1.2, 6.0 * k), &Paint::solid(with_a(hex("#efe6d4", 1.0), 0.55)));
    c.fill(&Path::rect(-0.1 * w, string_y + 8.0 * k, w * 1.2, 34.0 * k), &Paint::linear(
        (0.0, string_y + 8.0 * k), (0.0, string_y + 42.0 * k),
        vec![with_a(hex("#3a3226", 1.0), 0.30), with_a(hex("#3a3226", 1.0), 0.0)],
    ));

    // ---- the upper windows: two rows across every bay, each with reveal, reflection, mullion, sill
    for row in 0..2u32 {
        for i in 0..bays {
            let x = i as f32 * bay + 52.0 * k;
            let y = top + (70.0 + row as f32 * 176.0) * k;
            let ww = 140.0 * k;
            let wh = 138.0 * k;
            c.fill(&Path::rect(x - 10.0 * k, y - 10.0 * k, ww + 20.0 * k, wh + 20.0 * k), &Paint::solid(hex("#b0a48f", 1.0)));
            c.fill(&Path::rect(x, y, ww, wh), &Paint::linear(
                (x, y), (x + ww * 0.7, y + wh),
                vec![hex("#4a5b68", 1.0), hex("#7d8f9c", 1.0), hex("#a9bcc6", 1.0)],
            ));
            c.fill(&spline_closed(&[
                (x + 5.0 * k, y + 5.0 * k), (x + ww * 0.62, y + 5.0 * k),
                (x + ww * 0.30, y + wh * 0.46), (x + 5.0 * k, y + wh * 0.40),
            ]), &Paint::solid(with_a(hex("#dbe8ef", 1.0), 0.50)));
            let kind = (row * 5 + i as u32) % 4;
            if kind == 0 {
                c.fill(&Path::rect(x + 9.0 * k, y + wh * 0.52, ww - 18.0 * k, wh * 0.44), &Paint::solid(with_a(hex("#6f6659", 1.0), 0.45)));
            } else if kind == 1 {
                c.fill(&Path::rect(x + 7.0 * k, y + 7.0 * k, ww - 14.0 * k, wh * 0.34), &Paint::solid(with_a(hex("#d8d2c0", 1.0), 0.65)));
                for b in 0..5 {
                    c.fill(&Path::rect(x + 7.0 * k, y + 7.0 * k + b as f32 * wh * 0.068, ww - 14.0 * k, 3.0 * k), &Paint::solid(with_a(hex("#8d8474", 1.0), 0.30)));
                }
            } else if kind == 2 {
                c.fill(&ellipse(x + ww * 0.62, y + wh * 0.34, 22.0 * k, 15.0 * k), &Paint::solid(with_a(hex("#f3e2b4", 1.0), 0.55)));
                c.fill(&Path::rect(x + 7.0 * k, y + wh * 0.66, ww - 14.0 * k, wh * 0.30), &Paint::solid(with_a(hex("#4a4238", 1.0), 0.40)));
            } else {
                c.fill(&Path::rect(x + 10.0 * k, y + wh * 0.30, ww - 20.0 * k, wh * 0.62), &Paint::solid(with_a(hex("#2f3a42", 1.0), 0.30)));
            }
            c.fill(&Path::rect(x + ww / 2.0 - 3.0 * k, y, 6.0 * k, wh), &Paint::solid(hex("#eae2d3", 1.0)));
            c.fill(&Path::rect(x, y + wh * 0.46, ww, 5.0 * k), &Paint::solid(hex("#eae2d3", 1.0)));
            c.fill(&Path::rect(x - 14.0 * k, y + wh + 5.0 * k, ww + 28.0 * k, 13.0 * k), &Paint::solid(stone_lt));
            c.fill(&Path::rect(x - 14.0 * k, y + wh + 18.0 * k, ww + 28.0 * k, 9.0 * k), &Paint::solid(with_a(joint, 0.26)));
        }
    }

    // ---- the entrance, left of centre so the door leads the frame
    let cx = 0.295 * w;
    let hw = 92.0 * k;
    let oy = 0.600 * h + 40.0 * k;
    let gy = ground - 46.0 * k;
    c.fill(&Path::rect(cx - hw, oy, hw * 2.0, gy - oy), &Paint::linear(
        (cx - hw, oy), (cx + hw, oy), vec![hex("#5e5c56", 1.0), hex("#403f3b", 1.0)],
    ));
    c.fill(&Path::rect(cx - hw, oy, 30.0 * k, gy - oy), &Paint::linear(
        (cx - hw, oy), (cx - hw + 30.0 * k, oy), vec![hex("#8a8375", 1.0), hex("#4b473f", 1.0)],
    ));
    c.fill(&Path::rect(cx + hw - 30.0 * k, oy, 30.0 * k, gy - oy), &Paint::linear(
        (cx + hw - 30.0 * k, oy), (cx + hw, oy), vec![hex("#4b473f", 1.0), hex("#8a8375", 1.0)],
    ));
    c.fill(&Path::rect(cx - hw, oy, hw * 2.0, 26.0 * k), &Paint::linear(
        (0.0, oy), (0.0, oy + 26.0 * k), vec![hex("#2d2e2b", 1.0), hex("#575651", 1.0)],
    ));
    // the door and its lit lobby
    let dw = 60.0 * k;
    let dy0 = oy + 30.0 * k;
    let dy1 = gy - 6.0 * k;
    c.fill(&Path::rect(cx - dw - 4.0 * k, dy0 - 4.0 * k, dw * 2.0 + 8.0 * k, dy1 - dy0 + 4.0 * k), &Paint::solid(hex("#7d7566", 1.0)));
    c.fill(&Path::rect(cx - dw, dy0, dw * 2.0, dy1 - dy0), &Paint::linear(
        (cx - dw, dy0), (cx + dw, dy1), vec![hex("#2f383f", 1.0), hex("#4b5862", 1.0)],
    ));
    let gl = (dy1 - dy0) * 0.46;
    c.fill(&Path::rect(cx - dw + 5.0 * k, dy0 + 6.0 * k, dw * 2.0 - 10.0 * k, gl), &Paint::linear(
        (0.0, dy0 + 6.0 * k), (0.0, dy0 + 6.0 * k + gl),
        vec![hex("#e8dcc0", 1.0), hex("#c9b993", 1.0), hex("#8d8264", 1.0)],
    ));
    c.fill(&Path::rect(cx - dw + 5.0 * k, dy0 + 6.0 * k, dw * 2.0 - 10.0 * k, 8.0 * k), &Paint::solid(hex("#f4ecd8", 1.0)));
    c.fill(&spline_closed(&[
        (cx + 8.0 * k, dy0 + 6.0 * k + gl - 34.0 * k), (cx + 30.0 * k, dy0 + 6.0 * k + gl - 34.0 * k),
        (cx + 34.0 * k, dy0 + 6.0 * k + gl - 4.0 * k), (cx + 4.0 * k, dy0 + 6.0 * k + gl - 4.0 * k),
    ]), &Paint::solid(with_a(hex("#4a4238", 1.0), 0.55)));
    c.fill(&Path::rect(cx - 4.0 * k, dy0, 8.0 * k, dy1 - dy0), &Paint::solid(hex("#8d8478", 1.0)));
    c.fill(&Path::rect(cx - dw, dy1 - 30.0 * k, dw * 2.0, 26.0 * k), &Paint::solid(hex("#6d747a", 1.0)));
    c.fill(&Path::rect(cx - hw + 8.0 * k, dy1, hw * 2.0 - 16.0 * k, 10.0 * k), &Paint::solid(hex("#e2d9c6", 1.0)));
    // the steps, wider and lower than the last
    for s in 0..4 {
        let sw = hw * 2.0 - 6.0 * k + s as f32 * 34.0 * k;
        let y = gy + s as f32 * 22.0 * k;
        c.fill(&Path::rect(cx - sw / 2.0, y, sw, 22.0 * k), &Paint::solid(if s % 2 == 0 { stone_lt } else { stone }));
        c.fill(&Path::rect(cx - sw / 2.0, y, sw, 5.0 * k), &Paint::solid(with_a(hex("#f2ebde", 1.0), 0.55)));
        c.fill(&Path::rect(cx - sw / 2.0, y + 19.0 * k, sw, 3.0 * k), &Paint::solid(with_a(joint, 0.38)));
    }
    // the canopy, and its shadow thrown up the wall
    c.fill(&Path::rect(cx - hw - 22.0 * k, oy - 40.0 * k, hw * 2.0 + 44.0 * k, 28.0 * k), &Paint::solid(stone_lt));
    c.fill(&Path::rect(cx - hw - 22.0 * k, oy - 12.0 * k, hw * 2.0 + 44.0 * k, 12.0 * k), &Paint::solid(with_a(joint, 0.55)));
    c.fill(&Path::rect(cx - hw - 16.0 * k, oy - 88.0 * k, hw * 2.0 + 32.0 * k, 48.0 * k), &Paint::linear(
        (0.0, oy - 88.0 * k), (0.0, oy - 40.0 * k),
        vec![with_a(hex("#4a4238", 1.0), 0.0), with_a(hex("#4a4238", 1.0), 0.32)],
    ));
    // the sign band above the canopy
    c.fill(&Path::rect(cx - 140.0 * k, oy - 178.0 * k, 280.0 * k, 74.0 * k), &Paint::solid(with_a(joint, 0.38)));
    c.fill(&Path::rect(cx - 134.0 * k, oy - 172.0 * k, 268.0 * k, 62.0 * k), &Paint::linear(
        (cx - 134.0 * k, oy - 172.0 * k), (cx + 134.0 * k, oy - 110.0 * k), vec![hex("#3d5466", 1.0), hex("#243a48", 1.0)],
    ));
    for i in 0..3 {
        let x = cx - 98.0 * k + i as f32 * 70.0 * k;
        c.fill(&Path::rect(x, oy - 158.0 * k, 52.0 * k, 20.0 * k), &Paint::solid(with_a(hex("#dbe5ec", 1.0), 0.88)));
    }

    // ---- the left of the facade: the notice case, the bench under the first bay
    let nx = 0.075 * w;
    let ny = 0.640 * h;
    c.fill(&Path::rect(nx - 10.0 * k, ny - 10.0 * k, 190.0 * k, 250.0 * k), &Paint::solid(hex("#6f6a5e", 1.0)));
    c.fill(&Path::rect(nx, ny, 170.0 * k, 230.0 * k), &Paint::linear(
        (nx, ny), (nx + 170.0 * k, ny + 230.0 * k), vec![hex("#3f4a52", 1.0), hex("#6d7b85", 1.0)],
    ));
    for (dx, dy, ww, hh) in [(10.0f32, 14.0f32, 70.0f32, 88.0f32), (90.0, 14.0, 70.0, 56.0), (10.0, 114.0, 70.0, 56.0), (90.0, 80.0, 70.0, 90.0)] {
        c.fill(&Path::rect(nx + dx * k, ny + dy * k, ww * k, hh * k), &Paint::solid(with_a(hex("#e7e3d6", 1.0), 0.90)));
        c.fill(&Path::rect(nx + (dx + 6.0) * k, ny + (dy + 8.0) * k, (ww - 12.0) * k, 4.0 * k), &Paint::solid(with_a(hex("#6b6a62", 1.0), 0.55)));
        c.fill(&Path::rect(nx + (dx + 6.0) * k, ny + (dy + 17.0) * k, (ww - 20.0) * k, 3.0 * k), &Paint::solid(with_a(hex("#6b6a62", 1.0), 0.40)));
    }
    c.fill(&spline_closed(&[
        (nx, ny), (nx + 90.0 * k, ny), (nx + 38.0 * k, ny + 230.0 * k), (nx, ny + 230.0 * k),
    ]), &Paint::solid(with_a(hex("#cfdde6", 1.0), 0.16)));
    // the bench
    let bx = 0.048 * w;
    let by = ground - 34.0 * k;
    for sx in [0.0f32, 142.0] {
        c.fill(&Path::rect(bx + sx * k, by, 10.0 * k, 46.0 * k), &Paint::solid(hex("#4c4a44", 1.0)));
    }
    c.fill(&Path::rect(bx - 6.0 * k, by, 162.0 * k, 11.0 * k), &Paint::linear(
        (0.0, by), (0.0, by + 11.0 * k), vec![hex("#9a8f7c", 1.0), hex("#6d6455", 1.0)],
    ));
    c.fill(&Path::rect(bx - 6.0 * k, by - 30.0 * k, 162.0 * k, 9.0 * k), &Paint::solid(hex("#8a8170", 1.0)));
    for sx in [6.0f32, 144.0] {
        c.fill(&Path::rect(bx + sx * k, by - 30.0 * k, 7.0 * k, 30.0 * k), &Paint::solid(hex("#4c4a44", 1.0)));
    }
    // the downpipe at the far right, so the facade ends rather than stops
    let px = 0.965 * w;
    c.fill(&Path::rect(px, top + 40.0 * k, 15.0 * k, string_y - top - 48.0 * k), &Paint::linear(
        (px, top), (px + 15.0 * k, top), vec![hex("#b6bcc0", 1.0), hex("#7d8388", 1.0)],
    ));
    for i in 0..4 {
        c.fill(&Path::rect(px - 5.0 * k, top + 70.0 * k + i as f32 * 100.0 * k, 25.0 * k, 8.0 * k), &Paint::solid(hex("#6f7479", 1.0)));
    }

    // ---- street level: pavement, kerb, bollards, the lamp, and a car cropped by the right edge
    layer(c, cam, 0.75);
    c.fill(&Path::rect(-0.2 * w, ground, w * 1.4, h - ground + 400.0 * k), &Paint::linear(
        (0.0, ground), (0.0, h + 200.0 * k), vec![hex("#bdb6a8", 1.0), hex("#948d80", 1.0)],
    ));
    for i in 0..5 {
        c.fill(&Path::rect(-0.2 * w, ground + 18.0 * k + i as f32 * 30.0 * k, w * 1.4, 2.0 * k), &Paint::solid(with_a(joint, 0.30)));
    }
    c.fill(&Path::rect(-0.2 * w, ground - 12.0 * k, w * 1.4, 12.0 * k), &Paint::solid(hex("#cfc8b9", 1.0)));
    // the kerb and the roadway at the bottom edge, so the frame ends on a street and not on a field
    let kerb = h - 96.0 * k;
    c.fill(&Path::rect(-0.2 * w, kerb, w * 1.4, 14.0 * k), &Paint::linear(
        (0.0, kerb), (0.0, kerb + 14.0 * k), vec![hex("#d8d2c4", 1.0), hex("#a9a294", 1.0)],
    ));
    c.fill(&Path::rect(-0.2 * w, kerb + 14.0 * k, w * 1.4, h - kerb + 400.0 * k), &Paint::linear(
        (0.0, kerb + 14.0 * k), (0.0, h + 200.0 * k), vec![hex("#6a6d72", 1.0), hex("#4e5157", 1.0)],
    ));
    for bxx in [0.015f32, 0.175, 0.500, 0.845] {
        let bx = bxx * w;
        c.fill(&Path::rect(bx, ground - 110.0 * k, 24.0 * k, 110.0 * k), &Paint::linear(
            (bx, ground), (bx + 24.0 * k, ground), vec![hex("#3f464d", 1.0), hex("#232a30", 1.0)],
        ));
        c.fill(&ellipse(bx + 12.0 * k, ground - 114.0 * k, 14.0 * k, 8.0 * k), &Paint::solid(hex("#4a5259", 1.0)));
        c.fill(&ellipse(bx + 12.0 * k, ground + 2.0 * k, 22.0 * k, 6.0 * k), &Paint::solid(with_a(hex("#3a3630", 1.0), 0.45)));
    }
    // the lamp: the one warm thing, and the reason the pavement has a gradient
    let lx = 0.640 * w;
    c.fill(&Path::rect(lx, ground - 420.0 * k, 9.0 * k, 420.0 * k), &Paint::solid(hex("#2f353b", 1.0)));
    c.fill(&spline_closed(&[
        (lx - 12.0 * k, ground - 424.0 * k), (lx + 22.0 * k, ground - 424.0 * k),
        (lx + 18.0 * k, ground - 406.0 * k), (lx - 8.0 * k, ground - 406.0 * k),
    ]), &Paint::solid(hex("#2f353b", 1.0)));
    c.fill(&Path::circle(lx + 5.0 * k, ground - 402.0 * k, 12.0 * k), &Paint::solid([1.0, 0.93, 0.74, 1.0]));
    c.fill(&Path::circle(lx + 5.0 * k, ground - 398.0 * k, 120.0 * k), &Paint::radial(
        (lx + 5.0 * k, ground - 398.0 * k), 9.0 * k, 120.0 * k,
        vec![[1.0, 0.90, 0.66, 0.18], [1.0, 0.90, 0.66, 0.0]],
    ));
    // a car at the kerb, cropped by the frame edge
    // the foreground: the road darkens toward the camera, and two drains sit at the kerb, so the
    // bottom of the frame carries something instead of ending on flat ground
    c.fill(&Path::rect(-0.2 * w, kerb + 14.0 * k, w * 1.4, h - kerb), &Paint::linear(
        (0.0, kerb + 14.0 * k), (0.0, h),
        vec![with_a(hex("#1b1d20", 1.0), 0.0), with_a(hex("#1b1d20", 1.0), 0.34)],
    ));
    for dx in [0.30f32, 0.72] {
        let x = dx * w;
        c.fill(&Path::rect(x, kerb + 26.0 * k, 0.052 * w, 16.0 * k), &Paint::solid(hex("#33363a", 1.0)));
        for b in 0..5 {
            c.fill(&Path::rect(x + b as f32 * 0.052 * w / 5.0 + 3.0 * k, kerb + 28.0 * k, 4.0 * k, 12.0 * k), &Paint::solid(hex("#20232a", 1.0)));
        }
    }
    // the kerbside stays empty: a car drawn at this camera is cropped by the bottom edge, so its
    // wheels land off-frame and it reads as a shape sunk into the road. The drains and the
    // darkening carry the foreground instead.
    let _ = t;
}

/// Start a layer. The canvas transform persists across fills and `Cam::apply` multiplies onto it, so
/// a generator that applies it eight times draws its last layer at eight times the offset - which is
/// harmless in the vertical frame, where the camera is the identity, and wrong in a wide one.
fn layer(c: &mut Canvas, cam: &Cam, parallax: f32) {
    c.set_xf(Mat::IDENTITY);
    cam.apply(c, parallax);
}

// ---------------------------------------------------------------- the road, landscape
/// The road composed for 16:9. The vertical version puts the horizon high and the road under the
/// figure; here the horizon sits at 0.44 so the sky is a band across the top third, the road runs
/// away to a vanishing point at 0.62 - right of centre, so the left of the frame is open for the
/// figure - and the trees, guardrail and lane dashes are placed along that line rather than
/// repeated across the width.
fn road_day_wide(c: &mut Canvas, cam: &Cam, t: f32, st: &Stage) {
    let (w, h) = (st.w, st.h);
    let k = st.k();
    let hz = 0.44 * h;            // the horizon
    let vpx = 0.620 * w;          // where the road goes

    // ---- sky
    layer(c, cam, 0.0);
    c.fill(&Path::rect(-0.3 * w, -0.4 * h, w * 1.6, h * 1.6), &Paint::linear(
        (0.0, -0.30 * h), (0.0, hz + 0.10 * h),
        vec![hex("#4d76ad", 1.0), hex("#7ea6cb", 1.0), hex("#b6cddd", 1.0), hex("#e3ded0", 1.0)],
    ));
    cloud(c, w * 0.06, 0.10 * h, 620.0 * k, 150.0 * k, hex("#f6f8fa", 1.0), hex("#aebccb", 1.0));
    cloud(c, w * 0.56, 0.045 * h, 460.0 * k, 110.0 * k, hex("#eef3f7", 1.0), hex("#a8b6c6", 1.0));
    cloud(c, w * 0.86, 0.15 * h, 520.0 * k, 120.0 * k, hex("#dde5ee", 1.0), hex("#9fadbf", 1.0));

    // ---- far hills in haze, sitting on the horizon
    layer(c, cam, 0.10);
    let mut hills = Path::new();
    hills.move_to(-0.2 * w, hz + 30.0 * k);
    hills.cubic_to(w * 0.14, hz - 34.0 * k, w * 0.30, hz - 6.0 * k, w * 0.46, hz + 6.0 * k);
    hills.cubic_to(w * 0.62, hz + 20.0 * k, w * 0.80, hz - 40.0 * k, w * 1.2, hz + 4.0 * k);
    hills.line_to(w * 1.2, hz + 90.0 * k);
    hills.line_to(-0.2 * w, hz + 90.0 * k);
    hills.close();
    c.fill(&hills, &Paint::linear((0.0, hz - 40.0 * k), (0.0, hz + 90.0 * k), vec![hex("#93a7b2", 1.0), hex("#b3c0c6", 1.0)]));

    // ---- the field the road runs through: below the horizon the frame is ground, not sky
    // its top edge is a low ridge, not a straight line: a field that ends on a ruled edge reads as
    // a colour boundary, which is the one thing a horizon must never look like
    let mut field = Path::new();
    field.move_to(-0.3 * w, h + 260.0 * k);
    field.line_to(-0.3 * w, hz + 16.0 * k);
    let ridge = [(-0.3f32, 4.0f32), (0.06, -3.0), (0.28, 4.0), (0.52, -6.0), (0.74, 3.0), (0.94, -4.0), (1.3, 4.0)];
    for pair in ridge.windows(2) {
        let (x0, d0) = pair[0];
        let (x1, d1) = pair[1];
        field.cubic_to(
            w * (x0 + (x1 - x0) * 0.35), hz + (d0 - 4.0) * k,
            w * (x0 + (x1 - x0) * 0.65), hz + (d1 - 4.0) * k,
            w * x1, hz + d1 * k,
        );
    }
    field.line_to(w * 1.3, h + 260.0 * k);
    field.close();
    c.fill(&field, &Paint::linear(
        (0.0, hz - 20.0 * k), (0.0, h),
        vec![hex("#9aae74", 1.0), hex("#7e9560", 1.0), hex("#5c7043", 1.0), hex("#465833", 1.0)],
    ));
    // ---- the tree line: two ranks along the horizon, the far one hazier
    layer(c, cam, 0.16);
    let mut x = -40.0 * k;
    let mut i = 0u32;
    while x < w + 40.0 * k {
        if (x - vpx).abs() > 150.0 * k {
            tree(c, x, hz + 14.0 * k, (110.0 + hashf(i * 7 + 3) * 60.0) * k, hex("#7d9179", 1.0), hex("#5d7261", 1.0), hex("#6a6156", 1.0), i * 11);
        }
        x += (96.0 + hashf(i * 5 + 1) * 54.0) * k;
        i += 1;
    }
    layer(c, cam, 0.22);
    x = -70.0 * k;
    i = 0;
    while x < w + 60.0 * k {
        if (x - vpx).abs() > 190.0 * k {
            tree(c, x, hz + 40.0 * k, (140.0 + hashf(i * 7 + 3) * 100.0) * k, hex("#5f7c53", 1.0), hex("#3e5a3b", 1.0), hex("#4a3a2c", 1.0), i * 13);
        }
        x += (110.0 + hashf(i * 9 + 5) * 60.0) * k;
        i += 1;
    }

    // ---- the road: a surface running to the vanishing point
    layer(c, cam, 0.55);
    let mut road = Path::new();
    road.move_to(-0.30 * w, h + 520.0 * k);
    road.line_to(vpx - 24.0 * k, hz + 6.0 * k);
    road.line_to(vpx + 24.0 * k, hz + 6.0 * k);
    road.line_to(w * 1.30, h + 520.0 * k);
    road.close();
    c.fill(&road, &Paint::linear((0.0, hz), (0.0, h), vec![
        hex("#7b7d81", 1.0), hex("#63666b", 1.0), hex("#4b4e54", 1.0), hex("#3f4248", 1.0),
    ]));
    // the crown: the road is highest in the middle, so the light runs down it
    c.fill(&road, &Paint::linear((0.0, hz), (0.0, hz + 0.30 * h), vec![
        with_a(hex("#a2a5a9", 1.0), 0.26), with_a(hex("#a2a5a9", 1.0), 0.0),
    ]));
    // grain: short strokes, denser and longer toward the bottom, which is what carries the depth
    for n in 0..300u32 {
        let f = hashf(n * 3 + 2);
        let depth = f * f;
        let y = hz + 8.0 * k + depth * (h - hz);
        let spread = (y - hz) / (h - hz);
        let cx = vpx + (hashf(n * 3 + 1) - 0.5) * (w * 0.30 + spread * w * 1.10);
        let len = (4.0 + hashf(n * 3 + 3) * 18.0) * k * (0.4 + spread);
        let mut g = Path::new();
        g.move_to(cx, y);
        g.line_to(cx + len, y + len * 0.16);
        c.stroke(&g, (0.8 + hashf(n * 7 + 2) * 1.8) * k, &Paint::solid(with_a(
            if hashf(n * 5 + 7) > 0.5 { hex("#33363b", 1.0) } else { hex("#9a9da2", 1.0) },
            0.10 + hashf(n * 11 + 3) * 0.16,
        )));
    }
    // the centre line, dashes converging on the vanishing point
    for (off, alpha) in [(-0.012f32, 0.90f32), (0.115, 0.78)] {
        for d in 0..9 {
            let f = d as f32 / 9.0;
            let g0 = 0.06 + f * 0.92;
            // the paint stops short of the foreground: a dash landing on the line where a figure
            // stands reads as a hole in the asphalt under the shoes, not as a lane marking
            if g0 > 0.855 { continue; }
            let g1 = (g0 + 0.055 * (1.0 - f * 0.6)).min(0.855);
            let lane_x = |g: f32| vpx + off * w * (1.0 - g) + (off * w * 0.10) * g;
            let y0 = hz + g0 * g0 * (h - hz) * 1.02;
            let y1 = hz + g1 * g1 * (h - hz) * 1.02;
            let wd = (3.0 + g0 * 26.0) * k;
            let mut dash = Path::new();
            dash.move_to(lane_x(g0) - wd * 0.5, y0);
            dash.line_to(lane_x(g0) + wd * 0.5, y0);
            dash.line_to(lane_x(g1) + wd * 0.62, y1);
            dash.line_to(lane_x(g1) - wd * 0.62, y1);
            dash.close();
            c.fill(&dash, &Paint::solid(with_a(hex("#efe9d2", 1.0), alpha - f * 0.30)));
        }
    }
    // the verge's shadow where the asphalt meets the grass
    c.fill(&Path::rect(-0.2 * w, hz - 2.0 * k, w * 1.4, 16.0 * k), &Paint::linear(
        (0.0, hz - 2.0 * k), (0.0, hz + 14.0 * k),
        vec![with_a(hex("#26292e", 1.0), 0.42), with_a(hex("#26292e", 1.0), 0.0)],
    ));

    // ---- the shade the asphalt throws on the grass along its left edge
    layer(c, cam, 0.55);
    let mut verge = Path::new();
    verge.move_to(-0.30 * w, h + 60.0 * k);
    verge.line_to(vpx - 24.0 * k, hz + 6.0 * k);
    verge.line_to(vpx - 24.0 * k - 40.0 * k, hz + 6.0 * k);
    verge.line_to(-0.30 * w - 60.0 * k, h + 60.0 * k);
    verge.close();
    c.fill(&verge, &Paint::solid(with_a(hex("#26292e", 1.0), 0.18)));
    // the grass grows along the road's own left edge: every tuft is placed on that line and pushed
    // out from it, so nothing stands in the asphalt
    let edge_y0 = hz + 6.0 * k;
    let edge_x0 = vpx - 24.0 * k;
    for n in 0..120u32 {
        let f = hashf(n * 3 + 1);
        let cy = edge_y0 + f * f * (h + 40.0 * k - edge_y0);
        let g = (cy - edge_y0) / ((h + 40.0 * k) - edge_y0);
        let cx = edge_x0 + g * (-0.30 * w - edge_x0) - (5.0 + 30.0 * g) * k;
        let tall = (10.0 + hashf(n * 3 + 3) * 22.0) * k;
        for b in 0..4u32 {
            let lean = (hashf(n * 13 + b) - 0.5) * 0.9;
            let hh = tall * (0.55 + hashf(n * 17 + b) * 0.65);
            let bx = cx + b as f32 * 2.2 * k - 3.0 * k;
            let mut g = Path::new();
            g.move_to(bx, cy);
            g.cubic_to(bx + lean * 5.0 * k, cy - hh * 0.5, bx + lean * 9.0 * k, cy - hh * 0.8, bx + lean * 13.0 * k, cy - hh);
            c.stroke(&g, 1.7 * k, &Paint::solid(with_a(
                if b % 2 == 0 { hex("#9cb066", 1.0) } else { hex("#4b5e34", 1.0) }, 0.9,
            )));
        }
    }

    // ---- the guardrail on the left, running to the vanishing point
    layer(c, cam, 0.85);
    let mut rail_top = Path::new();
    let mut rail_mid = Path::new();
    for (i, g) in [0.0f32, 0.2, 0.4, 0.6, 0.8, 1.0].iter().enumerate() {
        let x = -0.12 * w + (vpx - 0.06 * w + 0.12 * w) * g;
        let y = hz + 14.0 * k + (1.0 - g) * (1.0 - g) * (h - hz) * 0.74;
        if i == 0 { rail_top.move_to(x, y); rail_mid.move_to(x, y + 26.0 * k); }
        else { rail_top.line_to(x, y); rail_mid.line_to(x, y + 26.0 * k); }
    }
    c.stroke(&rail_top, 13.0 * k, &Paint::linear((0.0, hz), (0.0, h), vec![hex("#c2c7cd", 1.0), hex("#7b8087", 1.0)]));
    c.stroke(&rail_mid, 9.0 * k, &Paint::linear((0.0, hz), (0.0, h), vec![hex("#9ba0a6", 1.0), hex("#6b7076", 1.0)]));
    for i in 0..6 {
        let g = i as f32 / 6.0;
        let x = -0.12 * w + (vpx - 0.06 * w + 0.12 * w) * g;
        let y = hz + 14.0 * k + (1.0 - g) * (1.0 - g) * (h - hz) * 0.74;
        let ph = (90.0 + (1.0 - g) * 120.0) * k;
        c.fill(&Path::rect(x - 6.0 * k, y - 4.0 * k, 12.0 * k, ph), &Paint::linear(
            (x, y), (x + 12.0 * k, y), vec![hex("#8d9298", 1.0), hex("#5f646a", 1.0)],
        ));
    }

    // ---- near grass in the bottom corners, out of focus
    layer(c, cam, 1.15);
    for (fx, fw, fh) in [] as [(f32, f32, f32); 0] {
        let x = fx * w;
        let mut clump = Path::new();
        clump.move_to(x, h + 40.0 * k);
        clump.cubic_to(x + fw * w * 0.2, h - fh * h * 0.7, x + fw * w * 0.6, h - fh * h * 0.9, x + fw * w, h - fh * h * 0.8);
        clump.line_to(x + fw * w, h + 40.0 * k);
        clump.close();
        c.fill(&clump, &Paint::linear((0.0, h - fh * h), (0.0, h), vec![hex("#4e6034", 1.0), hex("#2f3d20", 1.0)]));
    }
    // the horizon haze, drawn last so it lies over the grass, the trees and the road's far end
    layer(c, cam, 0.22);
    c.fill(&Path::rect(-0.3 * w, hz - 30.0 * k, w * 1.6, 62.0 * k), &Paint::linear(
        (0.0, hz - 30.0 * k), (0.0, hz + 32.0 * k),
        vec![with_a(hex("#dfe4e2", 1.0), 0.0), with_a(hex("#dfe4e2", 1.0), 0.62), with_a(hex("#dfe4e2", 1.0), 0.0)],
    ));
    let _ = t;
}
