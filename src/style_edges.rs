//! style_edges.rs - the five edge rules, ported from drawStyleOverlay's sibling block in applyStyle.
//!
//! The edge is a Sobel over the SOURCE luminance (the kit's own drawing, before the ramp), written in
//! the style's line colour. Five modes, and they are not weights of the same idea:
//!   none  - the shapes define themselves (flat vector, Bauhaus, every custom pass)
//!   ink   - a drawn outline: strong, opaque, doubled for a heavy weight
//!   white - a line drawing on a dark ground (blueprint): bright, and one pixel wider to its right
//!   chalk - a soft broken edge: a line that is sometimes not there is a hand
//!   paper - a cut-paper lift: the edge goes to the paper colour and drops a shadow just below it
//!
//! Everything here is a pure function of (frame, lum, style, seed): no clock, no unseeded randomness.

use crate::style_engine::Frame;
use crate::style_engine::colour;
use crate::style_facets::{EdgeMode, Style};
use crate::texpass::Rng;

fn blend(d: &mut [u8], i: usize, c: [f32; 3], a: f32) {
    // c is 0..1 and the frame is 0..255: without the 255 the edge came out BLACK in every mode, which
    // read as "the ink rule draws a dark outline" and hid itself inside three styles' numbers
    let p = i * 4;
    for ch in 0..3 {
        let v = d[p + ch] as f32 + (c[ch] * 255.0 - d[p + ch] as f32) * a;
        d[p + ch] = v.round().clamp(0.0, 255.0) as u8;
    }
}

/// Draw the style's edge rule over `f` and return how many pixels it touched.
pub fn pass(f: &mut Frame, lum: &[u8], style: &Style, seed: u32) -> usize {
    let (w, h) = (f.w, f.h);
    let n = w * h;
    let mut mag = vec![0u8; n];
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let i = y * w + x;
            let gx = -(lum[i - w - 1] as i32) - 2 * lum[i - 1] as i32 - lum[i + w - 1] as i32
                + lum[i - w + 1] as i32 + 2 * lum[i + 1] as i32 + lum[i + w + 1] as i32;
            let gy = -(lum[i - w - 1] as i32) - 2 * lum[i - w] as i32 - lum[i - w + 1] as i32
                + lum[i + w - 1] as i32 + 2 * lum[i + w] as i32 + lum[i + w + 1] as i32;
            let m = ((gx.abs() + gy.abs()) >> 2).min(255) as u8;
            mag[i] = m;
        }
    }
    let er = colour(style.edges.color);
    let ink = colour(style.ink_or(style.edges.color));
    let thr = style.edges.at * 255.0;
    let ew = (style.edges.w.round() as i32).max(1);
    let mut noise = Rng::new(seed.wrapping_add(7));
    let mut edge_px = 0usize;
    let (wmin, hmin) = (ew.max(0) as usize, ew.max(0) as usize);
    for y in hmin..h.saturating_sub(hmin) {
        for x in wmin..w.saturating_sub(wmin) {
            let i = y * w + x;
            let m = mag[i] as f32;
            if m < thr { continue; }
            let a = match style.edges.mode {
                EdgeMode::Ink => (0.45 + (m - thr) / 90.0).min(1.0),
                _ => ((m - thr) / (255.0 - thr).max(18.0)).min(1.0),
            };
            match style.edges.mode {
                EdgeMode::Chalk => {
                    // chalk breaks: a line that is sometimes not there is a hand, a line that is always
                    // there is a pen
                    if noise.next() < 0.34 { continue; }
                    for k in -1i32..=1 {
                        let yy = (y as i32 + k) as usize;
                        if yy < h { blend(&mut f.d, yy * w + x, [er[0], er[1], er[2]], a * 0.55); }
                    }
                }
                EdgeMode::Paper => {
                    // cut paper: the edge lifts to the paper colour and drops a shadow just below it
                    blend(&mut f.d, i, [er[0], er[1], er[2]], a * 0.9);
                    let s = (y + 2) * w + x + 1;
                    if s < n { blend(&mut f.d, s, [ink[0], ink[1], ink[2]], a * 0.16); }
                }
                EdgeMode::White => {
                    blend(&mut f.d, i, [er[0], er[1], er[2]], a);
                    blend(&mut f.d, i + 1, [er[0], er[1], er[2]], a * 0.6);
                }
                EdgeMode::Ink => {
                    blend(&mut f.d, i, [er[0], er[1], er[2]], a);
                    if ew > 2 {
                        blend(&mut f.d, i + 1, [er[0], er[1], er[2]], a * 0.8);
                        blend(&mut f.d, i + w, [er[0], er[1], er[2]], a * 0.5);
                    }
                }
                EdgeMode::None => {}
            }
            edge_px += 1;
        }
    }
    edge_px
}
