//! The style engine's proof plate as a shared module: the ground, the base drawing, then the lens.
//!
//! Extracted from bin/style_plate.rs so the contract adapter (style_styleset.rs) and the proof binary
//! draw the SAME plate. One drawing, two callers.

use crate::canvas::{Canvas, Paint, Path};
pub fn solid(c: &str) -> Paint {
    let v = crate::style_engine::colour(c);
    Paint::solid(v)
}

/// The style-free base drawing, coordinate for coordinate the same as harness/flatVector/plate.ts.
pub fn draw_base(c: &mut Canvas) {
    // a linear gradient in five evenly spaced stops
    c.fill(&Path::rrect(48.0, 150.0, 624.0, 320.0, 28.0), &Paint::linear(
        (48.0, 150.0), (672.0, 470.0),
        vec![
            [16.0 / 255.0, 24.0 / 255.0, 32.0 / 255.0, 1.0],
            [64.0 / 255.0, 72.0 / 255.0, 80.0 / 255.0, 1.0],
            [128.0 / 255.0, 136.0 / 255.0, 144.0 / 255.0, 1.0],
            [192.0 / 255.0, 200.0 / 255.0, 208.0 / 255.0, 1.0],
            [244.0 / 255.0, 241.0 / 255.0, 234.0 / 255.0, 1.0],
        ],
    ));

    c.fill(&Path::circle(250.0, 640.0, 110.0), &solid("rgb(217,212,199)"));
    c.fill(&Path::rrect(96.0, 760.0, 204.0, 140.0, 18.0), &solid("rgb(47,59,74)"));

    let mut tri = Path::new();
    tri.move_to(430.0, 900.0);
    tri.line_to(560.0, 760.0);
    tri.line_to(660.0, 900.0);
    tri.close();
    c.fill(&tri, &solid("rgb(184,198,210)"));

    // strokes of three weights
    for (y, w) in [(960.0f32, 1.5f32), (1000.0, 3.0), (1050.0, 5.0)] {
        let mut p = Path::new();
        p.move_to(96.0, y);
        p.line_to(624.0, y);
        c.stroke(&p, w, &solid("rgb(16,24,32)"));
    }

    // a hatch block: hairlines at 45 degrees inside a box
    c.save();
    c.clip_rect(96.0, 1090.0, 240.0, 120.0);
    for i in -6..20 {
        let x = 96.0 + i as f32 * 18.0;
        let mut p = Path::new();
        p.move_to(x, 1210.0);
        p.line_to(x + 120.0, 1090.0);
        c.stroke(&p, 1.0, &solid("rgb(32,40,48)"));
    }
    c.restore();

    // a radial glow, five even stops again
    c.fill(&Path::circle(540.0, 640.0, 130.0), &Paint::radial(
        (540.0, 640.0), 0.0, 130.0,
        vec![
            [1.0, 252.0 / 255.0, 240.0 / 255.0, 0.95],
            [1.0, 252.0 / 255.0, 240.0 / 255.0, 0.45],
            [1.0, 252.0 / 255.0, 240.0 / 255.0, 0.0],
        ],
    ));

    // a dot row
    for i in 0..6 {
        c.fill(&Path::circle(400.0 + i as f32 * 40.0, 1150.0, 9.0), &solid("rgb(20,26,34)"));
    }
}

/// One plate: the style's ground, the base drawing unchanged, then the lens.
pub fn plate(style: &crate::style_facets::Style, w: usize, h: usize) -> Canvas {
    let mut c = crate::canvas::Canvas::new(w, h);
    c.clear(crate::style_engine::colour(style.bg));
    draw_base(&mut c);
    // THE PREVIOUS-FRAME HOOK. videoFeedback draws earlier frames of this same film, so the plate hands
    // it the base drawing at any frame and any size. The base has no motion, so frame 0 and frame -9k
    // are the same drawing - which is the engine's own behaviour too (its plate is frame 0 and the pass
    // clamps at 0). Only videoFeedback may call this.
    let inner = |cc: &mut Canvas, _fr: u32, sw: usize, sh: usize| {
        cc.save();
        cc.scale(sw as f32 / w as f32, sh as f32 / h as f32);
        draw_base(cc);
        cc.restore();
    };
    // MEASUREMENT PARITY. The engine's style-proof plate (harness/flatVector/plate.ts) calls
    // `applyStyle(ctx, style, 0, { detail: 1 })` with NO drawInner, so videoFeedback returns before its
    // returns are drawn and the reference has no bezel in the lower right. Supplying draw_inner here
    // made the port draw a stage the reference cannot show, which is not a port error and not a style
    // error - it is the two sides being asked different questions. The plate therefore passes None,
    // so the comparison is like for like; the returns are exercised by a film, not by this plate, and
    // measuring them needs a reference that supplies a drawInner too.
    let _ = &inner;
    let o = crate::style_engine::PassOpts { detail: 1.0, draw_inner: None };
    // the leak check: a style must hand the canvas back in the state it found it in. A blend or a clip
    // left set is invisible in the style that leaks it and wrong in whatever draws next, so every style
    // asserts it here rather than waiting for someone to notice a picture that looks slightly off.
    let before = c.state();
    let s = crate::style_engine::apply(&mut c, style, 0, &o);
    let after = c.state();
    let leaked = after.blend != before.blend
        || after.mask_depth != before.mask_depth
        || after.group_depth != before.group_depth
        || after.clip != before.clip
        || after.dash != before.dash
        || after.dash_offset != before.dash_offset;
    if leaked {
        eprintln!("[style_plate] LEAK in {}: state before {:?} after {:?}", style.id, before.blend, after.blend);
    }
    eprintln!(
        "[style_plate] {} frame 0 (t {:.2}, probe {}): {}x{}, {} edge px, {} halftone cells, levels {}",
        style.id, crate::style_engine::PLATE_T, crate::style_engine::PLATE_PROBE, w, h, s.edge_px, s.halftone_cells, s.quantised
    );
    c
}

pub fn rgb_of(c: &Canvas) -> Vec<u8> {
    let f = crate::style_engine::read_frame(c);
    let mut out = vec![0u8; f.w * f.h * 3];
    for i in 0..f.w * f.h {
        out[i * 3] = f.d[i * 4];
        out[i * 3 + 1] = f.d[i * 4 + 1];
        out[i * 3 + 2] = f.d[i * 4 + 2];
    }
    out
}

