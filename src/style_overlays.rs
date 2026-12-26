//! style_overlays.rs - the eleven overlays: what a medium has that the drawing does not.
//!
//! Drawn in device pixels, after the ramp, the edge and the texture, exactly where the engine draws
//! them. Each one stays out of the middle of the frame where the subject lives, except the panel border,
//! which is the point of a panel. Twenty-five of the thirty-six styles declare overlay "none" and get
//! nothing here.
//!
//! Type inside an overlay (the blueprint's title block, the receipt's thank-you, the case file's stamp,
//! the grid's label) is set in the port's baked faces, not the engine's DejaVu stack, so those four
//! overlays carry a text difference that is a font difference and nothing else. Recorded in STATE.md.

use crate::canvas::{Blend, Canvas, Paint, Path};
use crate::style_engine::{colour, face_for};
use crate::style_facets::{OverlayId, Style};

fn solid(c: &str, alpha: f32) -> Paint {
    let v = colour(c);
    Paint::solid([v[0], v[1], v[2], v[3] * alpha])
}

fn line(c: &mut Canvas, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, paint: &Paint) {
    let mut p = Path::new();
    p.move_to(x0, y0);
    p.line_to(x1, y1);
    c.stroke(&p, width, paint);
}

fn rect(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, paint: &Paint) {
    c.fill(&Path::rect(x, y, w, h), paint);
}

fn rect_stroke(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, width: f32, paint: &Paint) {
    c.stroke(&Path::rect(x, y, w, h), width, paint);
}

/// Draw the style's overlay, if it has one. `seed` is the style's own frame seed, unused by every
/// overlay the sheet declares today but kept in the signature the engine calls.
pub fn draw(c: &mut Canvas, style: &Style, _frame: u32, _seed: u32) {
    let (w, h) = c.size();
    let (wf, hf) = (w as f32, h as f32);
    match style.overlay {
        OverlayId::None => {}
        OverlayId::Blueprint => {
            // drafting paper: a fine grid, a double border, registration marks, a ruler and a title block
            let faint = style.colour("faint").unwrap_or("rgba(207,228,247,0.34)");
            let line_c = style.colour("line").unwrap_or("#cfe4f7");
            let mut x = 0.0;
            while x < wf { line(c, x, 0.0, x, hf, 1.0, &solid(faint, 1.0)); x += 54.0; }
            let mut y = 0.0;
            while y < hf { line(c, 0.0, y, wf, y, 1.0, &solid(faint, 1.0)); y += 54.0; }
            rect_stroke(c, 34.0, 34.0, wf - 68.0, hf - 68.0, 2.0, &solid(line_c, 1.0));
            rect_stroke(c, 48.0, 48.0, wf - 96.0, hf - 96.0, 1.0, &solid(line_c, 1.0));
            for (cx, cy) in [(70.0, 70.0), (wf - 70.0, 70.0), (70.0, hf - 70.0), (wf - 70.0, hf - 70.0)] {
                line(c, cx - 16.0, cy, cx + 16.0, cy, 1.0, &solid(line_c, 1.0));
                line(c, cx, cy - 16.0, cx, cy + 16.0, 1.0, &solid(line_c, 1.0));
                c.stroke(&Path::circle(cx, cy, 9.0), 1.0, &solid(line_c, 1.0));
            }
            let mut ty = 80.0;
            while ty < hf - 80.0 {
                let len = if (ty as i32) % 100 == 0 { 18.0 } else { 9.0 };
                line(c, 48.0, ty, 48.0 + len, ty, 1.0, &solid(faint, 1.0));
                ty += 20.0;
            }
            let face = face_for(&style.type_);
            c.text(face, 20.0, wf - 60.0, hf - 62.0, "EVERYTHING CHANNEL \u{00b7} SHEET 1 OF 1 \u{00b7} SCALE 1:1", &solid(line_c, 1.0));
        }
        OverlayId::IsoGrid => {
            // a 30 degree floor: two families of lines converging, so the object sits in a room
            let horizon = hf * 0.335;
            c.save();
            c.clip_rect(0.0, horizon - 40.0, wf, hf - horizon + 40.0);
            let step = 104.0;
            for i in -14..=26 {
                let x = i as f32 * step;
                let dx = (hf - horizon) * 0.577;
                line(c, x, hf + 40.0, x + dx, horizon - 40.0, 2.0, &solid("rgba(44,42,38,0.26)", 1.0));
                line(c, x, hf + 40.0, x - dx, horizon - 40.0, 2.0, &solid("rgba(44,42,38,0.26)", 1.0));
            }
            c.restore();
            // the wall above the floor takes the room's light, so the frame reads as a cutaway corner
            c.save();
            c.set_blend(Blend::Multiply);
            let a = colour("rgba(168,158,140,1)");
            let b = colour("rgba(214,206,190,1)");
            let wall = Paint::linear((0.0, 0.0), (0.0, horizon), vec![
                [a[0], a[1], a[2], 0.55], [b[0], b[1], b[2], 0.55],
            ]);
            c.fill(&Path::rect(0.0, 0.0, wf, horizon), &wall);
            c.restore();
            line(c, 0.0, horizon, wf, horizon, 3.4, &solid("rgba(44,42,38,0.55)", 1.0));
            line(c, wf * 0.06, 0.0, wf * 0.06, horizon, 2.2, &solid("rgba(44,42,38,0.22)", 1.0));
        }
        OverlayId::Bauhaus => {
            // three shapes in the margins: a circle, two bars, a dot grid. No more than three families.
            let warm = style.colour("warm").unwrap_or("#e08a1e");
            let ink = style.ink_or("#1b1a18");
            let ring = (wf * 0.098).min(hf * 0.052);
            c.stroke(&Path::circle(wf - ring - wf * 0.045, hf * 0.065, ring), (wf * 0.0148).max(2.0), &solid(warm, 0.85));
            rect(c, wf - 254.0, hf - 150.0, 190.0, 30.0, &solid(ink, 0.85));
            rect(c, wf - 254.0, hf - 100.0, 120.0, 30.0, &solid(ink, 0.85));
            for i in 0..3 {
                for j in 0..3 {
                    c.fill(&Path::circle(96.0 + i as f32 * 34.0, hf - 150.0 + j as f32 * 34.0, 7.0), &solid(warm, 0.85));
                }
            }
        }
        OverlayId::Panel => {
            // the panel: a heavy rule all round, a white gutter inside it, and a caption box
            rect(c, 0.0, 0.0, wf, 26.0, &solid("#171512", 1.0));
            rect(c, 0.0, hf - 26.0, wf, 26.0, &solid("#171512", 1.0));
            rect(c, 0.0, 0.0, 26.0, hf, &solid("#171512", 1.0));
            rect(c, wf - 26.0, 0.0, 26.0, hf, &solid("#171512", 1.0));
            rect_stroke(c, 38.0, 38.0, wf - 76.0, hf - 76.0, 6.0, &solid("#f2e9d8", 1.0));
            rect(c, 38.0, hf - 96.0, 300.0, 10.0, &solid("#171512", 1.0));
        }
        OverlayId::Board => {
            // a chalk frame and a tray, so the frame is a board and not a green rectangle
            rect_stroke(c, 26.0, 26.0, wf - 52.0, hf - 52.0, 3.0, &solid("rgba(244,240,230,0.16)", 1.0));
            rect(c, 0.0, hf - 44.0, wf, 44.0, &solid("rgba(0,0,0,0.30)", 1.0));
            line(c, 0.0, hf - 44.0, wf, hf - 44.0, 2.0, &solid("rgba(244,240,230,0.10)", 1.0));
        }
        OverlayId::SwissGrid => {
            // the grid is exposed: twelve columns of hairline, a heavy rule under the masthead, one orange
            // square doing the pointing, and a baseline the type sits on
            let m = 48.0;
            let step = (wf - m * 2.0) / 12.0;
            for i in 0..=12 {
                let x = (m + i as f32 * step).round();
                line(c, x, 40.0, x, hf - 40.0, 1.0, &solid("rgba(13,13,13,0.13)", 1.0));
            }
            line(c, m, 108.0, wf - m, 108.0, 3.0, &solid("rgba(13,13,13,0.72)", 1.0));
            line(c, m, (hf * 0.62).round(), wf - m, (hf * 0.62).round(), 1.5, &solid("rgba(13,13,13,0.72)", 1.0));
            let orange = style.colour("orange").unwrap_or("#ff3b00");
            rect(c, m, 62.0, 34.0, 34.0, &solid(orange, 1.0));
            let face = face_for(&style.type_);
            let label = "GRID 12 / 1:1";
            let tw = crate::canvas::text_width(face, 17.0, label);
            c.text(face, 17.0, wf - m - tw, hf - 52.0, label, &solid("rgba(13,13,13,0.55)", 1.0));
        }
        OverlayId::Ruled => {
            // thermal paper: a perforated edge, dotted item rules, and the double rule a total sits under
            c.set_dash(&[7.0, 9.0], 0.0);
            line(c, 26.0, 58.0, wf - 26.0, 58.0, 1.6, &solid("rgba(33,29,34,0.30)", 1.0));
            line(c, 26.0, hf - 58.0, wf - 26.0, hf - 58.0, 1.6, &solid("rgba(33,29,34,0.30)", 1.0));
            c.set_dash(&[2.0, 7.0], 0.0);
            let mut y = 118.0;
            while y < hf - 90.0 {
                line(c, 54.0, y, wf - 54.0, y, 1.6, &solid("rgba(33,29,34,0.22)", 1.0));
                y += 46.0;
            }
            c.clear_dash();
            let tot = (hf * 0.72).round();
            line(c, 54.0, tot, wf - 54.0, tot, 2.4, &solid("rgba(33,29,34,0.55)", 1.0));
            line(c, 54.0, tot + 6.0, wf - 54.0, tot + 6.0, 2.4, &solid("rgba(33,29,34,0.55)", 1.0));
            let red = style.colour("red").unwrap_or("#ff5c68");
            let face = face_for(&style.type_);
            let label = "* * *  T H A N K   Y O U  * * *";
            let tw = crate::canvas::text_width(face, 15.0, label);
            c.text(face, 15.0, wf / 2.0 - tw / 2.0, hf - 74.0, label, &solid(red, 1.0));
        }
        OverlayId::Dossier => {
            // a case file: two cream rules, a red index square, a spine down the left margin, a stamp
            rect_stroke(c, 40.0, 40.0, wf - 80.0, hf - 80.0, 1.4, &solid("rgba(234,233,229,0.34)", 1.0));
            rect_stroke(c, 48.0, 48.0, wf - 96.0, hf - 96.0, 1.0, &solid("rgba(234,233,229,0.16)", 1.0));
            let red = style.colour("red").unwrap_or("#d83d43");
            rect(c, 48.0, 48.0, 26.0, 26.0, &solid(red, 1.0));
            line(c, 86.0, 90.0, 86.0, hf - 90.0, 1.0, &solid("rgba(234,233,229,0.12)", 1.0));
            let face = face_for(&style.type_);
            let a = "CASE FILE \u{00b7} NO. 04";
            let b = "PAGE 1 / 1";
            c.text(face, 15.0, 48.0, hf - 58.0, a, &solid("rgba(234,233,229,0.55)", 1.0));
            let tw = crate::canvas::text_width(face, 15.0, b);
            c.text(face, 15.0, wf - 48.0 - tw, hf - 58.0, b, &solid("rgba(234,233,229,0.55)", 1.0));
        }
        OverlayId::Bento => {
            // six pockets: two columns, three rows, a hairline round each, a gold tick in the corner
            let m = 46.0;
            let gut = 22.0;
            let cw = (wf - m * 2.0 - gut) / 2.0;
            let ch = (hf - m * 2.0 - gut * 2.0) / 3.0;
            let gold = style.colour("gold").unwrap_or("#d4af37");
            for r in 0..3 {
                for col in 0..2 {
                    let x = m + col as f32 * (cw + gut);
                    let y = m + r as f32 * (ch + gut);
                    c.fill(&Path::rrect(x, y, cw, ch, 16.0), &solid("rgba(229,224,213,0.35)", 1.0));
                    c.stroke(&Path::rrect(x, y, cw, ch, 16.0), 1.8, &solid("rgba(24,24,27,0.3)", 1.0));
                    rect(c, x + 18.0, y + 18.0, 22.0, 5.0, &solid(gold, 1.0));
                }
            }
        }
        OverlayId::Contour => {
            // a map ground: contour rings, edge graticule, a scale bar. Faint, because the drawing sits on it
            let blue = style.colour("blue").unwrap_or("#557093");
            for k in 0..11 {
                let rr = 90.0 + k as f32 * 46.0;
                let wob = 0.10 + (k % 3) as f32 * 0.03;
                let alpha = 0.16 - k as f32 * 0.008;
                let mut p = Path::new();
                for a in 0..=64 {
                    let th = (a as f32 / 64.0) * std::f32::consts::PI * 2.0;
                    let r = rr * (1.0 + wob * (th * 3.0 + k as f32 * 0.9).sin() + wob * 0.6 * (th * 5.0 - k as f32).sin());
                    let x = wf * 0.62 + th.cos() * r;
                    let y = hf * 0.42 + th.sin() * r * 0.72;
                    if a == 0 { p.move_to(x, y); } else { p.line_to(x, y); }
                }
                p.close();
                c.stroke(&p, 1.1, &solid(blue, alpha));
            }
            let mut y = 80.0;
            while y < hf - 80.0 {
                line(c, 0.0, y, 16.0, y, 1.1, &solid("rgba(42,43,40,0.5)", 0.4));
                line(c, wf, y, wf - 16.0, y, 1.1, &solid("rgba(42,43,40,0.5)", 0.4));
                y += 64.0;
            }
            let ink = style.ink_or("#2a2b28");
            let bx = 54.0;
            let by = hf - 62.0;
            rect(c, bx, by, 150.0, 4.0, &solid(ink, 0.75));
            rect(c, bx, by - 6.0, 3.0, 16.0, &solid(ink, 0.75));
            rect(c, bx + 147.0, by - 6.0, 3.0, 16.0, &solid(ink, 0.75));
            let face = face_for(&style.type_);
            c.text(face, 15.0, bx, by - 14.0, "0            50 KM", &solid(ink, 0.75));
        }
        OverlayId::Sunburst => {
            // rays from a point above the frame: the one thing behind the type that is not the type
            let cx = wf / 2.0;
            let cy = hf * 0.24;
            let n = 26;
            for i in 0..n {
                let a0 = (i as f32 / n as f32) * std::f32::consts::PI * 2.0;
                let a1 = a0 + (std::f32::consts::PI * 2.0) / n as f32 / 2.0;
                let paint = if i % 2 == 1 { solid("rgba(37,99,235,0.16)", 1.0) } else { solid("rgba(251,113,133,0.10)", 1.0) };
                let mut p = Path::new();
                p.move_to(cx, cy);
                p.line_to(cx + a0.cos() * hf * 2.0, cy + a0.sin() * hf * 2.0);
                p.line_to(cx + a1.cos() * hf * 2.0, cy + a1.sin() * hf * 2.0);
                p.close();
                c.fill(&p, &paint);
            }
        }
    }
}
