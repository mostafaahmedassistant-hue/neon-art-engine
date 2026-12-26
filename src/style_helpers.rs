//! style_helpers.rs - the shared pixel helpers the custom style passes need.
//!
//! Ported 1:1 from the engine's own `src/canvas-core/episode-style.ts` at 0.18.0: `boxBlur`,
//! `coarseMean`, `noiseField`, `noiseBlocks`, `mediumFinish`, `chromaOf`, `glyphGuard`, `dilateMask`,
//! `reInk`, `reInkPlate`. ONE module on purpose. watercolour needs every one of them, and every pass
//! in the engine ends with `reInk(glyphGuard(..))`, which paints the glyphs back as solid shapes so a
//! washed, banded or dithered letter is still a letter. A second copy of any of these is a second set
//! of numbers.
//!
//! THE UNITS ARE THE ENGINE'S. `style_engine::Frame` is straight 8-bit RGBA, which is what the
//! engine's getImageData hands its pass, so every level-valued constant below is carried over at the
//! same value the TypeScript uses (108, 132, 46, 0.58 ...). Nothing here divides by 255 except to
//! produce a float mix weight, exactly where the TypeScript does.
//!
//! Determinism: every field comes from `texpass::Noise`, the port of the engine's `fractal()`, keyed
//! the way the engine keys it - by cell for the block fields, by pixel for the bilinear one. No clock,
//! no thread-local state, so a frame is a pure function of (style, frame).

use crate::style_engine::{colour, Frame};
use crate::style_facets::Style;
use crate::texpass::{clamp01, Noise};

/// A binary mask over the frame, plus the local surround luminance it was judged against.
pub struct Guard {
    pub mask: Vec<u8>,
    pub surround: Vec<f32>,
}

pub fn mix(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }

/// The engine's separable moving-window mean with clamped edges: the wet field, the local mean, the
/// shade map. `r` is in pixels.
pub fn box_blur(src: &[f32], w: usize, h: usize, r: i32) -> Vec<f32> {
    let mut tmp = vec![0f32; w * h];
    let mut out = vec![0f32; w * h];
    let win = (2 * r + 1) as f32;
    for y in 0..h {
        let row = y * w;
        let mut s = 0f32;
        for x in -r..=r {
            s += src[row + (x.max(0) as usize).min(w - 1)];
        }
        for x in 0..w {
            tmp[row + x] = s / win;
            let add = src[row + ((x as i32 + r + 1).max(0) as usize).min(w - 1)];
            let sub = src[row + ((x as i32 - r).max(0) as usize).min(w - 1)];
            s += add - sub;
        }
    }
    for x in 0..w {
        let mut s = 0f32;
        for y in -r..=r {
            s += tmp[(y.max(0) as usize).min(h - 1) * w + x];
        }
        for y in 0..h {
            out[y * w + x] = s / win;
            let add = tmp[((y as i32 + r + 1).max(0) as usize).min(h - 1) * w + x];
            let sub = tmp[((y as i32 - r).max(0) as usize).min(h - 1) * w + x];
            s += add - sub;
        }
    }
    out
}

/// A LOCAL MEAN AT A QUARTER RESOLUTION, the engine's `coarseMean`. Every pass needs one (the surround
/// a stroke sits in, the shade a cut is scaled by, the highlight a glint has to beat) and a
/// full-resolution blur costs as much as the rest of the style: the mean of a 9 px neighbourhood is
/// sampled on a 4 px grid, blurred there, and read back nearest-neighbour.
pub fn coarse_mean_f32(src: &[f32], w: usize, h: usize, r: i32) -> Vec<f32> {
    let s = 4usize;
    let dw = ((w + s - 1) / s).max(1);
    let dh = ((h + s - 1) / s).max(1);
    let mut small = vec![0f32; dw * dh];
    for y in 0..dh {
        let sy = (y * s + 2).min(h - 1) * w;
        for x in 0..dw {
            small[y * dw + x] = src[sy + (x * s + 2).min(w - 1)];
        }
    }
    let radius = ((r as f32 / s as f32).round() as i32).max(1);
    let blurred = box_blur(&small, dw, dh, radius);
    let mut out = vec![0f32; w * h];
    for y in 0..h {
        let sy = (y / s).min(dh - 1) * dw;
        let row = y * w;
        for x in 0..w {
            out[row + x] = blurred[sy + (x / s).min(dw - 1)];
        }
    }
    out
}

/// `coarseMean` over a luminance field, which the engine holds as bytes.
pub fn coarse_mean_u8(src: &[u8], w: usize, h: usize, r: i32) -> Vec<f32> {
    let f: Vec<f32> = src.iter().map(|v| *v as f32).collect();
    coarse_mean_f32(&f, w, h, r)
}

/// A low-frequency field, computed on a coarse grid and sampled bilinearly: fractal noise is the
/// expensive part of a watercolour and the eye cannot tell a 6 px grid from a per-pixel one.
pub fn noise_field(seed: u32, w: usize, h: usize, cell: usize, f: f64, oct: u32) -> Vec<f32> {
    let gw = (w + cell - 1) / cell + 2;
    let gh = (h + cell - 1) / cell + 2;
    let mut n = Noise::new();
    let mut g = vec![0f32; gw * gh];
    for y in 0..gh {
        for x in 0..gw {
            g[y * gw + x] = n.fractal(seed as i64, (x * cell) as f64, (y * cell) as f64, f, f, oct, 0.0) as f32;
        }
    }
    let mut out = vec![0f32; w * h];
    for y in 0..h {
        let gy = y as f64 / cell as f64;
        let y0 = gy.floor() as usize;
        let ty = (gy - y0 as f64) as f32;
        for x in 0..w {
            let gx = x as f64 / cell as f64;
            let x0 = gx.floor() as usize;
            let tx = (gx - x0 as f64) as f32;
            let a = g[y0 * gw + x0];
            let b = g[y0 * gw + x0 + 1];
            let c = g[(y0 + 1) * gw + x0];
            let e = g[(y0 + 1) * gw + x0 + 1];
            out[y * w + x] = (a * (1.0 - tx) + b * tx) * (1.0 - ty) + (c * (1.0 - tx) + e * tx) * ty;
        }
    }
    out
}

/// A noise field in BLOCKS, not bilinear samples: one fractal per cell, written straight into its
/// block. At the amplitudes a wash or a granulation uses the block edge is invisible and the pass
/// costs a third of the bilinear one.
pub fn noise_blocks(seed: u32, w: usize, h: usize, cell: usize, f: f64, oct: u32) -> Vec<f32> {
    let gw = (w + cell - 1) / cell + 1;
    let gh = (h + cell - 1) / cell + 1;
    let mut n = Noise::new();
    let mut grid = vec![0f32; gw * gh];
    for gy in 0..gh {
        for gx in 0..gw {
            grid[gy * gw + gx] = n.fractal(seed as i64, (gx * cell) as f64, (gy * cell) as f64, f, f, oct, 0.0) as f32;
        }
    }
    let mut xi = vec![0usize; w];
    for x in 0..w {
        xi[x] = (x / cell).min(gw - 1);
    }
    let mut out = vec![0f32; w * h];
    for y in 0..h {
        let g0 = (y / cell).min(gh - 1) * gw;
        let row = y * w;
        for x in 0..w {
            out[row + x] = grid[g0 + xi[x]];
        }
    }
    out
}

/// `chromaOf`: max minus min. A coloured stroke is the picture; near-neutral ink is the type.
pub fn chroma_of(d: &[u8], n: usize) -> Vec<u8> {
    let mut c = vec![0u8; n];
    for i in 0..n {
        let p = i * 4;
        let mx = d[p].max(d[p + 1]).max(d[p + 2]);
        let mn = d[p].min(d[p + 1]).min(d[p + 2]);
        c[i] = mx - mn;
    }
    c
}

/// THE MEDIUM'S SURFACE, for the passes that paint the frame themselves: grain, paper tooth and the
/// vignette every style declares. Cheap on purpose: one hash table, one coarse field, one multiply.
pub fn medium_finish(f: &mut Frame, style: &Style, frame: u32) {
    let (w, h) = (f.w, f.h);
    let seed = crate::style_engine::style_seed(style, frame);
    let g = style.texture.grain;
    let p = style.texture.paper;
    let vig = style.texture.vignette;
    let mut r = crate::texpass::Rng::new(seed + 71);
    let mut nz = vec![0f32; 4096];
    for v in nz.iter_mut() {
        *v = r.next() as f32 - 0.5;
    }
    let tooth = if p > 0.0 { Some(noise_blocks(seed + 73, w, h, 5, 1.0 / 9.0, 2)) } else { None };
    let mut vx = vec![0f32; w];
    for x in 0..w {
        let dx = (x as f32 / w as f32 - 0.5) * 1.1;
        vx[x] = dx * dx;
    }
    for y in 0..h {
        let dy = (y as f32 / h as f32 - 0.46) * 1.35;
        let dy2 = dy * dy;
        let row = y * w;
        for x in 0..w {
            let i = row + x;
            let mut k = 1.0 + nz[(i * 37) & 4095] * g * 1.6;
            if let Some(t) = &tooth {
                k *= 1.0 + (t[i] - 0.5) * p * 0.34;
            }
            if vig != 0.0 {
                k *= 1.0 - vig * ((vx[x] + dy2) * 0.85).min(1.0);
            }
            let q = i * 4;
            for ch in 0..3 {
                f.d[q + ch] = ((f.d[q + ch] as f32 * k).clamp(0.0, 255.0)).round() as u8;
            }
        }
    }
}

/// TEXT STAYS LEGIBLE. A medium that eats a stem eats the sentence. The guard is the set of pixels
/// that are a dark stroke under a lighter surround (a glyph, a hairline, a tick label), found from the
/// source alone; the pass re-inks those pixels afterwards in the style's own ink, so the texture sits
/// around the words instead of through them.
///
/// `strict` adds a third, much wider read of the surround - at episode type sizes a stem is wide
/// enough that even a 26 px window can land inside it - and then rejects solid blobs and coloured
/// strokes, which are the picture and not the type.
pub fn glyph_guard(lum: &[u8], w: usize, h: usize, dilate: usize, strict: bool, chroma: Option<&[u8]>) -> Guard {
    let n = w * h;
    let near = coarse_mean_u8(lum, w, h, 5);
    let far = coarse_mean_u8(lum, w, h, 13);
    let wide25 = if strict { Some(coarse_mean_u8(lum, w, h, 25)) } else { None };
    let mut wide = vec![0f32; n];
    for i in 0..n {
        wide[i] = match &wide25 {
            Some(q) => near[i].max(far[i]).max(q[i]),
            None => near[i].max(far[i]),
        };
    }
    // a glyph is a dark run on a light surround, or a light run on a dark one: a dark-ground style
    // (a CRT, a board) has light words
    let (dark_at, light_surround, light_at, dark_surround) = if strict {
        (112.0f32, 120.0f32, 208.0f32, 100.0f32)
    } else {
        (108.0f32, 132.0f32, 212.0f32, 100.0f32)
    };
    let mut m = vec![0u8; n];
    for i in 0..n {
        let l = lum[i] as f32;
        if (l < dark_at && wide[i] > light_surround) || (l > light_at && wide[i] < dark_surround) {
            m[i] = 255;
        }
    }
    if strict {
        // AND NOT A SOLID BLOB. A red thermometer bulb is also dark on a light ground, and a plate
        // over it would ink the drawing. Type is sparse: in a 25 px window only part of the pixels
        // are dark, while a filled shape is dark through. The density of the dark mask decides.
        let mut dark = vec![0u8; n];
        for i in 0..n {
            dark[i] = if (lum[i] as f32) < 128.0 { 255 } else { 0 };
        }
        let density = coarse_mean_u8(&dark, w, h, 25);
        for i in 0..n {
            if m[i] != 0 && density[i] > 150.0 {
                m[i] = 0;
            }
        }
        // AND NOT A COLOURED STROKE. Episode type is near-neutral ink; the drawing's dark parts are
        // paint (a red thermometer, a navy coat). A saturated dark pixel is the picture, not type.
        if let Some(ch) = chroma {
            for i in 0..n {
                if ch[i] > 46 {
                    m[i] = 0;
                }
            }
        }
    }
    Guard { mask: dilate_mask(&m, w, h, dilate), surround: wide }
}

/// A square grow of a binary mask as two running counts instead of one window per pixel: a 20 px grow
/// costs the same as a 2 px one, which is what lets a style keep both a plate-sized and a word-sized
/// mask out of one read of the frame. Seeds within `d` of the border do not grow, so a mask built here
/// is identical to the per-pixel window it replaces.
pub fn dilate_mask(m: &[u8], w: usize, h: usize, d: usize) -> Vec<u8> {
    if d == 0 {
        return m.to_vec();
    }
    let mut seed = vec![0u8; w * h];
    for y in d..h.saturating_sub(d) {
        let r = y * w;
        for x in d..w.saturating_sub(d) {
            seed[r + x] = m[r + x];
        }
    }
    let mut row = vec![0u8; w * h];
    let mut out = vec![0u8; w * h];
    for y in 0..h {
        let r = y * w;
        let mut c = 0i32;
        for x in 0..w {
            let add = x + d;
            if add < w && seed[r + add] != 0 {
                c += 1;
            }
            if x >= d + 1 && seed[r + x - d - 1] != 0 {
                c -= 1;
            }
            if c > 0 {
                row[r + x] = 255;
            }
        }
    }
    for x in 0..w {
        let mut c = 0i32;
        for y in 0..h {
            let add = y + d;
            if add < h && row[add * w + x] != 0 {
                c += 1;
            }
            if y >= d + 1 && row[(y - d - 1) * w + x] != 0 {
                c -= 1;
            }
            if c > 0 {
                out[y * w + x] = 255;
            }
        }
    }
    out
}

/// The two inks a style can re-ink a glyph in: dark for a light surround, light for a dark one. The
/// table is the engine's own `INK_PAIR`; a style not named there falls back the way the TypeScript
/// does, to `style.type.ink` and `style.bg`.
pub fn ink_pair(style: &Style) -> ([f32; 4], [f32; 4]) {
    let pair = match style.id {
        "watercolour" => Some(("#2c3646", "#f6f1e6")),
        "bleachBypass" => Some(("#0d0d0e", "#e8ebee")),
        "swellEngraving" => Some(("#1b2030", "#efe3cf")),
        "celShade" => Some(("#17141f", "#fff6ea")),
        "smalti" => Some(("#1a1519", "#f2e6c6")),
        "technicolor" => Some(("#20130f", "#f2e2c2")),
        "videoFeedback" => Some(("#0b1414", "#d8f0ea")),
        "orderedDither" => Some(("#0c131a", "#e9e4d4")),
        "opArt" => Some(("#111014", "#efeee6")),
        "cableKnit" => Some(("#16243a", "#e6dcc8")),
        "combedInk" => Some(("#3a2318", "#decfb6")),
        _ => None,
    };
    match pair {
        Some((d, l)) => (colour(d), colour(l)),
        None => (colour(style.type_.ink), colour(style.bg)),
    }
}

/// Re-ink the guarded pixels in the style's own ink, at `strength` (the engine's default 0.92).
///
/// `lum` MUST BE THE LUMINANCE OF THE FRAME AS IT WAS READ, from `Frame::lum()` before the pass painted
/// anything - never recomputed from the frame as it stands at call time. The engine keeps `f.lum` from
/// `readFrame` and never updates it, and this is why: by the time a pass calls reInk it has already
/// washed or banded the ink pale, so judging "how much of this pixel is letter" against the painted
/// frame makes every dark stroke read as ground, sends it down the `plate` branch, and repaints the
/// stroke with the PAPER colour. The picture still looks like the medium, which is what makes it
/// silent: watercolour measured 4.72 with white rules and a white border before this was found, and
/// 0.89 once it was. Every one of the eleven passes ends in this call.
pub fn re_ink(f: &mut Frame, lum: &[u8], g: &Guard, style: &Style, strength: f32) {
    let (dark, light) = ink_pair(style);
    let n = f.w * f.h;
    for i in 0..n {
        if g.mask[i] == 0 {
            continue;
        }
        let l = lum[i];
        let t = clamp01(((0.78 - l as f64 / 255.0) / 0.42) * strength as f64) as f32;
        if t <= 0.0 {
            continue;
        }
        let c = if g.surround[i] > 132.0 { dark } else { light };
        let p = i * 4;
        for ch in 0..3 {
            f.d[p + ch] = (mix(f.d[p + ch] as f32, c[ch] * 255.0, t)).clamp(0.0, 255.0).round() as u8;
        }
    }
}

/// A PLATE FOR THE TYPE, not just an ink. Re-inking alone leaves the medium's texture in the two or
/// three pixels that make a glyph's edge, and an edge is the whole letter: so inside the guard the
/// pass paints a knock-out too. Letter pixels take the ink, the ring around them takes the style's own
/// paper, and the anti-aliased pixels between take the mix. The texture stops at the plate and starts
/// again outside it, which is how printed type sits on a textured sheet.
pub fn re_ink_plate(f: &mut Frame, lum: &[u8], g: &Guard, style: &Style, strength: f32, plate_a: f32) {
    let (dark, light) = ink_pair(style);
    let n = f.w * f.h;
    for i in 0..n {
        if g.mask[i] == 0 {
            continue;
        }
        let l = lum[i];
        let on_dark = g.surround[i] < 110.0;
        let (letter, plate) = if on_dark { (light, dark) } else { (dark, light) };
        // how much of this pixel is letter rather than the sheet it is printed on
        let t = if on_dark {
            clamp01(((l as f64 / 255.0 - 0.58) / 0.26)) as f32
        } else {
            clamp01(((0.64 - l as f64 / 255.0) / 0.26)) as f32
        };
        let p = i * 4;
        if t >= 0.5 {
            let a = strength * (0.6 + 0.4 * t);
            for ch in 0..3 {
                f.d[p + ch] = mix(f.d[p + ch] as f32, letter[ch] * 255.0, a).clamp(0.0, 255.0).round() as u8;
            }
        } else {
            let a = plate_a * (1.0 - t * 0.8);
            for ch in 0..3 {
                f.d[p + ch] = mix(f.d[p + ch] as f32, plate[ch] * 255.0, a).clamp(0.0, 255.0).round() as u8;
            }
        }
    }
}
