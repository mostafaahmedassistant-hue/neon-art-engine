//! style_passes.rs - the eleven custom passes.
//!
//! Eleven of the thirty-six styles are not a ramp plus four passes: a burin cut swells along its own
//! stroke, a tile has a bevel, a scanline drifts. Those carry a `pass` in the TypeScript that REPLACES the
//! generic pipeline and paints the frame itself. Their facets are still declared and still checked,
//! because the pass reads them (palette, ground, type ink); what changes is only who draws.
//!
//! Contract: `run(c, style, frame, o)` gets the canvas as the kit left it. Read it with
//! `style_engine::read_frame`, work in the pixel array, hand it back with `write_frame`. `o.detail` is the
//! engine's detail; `o.draw_inner` is the previous-frame hook, and only videoFeedback may use it - always
//! by FRAME NUMBER, never a clock.
//!
//! A pass that is not ported yet leaves the kit's own drawing untouched and says so on stderr, and
//! `ported(id)` is false for it, so `--list` can never show an unported pass as measured.
//!
//! OWNED BY THIS AGENT: orderedDither, celShade, bleachBypass, technicolor, smalti.
//! Owned by the sibling agent, do not port a second time: opArt, cableKnit, combedInk, swellEngraving,
//! watercolour, videoFeedback - and the shared helper module (coarseMean, noiseBlocks, boxBlur,
//! glyphGuard, dilateMask, reInk), which lands from that side.
//!
//! The last step of orderedDither and celShade in the engine is `reInk(glyphGuard(...))`, which paints the
//! glyphs back as solid shapes so a dithered or banded letter is still a letter. That helper is not in this
//! tree yet, so those two passes leave it out and say so; on a plate with no type it is a no-op, and a kit
//! that draws type through these styles must wait for the shared helper rather than get a second version.

use crate::canvas::{Canvas, Paint, Path};
use crate::style_engine::{colour, read_frame, style_seed, tonal_lut, write_frame, PassOpts};
use crate::style_helpers;
use crate::texpass::Rng;
use crate::style_facets::Style;

/// Is this style's pass ported? --list prints it, so a number can never be claimed for a pass that does
/// not exist yet.
pub fn ported(id: &str) -> bool {
    matches!(id, "orderedDither" | "celShade" | "bleachBypass" | "technicolor" | "smalti"
        | "opArt" | "cableKnit" | "combedInk" | "swellEngraving" | "watercolour" | "videoFeedback")
}

/// Run the style's own pass. Called only for styles whose facets say `custom`.
pub fn run(c: &mut Canvas, style: &Style, frame: u32, o: &PassOpts) {
    match style.id {
        "orderedDither" => ordered_dither(c, style),
        "celShade" => cel_shade(c, style),
        "bleachBypass" => bleach_bypass(c, style, frame),
        "technicolor" => technicolor(c, style),
        "smalti" => smalti(c, style, frame),
        "watercolour" => watercolour(c, style, frame),
        "opArt" => op_art(c, style, frame),
        "swellEngraving" => swell_engraving(c, style, frame),
        "cableKnit" => cable_knit(c, style, frame),
        "combedInk" => combed_ink(c, style, frame),
        "videoFeedback" => video_feedback(c, style, frame, o),
        _ => {
            eprintln!("[style_passes] {} has a custom pass in the engine and none in the port yet: the frame is left as the kit drew it", style.id);
            let _ = (frame, o.detail, o.draw_inner.is_some());
        }
    }
}

// ---------------------------------------------------------------- helpers

// box_blur, coarse_mean and mix are the SHARED ones in style_helpers.rs now: the local duplicates this
// file carried (smalti_coarse_mean, box_blur, mix) were deleted when the module landed, so there is one
// copy of each in the tree.
use crate::style_helpers::{coarse_mean_u8 as smalti_coarse_mean, mix};


// ---------------------------------------------------------------- 20 ordered dither
/// The engine's BAYER8, row-major.
const BAYER8: [u8; 64] = [
    0, 32, 8, 40, 2, 34, 10, 42, 48, 16, 56, 24, 50, 18, 58, 26,
    12, 44, 4, 36, 14, 46, 6, 38, 60, 28, 52, 20, 62, 30, 54, 22,
    3, 35, 11, 43, 1, 33, 9, 41, 51, 19, 59, 27, 49, 17, 57, 25,
    15, 47, 7, 39, 13, 45, 5, 37, 63, 31, 55, 23, 61, 29, 53, 21,
];

/// #329. A Bayer screen at the cell size: the tone under the screen becomes ink, everything else paper.
fn ordered_dither(c: &mut Canvas, style: &Style) {
    let mut f = read_frame(c);
    let (w, h) = (f.w, f.h);
    let n = w * h;
    let lum = f.lum();
    let cell = (2.0 * (w as f32 / 1080.0)).round().max(2.0) as usize;
    let ink = colour(style.colour("ink").unwrap_or("#0c131a"));
    let paper = colour(style.colour("paper").unwrap_or("#e9e4d4"));
    let mut y = 0usize;
    while y < h {
        let mut x = 0usize;
        while x < w {
            let (y1, x1) = ((y + cell).min(h), (x + cell).min(w));
            let mut sum = 0u32;
            let mut cnt = 0u32;
            for yy in y..y1 {
                for xx in x..x1 {
                    sum += lum[yy * w + xx] as u32;
                    cnt += 1;
                }
            }
            let v = sum as f32 / cnt as f32 / 255.0;
            let t = (BAYER8[((y / cell) % 8) * 8 + ((x / cell) % 8)] as f32 + 0.5) / 64.0;
            let dark = v < t;
            let col = if dark { ink } else { paper };
            for yy in y..y1 {
                for xx in x..x1 {
                    let p = (yy * w + xx) * 4;
                    f.d[p] = (col[0] * 255.0).round() as u8;
                    f.d[p + 1] = (col[1] * 255.0).round() as u8;
                    f.d[p + 2] = (col[2] * 255.0).round() as u8;
                }
            }
            x += cell;
        }
        y += cell;
    }
    // the engine's last step: a dithered letter is not a letter, so the glyphs are painted back solid
    let guard = style_helpers::glyph_guard(&lum, w, h, 2, false, None);
    style_helpers::re_ink(&mut f, &lum, &guard, style, 0.92);
    write_frame(c, &f);
}

// ---------------------------------------------------------------- 16 cel shade
/// #142. Luminance into three flat cel bands with a trace of the source hue kept, a glint above its own
/// cutoff, then a depth edge taken from the gradient of the SMOOTHED frame so an inner crease stays clean
/// and a silhouette inks.
fn cel_shade(c: &mut Canvas, style: &Style) {
    let mut f = read_frame(c);
    let (w, h) = (f.w, f.h);
    let n = w * h;
    let lum = f.lum();
    let smooth = smalti_coarse_mean(&lum, w, h, 3);
    let shadow = colour(style.colour("shadow").unwrap_or("#2f2b52"));
    let mid = colour(style.colour("mid").unwrap_or("#6d6a92"));
    let light = colour(style.colour("light").unwrap_or("#e8b48c"));
    let glint = colour(style.colour("glint").unwrap_or("#fff6ea"));
    let ink = colour(style.colour("ink").unwrap_or("#17141f"));
    let keep = 0.34f32;
    for i in 0..n {
        let p = i * 4;
        let l = lum[i] as f32 / 255.0;
        let band = if l < 0.184 { shadow } else if l < 0.689 { mid } else { light };
        let mut rgb = [
            mix(band[0] * 255.0, f.d[p] as f32, keep),
            mix(band[1] * 255.0, f.d[p + 1] as f32, keep),
            mix(band[2] * 255.0, f.d[p + 2] as f32, keep),
        ];
        if l > 0.588 && l > 0.86 {
            rgb = [glint[0] * 255.0, glint[1] * 255.0, glint[2] * 255.0];
        }
        for ch in 0..3 { f.d[p + ch] = rgb[ch].round().clamp(0.0, 255.0) as u8; }
    }
    // depth edges: the gradient of the SMOOTHED frame
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            let gx = smooth[i + 1] - smooth[i - 1];
            let gy = smooth[i + w] - smooth[i - w];
            let m = gx.abs() + gy.abs();
            if m < 26.0 { continue; }
            let p = i * 4;
            let a = ((m - 26.0) / 60.0).min(0.95);
            for ch in 0..3 {
                let v = mix(f.d[p + ch] as f32, ink[ch] * 255.0, a);
                f.d[p + ch] = v.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    let _ = tonal_lut(style);
    let guard = style_helpers::glyph_guard(&lum, w, h, 2, false, None);
    style_helpers::re_ink(&mut f, &lum, &guard, style, 0.92);
    write_frame(c, &f);
}

// ---------------------------------------------------------------- 14 bleach bypass
/// #144. A silver image: the toe crushed, the shoulder steep, a glancing silver from the local mean, and
/// oxide red left in the midtones because colour is a residue here, not a colour.
fn bleach_bypass(c: &mut Canvas, style: &Style, frame: u32) {
    let mut f = read_frame(c);
    let (w, h) = (f.w, f.h);
    let n = w * h;
    let lum = f.lum();
    let seed = style_seed(style, frame);
    let hp = smalti_coarse_mean(&lum, w, h, 2);
    let mut nr = Rng::new(seed);
    let mut nz = [0f32; 4096];
    for v in nz.iter_mut() { *v = nr.next() as f32 - 0.5; }
    let mut ox_t = [0f32; 256];
    for (i, o) in ox_t.iter_mut().enumerate() {
        let v = i as f32 / 255.0;
        *o = (-((v - 0.4) * (v - 0.4)) / 0.03).exp();
    }
    for i in 0..n {
        let p = i * 4;
        let l = lum[i] as f32 / 255.0;
        let s = (((l - 0.045) / 0.955).clamp(0.0, 1.0)).powf(1.8);
        let silver = if s < 0.5 { s * 0.8 } else { 0.4 + (s - 0.5) * 1.2 };
        let edge = (lum[i] as f32 - hp[i]) / 255.0 * 0.3;
        let v = (silver + edge).clamp(0.0, 1.0);
        let base = 255.0 * v;
        let ox = ox_t[((v * 255.0) as usize).min(255)];
        let keep = 0.2 * (1.0 - ((v - 0.55) / 0.4).clamp(0.0, 1.0));
        let gr = lum[i] as f32;
        let g1 = nz[(i * 31) & 4095] * 7.0;
        let g2 = nz[(i * 17 + 91) & 4095] * 7.0;
        let g3 = nz[(i * 13 + 7) & 4095] * 7.0;
        let out = [
            base + (f.d[p] as f32 - gr) * keep + ox * 34.0 + g1,
            base + (f.d[p + 1] as f32 - gr) * keep * 0.8 + ox * 9.0 + g2,
            base + (f.d[p + 2] as f32 - gr) * keep + ox * 2.0 + g3,
        ];
        for ch in 0..3 { f.d[p + ch] = out[ch].min(255.0).round().clamp(0.0, 255.0) as u8; }
    }
    write_frame(c, &f);
}

// ---------------------------------------------------------------- 18 three-strip technicolor
/// #264. Dye transfer: the channel spread is steepened until the primaries are hard, a warm key and a
/// cool fill separate the extremes, each channel is quantised into dye steps, and the three strips are a
/// hair out of register so every edge carries a red fringe on one side and a blue one on the other.
fn technicolor(c: &mut Canvas, style: &Style) {
    let mut f = read_frame(c);
    let (w, h) = (f.w, f.h);
    let lum = f.lum();
    let src = f.d.clone();
    let dx = ((w as f32 / 540.0).round() as usize).max(2);
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let p = i * 4;
            let (r, g, b) = (src[p] as f32, src[p + 1] as f32, src[p + 2] as f32);
            let mx = r.max(g).max(b);
            let mn = r.min(g).min(b);
            let hard = if mx > mn { (((mx - mn) / 255.0) * 1.9).clamp(0.0, 1.0) } else { 0.0 };
            let mut rr = mn + (r - mn) * (1.0 + hard * 0.85);
            let mut gg = mn + (g - mn) * (1.0 + hard * 0.85);
            let mut bb = mn + (b - mn) * (1.0 + hard * 0.85);
            let l = lum[i] as f32 / 255.0;
            let key = ((l - 0.55) / 0.45).clamp(0.0, 1.0);
            let fill = ((0.45 - l) / 0.45).clamp(0.0, 1.0);
            rr = rr * (1.0 + 0.1 * key) * (1.0 - 0.06 * fill);
            gg = gg * (1.0 + 0.02 * key) * (1.0 - 0.01 * fill);
            bb = bb * (1.0 - 0.09 * key) * (1.0 + 0.14 * fill);
            rr = ((rr / 255.0).clamp(0.0, 1.0) * 7.0).round() / 7.0 * 255.0;
            gg = ((gg / 255.0).clamp(0.0, 1.0) * 7.0).round() / 7.0 * 255.0;
            bb = ((bb / 255.0).clamp(0.0, 1.0) * 7.0).round() / 7.0 * 255.0;
            let xl = x.saturating_sub(dx);
            let xr = (x + dx).min(w - 1);
            let pl = (y * w + xl) * 4;
            let pr = (y * w + xr) * 4;
            f.d[p] = mix(rr, src[pl] as f32, 0.7).round().clamp(0.0, 255.0) as u8;
            f.d[p + 1] = gg.round().clamp(0.0, 255.0) as u8;
            f.d[p + 2] = mix(bb, src[pr + 2] as f32, 0.7).round().clamp(0.0, 255.0) as u8;
        }
    }
    let _ = style;
    write_frame(c, &f);
}

// ---------------------------------------------------------------- 17 gilt smalti
/// A stable per-cell hash: a tile's tilt, a cut's phase. Not rng(): the grid is addressed by (col,row),
/// so the same tile keeps its character when the frame changes.
fn hash2(a: i32, b: i32, seed: u32) -> f32 {
    let mut h = a.wrapping_mul(374761393)
        .wrapping_add(b.wrapping_mul(668265263))
        .wrapping_add((seed as i32).wrapping_mul(2246822519u32 as i32));
    h = (h ^ ((h as u32) >> 13) as i32).wrapping_mul(1274126177);
    ((h ^ ((h as u32) >> 16) as i32) as u32) as f64 as f32 / 4294967296.0
}

/// One colour out of a style's ramp, for a pass that samples per tile instead of per pixel.
fn lut_colour(lut: &[u8], v: u8, invert: bool) -> [f32; 3] {
    let q = if invert { 255 - v } else { v } as usize * 3;
    [lut[q] as f32, lut[q + 1] as f32, lut[q + 2] as f32]
}

/// #15. Rows of staggered glass tesserae, a grout line between them, a bevel on every piece and a
/// slightly different normal per tile, so a moving light switches hundreds of little highlights on and
/// off. Written in the pixel array, not as twelve thousand canvas fills: the tile IS its pixels.
fn smalti(c: &mut Canvas, style: &Style, frame: u32) {
    let mut f = read_frame(c);
    let (w, h) = (f.w, f.h);
    let n = w * h;
    let lum = f.lum();
    let seed = style_seed(style, frame);
    let pitch = ((11.0 * (w as f32 / 1080.0)).round() as i32).max(7);
    let gap = ((pitch as f32 * 0.12).round() as i32).max(1);
    let lut = tonal_lut(style);
    let grout = colour(style.colour("grout").unwrap_or("#2a2a30"));
    let mut out = vec![0u8; n * 4];
    for i in 0..n {
        out[i * 4] = (grout[0] * 255.0).round() as u8;
        out[i * 4 + 1] = (grout[1] * 255.0).round() as u8;
        out[i * 4 + 2] = (grout[2] * 255.0).round() as u8;
        out[i * 4 + 3] = 255;
    }
    let rows = (h as i32 + pitch - 1) / pitch + 1;
    let cols = (w as i32 + pitch - 1) / pitch + 2;
    for row in 0..rows {
        let y0 = row * pitch;
        let off = (row & 1) as f32 * pitch as f32 * 0.5;
        for col in -1..cols {
            let x0 = (col as f32 * pitch as f32 + off).round() as i32;
            let cx = (x0 + pitch / 2).clamp(0, w as i32 - 1) as usize;
            let cy = (y0 + pitch / 2).clamp(0, h as i32 - 1) as usize;
            let l0 = lum[cy * w + cx];
            let cc = lut_colour(&lut, l0, style.tonal.invert);
            let r1 = hash2(col + 97, row + 31, seed);
            let r2 = hash2(col + 13, row + 7, seed.wrapping_add(1));
            let tilt = 0.84 + r1 * 0.34;
            let tw = 0.72 + 0.55 * (frame as f32 * 0.34 + r2 * 6.2832).sin().max(0.0);
            let bright = (l0 as f32 / 255.0) * tw;
            let k = tilt * if bright > 0.62 { 1.0 + (bright - 0.62) * 1.1 } else { 1.0 };
            let tr = (cc[0] * k).min(255.0);
            let tg = (cc[1] * k).min(255.0);
            let tb = (cc[2] * k).min(255.0);
            let bevel = ((pitch as f32 * 0.12).round() as i32).max(1);
            for y in y0..y0 + pitch - gap {
                if y < 0 || y >= h as i32 { continue; }
                for x in x0..x0 + pitch - gap {
                    if x < 0 || x >= w as i32 { continue; }
                    let p = ((y as usize) * w + x as usize) * 4;
                    let (mut rr, mut g2, mut b) = (tr, tg, tb);
                    if y - y0 < bevel || x - x0 < bevel {
                        rr = (rr * 1.2 + 10.0).min(255.0);
                        g2 = (g2 * 1.19 + 9.0).min(255.0);
                        b = (b * 1.17 + 8.0).min(255.0);
                    } else if y >= y0 + pitch - gap - bevel || x >= x0 + pitch - gap - bevel {
                        rr *= 0.62; g2 *= 0.6; b *= 0.62;
                    }
                    out[p] = rr.round().clamp(0.0, 255.0) as u8;
                    out[p + 1] = g2.round().clamp(0.0, 255.0) as u8;
                    out[p + 2] = b.round().clamp(0.0, 255.0) as u8;
                    out[p + 3] = 255;
                }
            }
            // sparkle: a 2px glint on the tiles the light is actually catching, keyed to the frame
            if bright > 0.74 && r1 > 0.55 {
                let sx = x0 + 2 + (r2 * (pitch - gap - 4) as f32).round() as i32;
                let sy = y0 + 2 + (r1 * (pitch - gap - 4) as f32).round() as i32;
                let a = ((bright - 0.74) * 3.4).min(0.9);
                for yy in 0..2 {
                    for xx in 0..2 {
                        let (x, y) = (sx + xx, sy + yy);
                        if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 { continue; }
                        let p = ((y as usize) * w + x as usize) * 4;
                        out[p] = mix(out[p] as f32, 255.0, a).round().clamp(0.0, 255.0) as u8;
                        out[p + 1] = mix(out[p + 1] as f32, 250.0, a).round().clamp(0.0, 255.0) as u8;
                        out[p + 2] = mix(out[p + 2] as f32, 236.0, a).round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
        }
    }
    f.d.copy_from_slice(&out);
    let guard = style_helpers::glyph_guard(&lum, w, h, 2, false, None);
    style_helpers::re_ink(&mut f, &lum, &guard, style, 0.92);
    write_frame(c, &f);
}

// ================================================================ the sibling agent's six
// opArt, cableKnit, combedInk, swellEngraving, watercolour, videoFeedback, ported from
// episode-style.ts at 0.18.0 (lines 1478-1967). Every one of them ends with the shared
// reInk/reInkPlate over a glyphGuard, which is why that module exists.

use crate::style_helpers::{
    chroma_of, coarse_mean_u8, glyph_guard, medium_finish, mix as hmix, noise_blocks, re_ink,
    re_ink_plate,
};

fn put(f: &mut crate::style_engine::Frame, i: usize, c: [f32; 3]) {
    let p = i * 4;
    f.d[p] = c[0].clamp(0.0, 255.0).round() as u8;
    f.d[p + 1] = c[1].clamp(0.0, 255.0).round() as u8;
    f.d[p + 2] = c[2].clamp(0.0, 255.0).round() as u8;
}

/// #165. A pale wash that pools, and a dark scalloped edge wherever clear water advanced. The wash is
/// the source luminance blurred wide and pushed around by paper resistance; the tideline is the step
/// in that field, broken into scallops by noise. No black anywhere: the darkest note is a blue-grey
/// tide.
fn watercolour(c: &mut Canvas, style: &Style, frame: u32) {
    let mut f = read_frame(c);
    let (w, h) = (f.w, f.h);
    let n = w * h;
    let seed = style_seed(style, frame);
    let lum = f.lum();
    // the wet field is read from a frame with the words taken out: a wash that blurred a letter into
    // its own card leaves a ghost of that letter in every later pass
    let guard = glyph_guard(&lum, w, h, 5, true, Some(&chroma_of(&f.d, n)));
    let src = f.d.clone();
    let mut clean = vec![0u8; n];
    for i in 0..n {
        clean[i] = if guard.mask[i] != 0 { guard.surround[i].round().clamp(0.0, 255.0) as u8 } else { lum[i] };
    }
    let wash = coarse_mean_u8(&clean, w, h, 14); // the wet field: where the water went
    let paper = noise_blocks(seed + 3, w, h, 8, 1.0 / 70.0, 3); // the paper's resistance to it
    let fine = noise_blocks(seed + 5, w, h, 4, 1.0 / 15.0, 2); // scalloped front, pigment in the tooth
    let lut = tonal_lut(style);
    let tide = colour(style.colour("tide").unwrap_or(style.bg));
    let gran = colour(style.colour("granule").unwrap_or(style.type_.ink));
    let (tr, tg, tb) = (tide[0] * 255.0, tide[1] * 255.0, tide[2] * 255.0);
    let (gr, gg, gb) = (gran[0] * 255.0, gran[1] * 255.0, gran[2] * 255.0);
    let mut wv = vec![0f32; n];
    for i in 0..n {
        wv[i] = ((wash[i] + (paper[i] - 0.5) * 26.0) / 255.0).clamp(0.0, 1.0);
    }
    let lev = 5f32;
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let p = i * 4;
            let v = wv[i];
            let q = (v * 255.0).round().clamp(0.0, 255.0) as usize * 3;
            f.d[p] = lut[q];
            f.d[p + 1] = lut[q + 1];
            f.d[p + 2] = lut[q + 2];
            // a wash keeps something of what it was painted over: a coloured object stays a pale
            // version of its own colour instead of becoming the ramp's grey
            let (sr, sg, sb) = (src[p] as f32, src[p + 1] as f32, src[p + 2] as f32);
            let mx = sr.max(sg).max(sb);
            let mn = sr.min(sg).min(sb);
            if mx - mn > 44.0 {
                let a = ((mx - mn) / 255.0 * 0.9).min(0.4) * (1.0 - (v - 0.5).abs().min(0.5));
                f.d[p] = hmix(f.d[p] as f32, sr, a).clamp(0.0, 255.0).round() as u8;
                f.d[p + 1] = hmix(f.d[p + 1] as f32, sg, a).clamp(0.0, 255.0).round() as u8;
                f.d[p + 2] = hmix(f.d[p + 2] as f32, sb, a).clamp(0.0, 255.0).round() as u8;
            }
            // pigment settles into the paper's tooth in the middle of a wash, never in its palest part
            let g = (fine[i] - 0.5) * 2.0;
            if g > 0.1 && v > 0.15 && v < 0.9 {
                let a = (g * 0.28).min(0.2);
                f.d[p] = hmix(f.d[p] as f32, gr, a).clamp(0.0, 255.0).round() as u8;
                f.d[p + 1] = hmix(f.d[p + 1] as f32, gg, a).clamp(0.0, 255.0).round() as u8;
                f.d[p + 2] = hmix(f.d[p + 2] as f32, gb, a).clamp(0.0, 255.0).round() as u8;
            }
            // BACKRUNS: a dark scalloped edge wherever the wash steps to the next value. The step is
            // read from the two neighbours already passed; the scallop is noise on the threshold.
            if x > 0 && y > 0 && guard.mask[i] == 0 {
                let lv = v * lev;
                if ((wv[i - 1] * lev) as i32) != (lv as i32) || ((wv[i - w] * lev) as i32) != (lv as i32) {
                    let frac = lv - lv.floor();
                    let near = frac.min(1.0 - frac);
                    if near < 0.2 && fine[i] > 0.42 {
                        let a = (0.28 + fine[i] * 0.4) * (near / 0.08).min(1.0);
                        f.d[p] = hmix(f.d[p] as f32, tr, a).clamp(0.0, 255.0).round() as u8;
                        f.d[p + 1] = hmix(f.d[p + 1] as f32, tg, a).clamp(0.0, 255.0).round() as u8;
                        f.d[p + 2] = hmix(f.d[p + 2] as f32, tb, a).clamp(0.0, 255.0).round() as u8;
                    }
                }
            }
        }
    }
    medium_finish(&mut f, style, frame);
    re_ink_plate(&mut f, &lum, &guard, style, 0.97, 0.9);
    write_frame(c, &f);
}

/// #463. Two stripe fields whose pitches differ by 1.077, so their beat makes broad travelling bands
/// while the stripes themselves do not move. The frame's own drawing is what the stripes interrupt, so
/// a subject still reads inside the pattern; one chroma accent survives.
fn op_art(c: &mut Canvas, style: &Style, frame: u32) {
    let mut f = read_frame(c);
    let (w, h) = (f.w, f.h);
    let n = w * h;
    let lum = f.lum();
    let ink = colour(style.colour("ink").unwrap_or(style.type_.ink));
    let paper = colour(style.colour("paper").unwrap_or(style.bg));
    let accent = colour(style.colour("accent").unwrap_or(style.type_.ink));
    let p1 = ((30.0 * (w as f32 / 1080.0)).round() as i32).max(12);
    let p2 = p1 as f32 * 1.077;
    let phase = frame as f32 * 0.09;
    let ca = 0.038f32.cos();
    let sa = 0.038f32.sin();
    let mean = coarse_mean_u8(&lum, w, h, 3);
    let src = f.d.clone();
    // THE ENGINE'S OWN 4096-ENTRY SINE TABLE, not a continuous sin(). A stripe edge sits where sin
    // crosses zero, and at that point the sign of a value of order 1e-16 decides a whole pixel: a
    // table read and a continuous sin disagree there and the boundary lands one pixel early. This
    // cost opArt 20.76 before it was found.
    // f64, not f32: the engine's table is Math.sin on a double, and at the edge of a stripe the
    // argument is exactly PI, where sin is +1.2e-16 in f64 and -8.7e-8 in f32. That sign decides a
    // whole pixel, and getting it wrong moved every boundary one pixel and cost 9.6 mean.
    let sin_t = |t: f64| -> f64 {
        let i = ((t * 4096.0).round() as i64).rem_euclid(4096) as f64;
        (i / 4096.0 * std::f64::consts::TAU).sin()
    };
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let p = i * 4;
            let xr = x as f32 * ca - y as f32 * sa; // the second field is turned a little
            let a = sin_t(x as f64 / p1 as f64 + phase as f64) > 0.0;
            let b = sin_t(xr as f64 / p2 as f64 + phase as f64 * 0.5) > 0.0;
            let band = a ^ b; // the interference: broad travelling bands
            let v = lum[i] as f32 / 255.0;
            // how much this pixel is "subject" rather than ground: the local contrast of the drawing
            let sub = (((lum[i] as f32 - mean[i]).abs() - 10.0) / 46.0).clamp(0.0, 1.0);
            let tone = v > 0.52;
            let stripe = !band;
            let use_ink = tone == stripe;
            let strength = 0.92 - sub * 0.62; // a subject keeps its own values
            let (r0, g0, b0) = if use_ink {
                (ink[0] * 255.0, ink[1] * 255.0, ink[2] * 255.0)
            } else {
                (paper[0] * 255.0, paper[1] * 255.0, paper[2] * 255.0)
            };
            let mut r = hmix(src[p] as f32, r0, strength);
            let mut g = hmix(src[p + 1] as f32, g0, strength);
            let mut bl = hmix(src[p + 2] as f32, b0, strength);
            // one chroma accent: the warmest, most saturated thing in the frame keeps its colour
            let (sr, sg, sb) = (src[p], src[p + 1], src[p + 2]);
            let mx = sr.max(sg).max(sb);
            let mn = sr.min(sg).min(sb);
            if mx > 70 && sr == mx && (mx - mn) as f32 / mx as f32 > 0.35 {
                r = hmix(r, accent[0] * 255.0, 0.82);
                g = hmix(g, accent[1] * 255.0, 0.82);
                bl = hmix(bl, accent[2] * 255.0, 0.82);
            }
            put(&mut f, i, [r, g, bl]);
        }
    }
    let g = glyph_guard(&lum, w, h, 3, true, Some(&chroma_of(&f.d, n)));
    re_ink_plate(&mut f, &lum, &g, style, 0.97, 0.9);
    write_frame(c, &f);
}

/// The engine's `tonalLutColour`: one colour out of the style's own 256-entry ramp, for a pass that
/// samples per tile or per warp instead of per pixel.
fn lut_colour_at(lut: &[u8], v: f32, invert: bool) -> [f32; 3] {
    let t = if invert { 1.0 - v / 255.0 } else { v / 255.0 };
    let q = (t * 255.0).round().clamp(0.0, 255.0) as usize * 3;
    [lut[q] as f32, lut[q + 1] as f32, lut[q + 2] as f32]
}

/// #221. Burin cuts that swell across the belly of a form and taper to both ends, a second rotated
/// family reserved for the deeper stops, blue-black ink on warm rag. The cut is analytic: a rotated
/// (u,v) frame, cuts of length L every L+gap along u, offset by half a period on alternate rows, and
/// the cut's width follows sin^0.7 along its length, scaled by the local shade.
fn swell_engraving(c: &mut Canvas, style: &Style, frame: u32) {
    let mut f = read_frame(c);
    let (w, h) = (f.w, f.h);
    let n = w * h;
    let seed = style_seed(style, frame);
    let lum = f.lum();
    let shade_map = coarse_mean_u8(&lum, w, h, 4);
    let mut rng = Rng::new(seed + 2);
    let mut nz = vec![0f32; 4096];
    for v in nz.iter_mut() {
        *v = rng.next() as f32 - 0.5;
    }
    let ink = colour(style.colour("ink").unwrap_or(style.type_.ink));
    let shadow = colour(style.colour("shadowInk").unwrap_or(style.type_.ink));
    let rag = colour(style.colour("rag").unwrap_or(style.bg));
    let (ir, ig, ib) = (ink[0] * 255.0, ink[1] * 255.0, ink[2] * 255.0);
    let (sr, sg, sb) = (shadow[0] * 255.0, shadow[1] * 255.0, shadow[2] * 255.0);
    let (rr, rg, rb) = (rag[0] * 255.0, rag[1] * 255.0, rag[2] * 255.0);
    struct Fam { ca: f32, sa: f32, pitch: f32, len: f32, period: f32, floor: f32, gain: f32 }
    let fam = [
        (32.0f32.to_radians(), 6.6f32, 30.0f32, 13.0f32, 0.0f32, 1.0f32),
        (-52.0f32.to_radians(), 5.8, 24.0, 11.0, 0.47, 0.8),
    ]
    .map(|(a, pitch, len, gap, floor, gain)| Fam { ca: a.cos(), sa: a.sin(), pitch, len, period: len + gap, floor, gain });
    let mut swell_t = vec![0f32; 257];
    let mut dark_t = vec![0f32; 257];
    for i in 0..=256 {
        swell_t[i] = (std::f32::consts::PI * i as f32 / 256.0).sin().max(0.0).powf(0.7);
        dark_t[i] = (i as f32 / 256.0).powf(1.15);
    }
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let p = i * 4;
            let darkness = 1.0 - shade_map[i] / 255.0;
            // the rag, with a trace of the drawing so the subject is still where the cuts are dense
            let mut r = hmix(rr, f.d[p] as f32, 0.1);
            let mut g = hmix(rg, f.d[p + 1] as f32, 0.1);
            let mut b = hmix(rb, f.d[p + 2] as f32, 0.1);
            let tint = nz[(i * 29) & 4095] * 18.0;
            r += tint;
            g += tint * 0.9;
            b += tint * 0.7;
            for q in fam.iter() {
                if darkness < q.floor || darkness < 0.12 {
                    continue;
                }
                let v = -(x as f32) * q.sa + y as f32 * q.ca; // across the cuts
                let u = x as f32 * q.ca + y as f32 * q.sa; // along them
                let row = (v / q.pitch).floor();
                let across = v - row * q.pitch - q.pitch / 2.0;
                let uu = ((u + (row as i32 & 1) as f32 * q.period * 0.5) % q.period + q.period) % q.period;
                if uu > q.len {
                    continue;
                }
                let swell = swell_t[((uu / q.len * 256.0) as usize).min(256)];
                let half = swell * (0.45 + 2.5 * dark_t[((darkness * 255.0) as usize).min(255)]) * q.gain;
                if across.abs() > half {
                    continue;
                }
                let a = ((0.4 + darkness * 0.75) * (0.55 + 0.45 * swell)).min(0.94);
                let (cr, cg, cb) = if q.floor != 0.0 { (sr, sg, sb) } else { (ir, ig, ib) };
                r = hmix(r, cr, a);
                g = hmix(g, cg, a);
                b = hmix(b, cb, a);
            }
            put(&mut f, i, [r, g, b]);
        }
    }
    let g = glyph_guard(&lum, w, h, 2, false, None);
    re_ink(&mut f, &lum, &g, style, 0.92);
    write_frame(c, &f);
}

/// #10. The frame is a knit: an analytic stitch height field in cloth coordinates, its normals taken by
/// finite difference, and one fixed raking light from the upper left. Rows of V stitches with a cable
/// braid turning down the middle, so the relief has a direction and the eye can follow it.
fn cable_knit(c: &mut Canvas, style: &Style, frame: u32) {
    let mut f = read_frame(c);
    let (w, h) = (f.w, f.h);
    let n = w * h;
    let lum = f.lum();
    let p = ((26.0 * (w as f32 / 1080.0)).round() as i32).max(14) as f32;
    let a = p * 0.34;
    let lut = tonal_lut(style);
    let inv = style.tonal.invert;
    let braid_x = w as f32 * 0.5;
    // the stitch, in tables: the row curve and the leg are one look-up each, so the height field is
    // built once and the normals are four reads of it, not four more trig calls per pixel
    let mut row_a = vec![0f32; 257];
    let mut row_b = vec![0f32; 257];
    for i in 0..=256 {
        let t = i as f32 / 256.0;
        row_a[i] = 0.35 + 0.65 * (std::f32::consts::PI * t).sin();
        row_b[i] = 0.28 * (std::f32::consts::PI * t).cos();
    }
    let mut hf = vec![0f32; n];
    let band = p * 2.6;
    for y in 0..h {
        let yy = y as f32;
        let r = (yy / p).floor();
        let fv = yy / p - r;
        let ra = row_a[((fv * 256.0) as usize).min(256)];
        let rb = row_b[((fv * 256.0) as usize).min(256)];
        let turn = ((yy / (p * 3.0)).floor() as i32) & 1;
        let tt = (yy / (p * 3.0)) % 1.0;
        let s2 = (std::f32::consts::PI * tt).sin();
        for x in 0..w {
            let xx = x as f32;
            let u = xx / p + (r as i32 & 1) as f32 * 0.5;
            let fu = u - u.floor();
            let leg = (fu - 0.5).abs() * 2.0;
            let mut hgt = (1.0 - leg) * ra + rb;
            let bx = (xx - braid_x) / band;
            if bx > -1.0 && bx < 1.0 {
                let dir = if turn != 0 { 1.0 } else { -1.0 };
                hgt += 0.75 * ((bx * dir + dir * s2 * 0.6) * std::f32::consts::PI).cos() * (1.0 - bx.abs());
            }
            hf[y * w + x] = hgt;
        }
    }
    let l = [-0.44f32, -0.56, 0.7];
    let ll = (l[0] * l[0] + l[1] * l[1] + l[2] * l[2]).sqrt();
    for y in 1..h.saturating_sub(1) {
        let fy = y as f32 / p;
        let fv = fy - fy.floor();
        let groove_row = if fv.min(1.0 - fv) < 0.09 { 0.72 } else { 1.0 };
        for x in 1..w.saturating_sub(1) {
            let i = y * w + x;
            let hx = (hf[i + 1] - hf[i - 1]) * 0.5 * a;
            let hy = (hf[i + w] - hf[i - w]) * 0.5 * a;
            let nx = -hx;
            let ny = -hy;
            let nl = (nx * nx + ny * ny + 1.0).sqrt();
            let dot = (nx * l[0] + ny * l[1] + l[2]) / (nl * ll);
            let shade = 0.5 + 0.62 * dot; // one fixed light, no second source
            let cc = lut_colour_at(&lut, lum[i] as f32, inv);
            put(&mut f, i, [cc[0] * shade * groove_row, cc[1] * shade * groove_row, cc[2] * shade * groove_row]);
        }
    }
    let g = glyph_guard(&lum, w, h, 3, true, Some(&chroma_of(&f.d, n)));
    re_ink_plate(&mut f, &lum, &g, style, 0.97, 0.9);
    write_frame(c, &f);
}

/// #179. A rake pulled through floating ink and pulled back half a pitch to the side: every point is
/// traced back through both strokes in reverse order, so the return stroke forks each ring into a
/// feathered chevron. The warp is separable (a shift in x that depends on y, then one in y that
/// depends on x), so its inverse is two table reads and two refinement steps, not a search.
fn combed_ink(c: &mut Canvas, style: &Style, frame: u32) {
    let mut f = read_frame(c);
    let (w, h) = (f.w, f.h);
    let n = w * h;
    let seed = style_seed(style, frame);
    let lum = f.lum();
    let lut = tonal_lut(style);
    let inv = style.tonal.invert;
    let pitch = ((44.0 * (w as f32 / 1080.0)).round() as i32).max(20) as f32;
    let amp = pitch * 0.2;
    let slip = pitch * 0.1;
    let mut shift_x = vec![0f32; h];
    let mut shift_y = vec![0f32; w];
    for y in 0..h {
        shift_x[y] = amp * (0.5 + 0.5 * (((y as f32 / pitch) % 1.0) * 6.2832).sin());
    }
    for x in 0..w {
        shift_y[x] = amp * 0.45 * (0.5 + 0.5 * (((x as f32 / (pitch * 1.31)) % 1.0) * 6.2832).sin());
    }
    let veins = noise_blocks(seed + 5, w, h, 6, 1.0 / 60.0, 2); // where one ink gives way to the next
    let base = glyph_guard(&lum, w, h, 0, true, Some(&chroma_of(&f.d, n))); // the words are combed AROUND
    let prot = crate::style_helpers::dilate_mask(&base.mask, w, h, 10); // and plated at two widths
    let mut thread = vec![0f32; w]; // the comb's threads are a column pattern
    for x in 0..w {
        thread[x] = if ((x as f32 / 4.4) + shift_y[x] * 0.03).sin().abs() < 0.14 { 0.93 } else { 1.0 };
    }
    let mut out = vec![0u8; n * 4];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let p = i * 4;
            let (mut sx, mut sy) = (x, y);
            if prot[i] == 0 {
                // the return stroke first, then the forward one, each refining the other's answer
                let mut u = x as f32;
                let mut v = y as f32;
                for k in 0..2 {
                    u = x as f32 - shift_x[(v.round().max(0.0) as usize).min(h - 1)] - if k == 0 { 0.0 } else { slip };
                    v = y as f32 - shift_y[(u.round().max(0.0) as usize).min(w - 1)];
                }
                sx = (u.round().max(0.0) as usize).min(w - 1);
                sy = (v.round().max(0.0) as usize).min(h - 1);
            }
            let t = ((lum[sy * w + sx] as f32 / 255.0) + (veins[i] - 0.5) * 0.16).clamp(0.0, 1.0);
            let cc = lut_colour_at(&lut, t * 255.0, inv);
            let line = thread[x];
            out[p] = (cc[0] * line).clamp(0.0, 255.0).round() as u8;
            out[p + 1] = (cc[1] * line).clamp(0.0, 255.0).round() as u8;
            out[p + 2] = (cc[2] * line).clamp(0.0, 255.0).round() as u8;
            out[p + 3] = 255;
        }
    }
    f.d.copy_from_slice(&out);
    let g = crate::style_helpers::Guard { mask: crate::style_helpers::dilate_mask(&base.mask, w, h, 4), surround: base.surround };
    re_ink_plate(&mut f, &lum, &g, style, 0.97, 0.9);
    write_frame(c, &f);
}

/// Blit one canvas into another at an angle, which the canvas API has no call for (its only image
/// path is a file). Chrome's `drawImage` under a rotate is a rotated, alpha-blended copy, so this
/// walks the destination's bounding box, maps each pixel back through the inverse rotation, samples
/// the source and composites premultiplied-over. `clip` is a rounded rect in destination space, the
/// shape the engine's `roundRect` clip leaves.
fn blit_rotated(
    dst: &mut Canvas,
    src: &Canvas,
    at: (f32, f32),
    sw: usize,
    sh: usize,
    angle: f32,
    alpha: f32,
    clip: (f32, f32, f32, f32, f32),
) {
    let (dw, dh) = dst.size();
    let cx = at.0 + sw as f32 / 2.0;
    let cy = at.1 + sh as f32 / 2.0;
    let (ca, sa) = (angle.cos(), angle.sin());
    let sp = src.pixels().to_vec();
    let (rx, ry, rw, rh, rad) = clip;
    let reach = ((sw as f32).hypot(sh as f32) / 2.0).ceil() as i32;
    let dp = dst.pixels_mut();
    for py in ((cy as i32 - reach).max(0))..((cy as i32 + reach).min(dh as i32)) {
        for px in ((cx as i32 - reach).max(0))..((cx as i32 + reach).min(dw as i32)) {
            // the rounded-rect clip, in unrotated destination space
            let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
            if fx < rx || fy < ry || fx >= rx + rw || fy >= ry + rh {
                continue;
            }
            let qx = (fx - (rx + rad)).abs().min((fx - (rx + rw - rad)).abs());
            let qy = (fy - (ry + rad)).abs().min((fy - (ry + rh - rad)).abs());
            if (fx < rx + rad || fx > rx + rw - rad) && (fy < ry + rad || fy > ry + rh - rad) {
                if (qx * qx + qy * qy).sqrt() > rad {
                    continue;
                }
            }
            let dx = fx - cx;
            let dy = fy - cy;
            let sx = dx * ca + dy * sa + sw as f32 / 2.0;
            let sy = -dx * sa + dy * ca + sh as f32 / 2.0;
            if sx < 0.0 || sy < 0.0 || sx >= sw as f32 || sy >= sh as f32 {
                continue;
            }
            let si = (sy as usize * sw + sx as usize) * 4;
            let a = sp[si + 3] * alpha;
            if a <= 0.0 {
                continue;
            }
            let di = (py as usize * dw + px as usize) * 4;
            for ch in 0..3 {
                dp[di + ch] = sp[si + ch] * alpha + dp[di + ch] * (1.0 - a);
            }
            dp[di + 3] = a + dp[di + 3] * (1.0 - a);
        }
    }
}

/// #481. The one style that needs an EARLIER frame. It gets it without keeping a hidden buffer: for
/// each return it re-renders the scene at frame - 9k into a small canvas (68.6% smaller each time,
/// five returns, as the source does) and projects that through a rolled camera into the screen. So the
/// frame is still a pure function of its own number, and it is why it is the most expensive.
fn video_feedback(c: &mut Canvas, style: &Style, frame: u32, o: &PassOpts) {
    let mut f = read_frame(c);
    let (w, h) = (f.w, f.h);
    let n = w * h;
    let seed = style_seed(style, frame);
    let lum = f.lum();
    let src = f.d.clone();
    let lut = tonal_lut(style);
    let shift = ((w as f32 / 300.0).round() as usize).max(2);
    for y in 0..h {
        let scan = match y % 3 {
            0 => 0.84,
            1 => 1.0,
            _ => 0.94,
        }; // the line structure of the tube
        for x in 0..w {
            let i = y * w + x;
            let p = i * 4;
            let q = lum[i] as usize * 3;
            let mut r = lut[q] as f32;
            let g = lut[q + 1] as f32;
            let b = lut[q + 2] as f32;
            // the red gun lands late: the red channel is the frame a few pixels to the left
            let pl = (y * w + x.saturating_sub(shift)) * 4;
            r = hmix(r, src[pl] as f32, 0.4);
            f.d[p] = (r * scan).clamp(0.0, 255.0).round() as u8;
            f.d[p + 1] = (g * scan).clamp(0.0, 255.0).round() as u8;
            f.d[p + 2] = (b * scan).clamp(0.0, 255.0).round() as u8;
        }
    }
    // the return bar: a bright band that drifts down the signal once every pass, not once a second
    let bar_y = ((frame as i64 * 23) % (h as i64 + 240)) as f32 - 120.0;
    let bar_h = (h as f32 * 0.05).round();
    let y0 = bar_y.max(0.0) as usize;
    let y1 = ((bar_y + bar_h) as usize).min(h);
    for y in y0..y1 {
        let k = 1.0 - ((y as f32 - bar_y - bar_h / 2.0) / (bar_h / 2.0)).abs();
        let a = 0.16 * k;
        for x in 0..w {
            let p = (y * w + x) * 4;
            f.d[p] = hmix(f.d[p] as f32, 235.0, a).clamp(0.0, 255.0).round() as u8;
            f.d[p + 1] = hmix(f.d[p + 1] as f32, 245.0, a).clamp(0.0, 255.0).round() as u8;
            f.d[p + 2] = hmix(f.d[p + 2] as f32, 235.0, a).clamp(0.0, 255.0).round() as u8;
        }
    }
    // phosphor bloom at the edges of the tube
    for y in 0..h {
        for x in 0..w {
            let ex = (x as f32 / w as f32 - 0.5).abs() * 2.0;
            let ey = (y as f32 / h as f32 - 0.5).abs() * 2.0;
            let v = ex.max(ey);
            if v < 0.72 {
                continue;
            }
            let a = (v - 0.72) * 0.9;
            let p = (y * w + x) * 4;
            f.d[p] = (f.d[p] as f32 * (1.0 - a)).clamp(0.0, 255.0).round() as u8;
            f.d[p + 1] = (f.d[p + 1] as f32 * (1.0 - a * 0.9)).clamp(0.0, 255.0).round() as u8;
            f.d[p + 2] = (f.d[p + 2] as f32 * (1.0 - a * 0.8)).clamp(0.0, 255.0).round() as u8;
        }
    }
    let g = glyph_guard(&lum, w, h, 2, false, None);
    re_ink(&mut f, &lum, &g, style, 0.92);
    write_frame(c, &f);

    // the returns: five screens, each a smaller, earlier, rolled copy, inside a bezel in the lower right
    let inner = match o.draw_inner {
        Some(d) => d,
        None => return,
    };
    let (wf, hf) = (w as f32, h as f32);
    let bx = wf * 0.6;
    let by = hf * 0.72;
    let bw = wf * 0.34;
    let bh = bw * 1.22;
    let mut rng = Rng::new(seed + 41);
    let bezel = Path::rect(bx - 14.0, by - 14.0, bw + 28.0, bh + 28.0);
    c.save();
    c.fill(&bezel, &Paint::solid([8.0 / 255.0, 16.0 / 255.0, 16.0 / 255.0, 0.92]));
    let edge = Path::rect(bx - 14.0, by - 14.0, bw + 28.0, bh + 28.0);
    c.stroke(&edge, 2.0, &Paint::solid([160.0 / 255.0, 220.0 / 255.0, 210.0 / 255.0, 0.35]));
    for k in 1..=5u32 {
        let sw = ((bw * 0.686f32.powi(k as i32 - 1)).round() as usize).max(24);
        let sh = (sw as f32 * 1.22).round() as usize;
        let earlier = frame.saturating_sub(9 * k);
        // BY FRAME NUMBER, NEVER A CLOCK, and never a frame the film has not reached. The engine clamps
        // at 0 (Math.max(0, frame - 9k)), so at frame 0 every return is frame 0 - assert the bound
        // rather than trusting the caller, because a future frame would look plausible and be wrong.
        assert!(earlier <= frame, "videoFeedback: draw_inner asked for frame {earlier} > {frame}");
        let mut cc = Canvas::new(sw, sh);
        cc.clear([11.0 / 255.0, 20.0 / 255.0, 20.0 / 255.0, 1.0]);
        inner(&mut cc, earlier, sw, sh);
        let roll = 0.12 * if k % 2 == 1 { 1.0 } else { -1.0 } * (0.6 + rng.next() as f32 * 0.8);
        let alpha = 0.95 - k as f32 * 0.06;
        let rad = (sw.min(sh) as f32) * 0.12;
        blit_rotated(c, &cc, (bx + 6.0, by + 6.0), sw, sh, roll, alpha, (bx + 6.0, by + 6.0, sw as f32, sh as f32, rad));
        // the phosphor tint, multiplied into the return, then the tube's own line structure
        let px = c.pixels_mut();
        for yy in 0..sh {
            for xx in 0..sw {
                let tx = bx + 6.0 + xx as f32;
                let ty = by + 6.0 + yy as f32;
                if tx < 0.0 || ty < 0.0 || tx >= wf || ty >= hf {
                    continue;
                }
                let i = (ty as usize * w + tx as usize) * 4;
                if px[i + 3] <= 0.0 {
                    continue;
                }
                for ch in 0..3 {
                    let tint = [120.0 / 255.0, 215.0 / 255.0, 200.0 / 255.0][ch];
                    px[i + ch] *= 0.45 + 0.55 * tint;
                }
                if yy % 3 == 0 {
                    for ch in 0..3 {
                        px[i + ch] *= 0.84;
                    }
                }
            }
        }
    }
    c.restore();
}
