//! style_engine.rs - the five-stage style lens, ported from src/canvas-core/episode-style.ts at 0.18.0.
//!
//! A style is not a filter and not a set of drawing overrides. It is one lens over whatever the kit
//! drew, and it runs in five stages:
//!   1. the kit draws itself unchanged into the frame (the caller's job: clear the ground, draw, call us)
//!   2. the tonal ramp: every pixel's luminance is mapped through the style's own ramp, quantised to
//!      `levels`. This is what kills a gradient and makes the picture flat.
//!   3. the edge rule: a Sobel over the SOURCE luminance, written in the style's line colour, in one of
//!      five modes (ink, white, chalk, paper; none skips it).
//!   4. the texture pass: grain, paper fibre, halftone cells, misprint offset, speckle, dust, sheen.
//!   5. the overlay: what only that medium has (blueprint grid, iso floor, panel border, and so on).
//!
//! Everything here is deterministic from (style, frame): the only randomness is texpass::Rng seeded the
//! way the engine seeds it, so the same frame of the same style is the same bytes every run.
//!
//! THE PREVIOUS-FRAME HOOK. One style in the thirty-six (videoFeedback) needs an EARLIER frame of the
//! same film: it draws the scene at a previous local frame into a canvas the pass supplies. That hook is
//! part of the engine's signature from the start - `PassOpts::draw_inner` - so the 25 declarative rows
//! and the 10 stateless passes never have to be revisited to make room for it. A pass must call it with
//! a frame number, never a clock.

use crate::canvas::{Canvas, Face, Paint, Path};
use crate::style_edges;
use crate::style_facets::*;
use crate::style_overlays;
use crate::texpass::Rng;

/// The canonical comparison point, defined here once: past any entry animation, still inside the shot,
/// and the shipped plan rather than the probe plan.
pub const PLATE_T: f32 = 0.5;
pub const PLATE_PROBE: bool = false;

/// One frame as the pipeline wants it: straight (not premultiplied) RGBA, 8 bits, which is what the
/// engine's getImageData hands its pass.
pub struct Frame { pub w: usize, pub h: usize, pub d: Vec<u8> }

impl Frame {
    pub fn lum(&self) -> Vec<u8> {
        let n = self.w * self.h;
        let mut lum = vec![0u8; n];
        for i in 0..n {
            let p = i * 4;
            lum[i] = ((self.d[p] as u32 * 77 + self.d[p + 1] as u32 * 150 + self.d[p + 2] as u32 * 29) >> 8) as u8;
        }
        lum
    }
}

/// Take the canvas's premultiplied f32 buffer as straight 8-bit RGBA.
pub fn read_frame(c: &Canvas) -> Frame {
    let (w, h) = c.size();
    let px = c.pixels();
    let mut d = vec![0u8; w * h * 4];
    for i in 0..w * h {
        let a = px[i * 4 + 3];
        if a <= 0.0 { continue; }
        let k = 1.0 / a;
        for ch in 0..3 {
            d[i * 4 + ch] = ((px[i * 4 + ch] * k).clamp(0.0, 1.0) * 255.0).round() as u8;
        }
        d[i * 4 + 3] = (a.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    Frame { w, h, d }
}

/// Put a straight 8-bit frame back into the canvas's premultiplied f32 buffer.
pub fn write_frame(c: &mut Canvas, f: &Frame) {
    let px = c.pixels_mut();
    for i in 0..f.w * f.h {
        let a = f.d[i * 4 + 3] as f32 / 255.0;
        for ch in 0..3 {
            px[i * 4 + ch] = f.d[i * 4 + ch] as f32 / 255.0 * a;
        }
        px[i * 4 + 3] = a;
    }
}

/// A colour as the engine writes them: #rrggbb, #rrggbbaa, rgb(r,g,b) or rgba(r,g,b,a), 0..1 out.
pub fn colour(s: &str) -> [f32; 4] {
    let s = s.trim();
    if let Some(h) = s.strip_prefix('#') {
        let v = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0) as f32 / 255.0;
        return match h.len() {
            6 => [v(0), v(2), v(4), 1.0],
            8 => [v(0), v(2), v(4), v(6)],
            _ => [0.0, 0.0, 0.0, 1.0],
        };
    }
    for (pre, has_alpha) in [("rgba(", true), ("rgb(", false)] {
        if let Some(inner) = s.strip_prefix(pre).and_then(|r| r.strip_suffix(')')) {
            let parts: Vec<f32> = inner.split(',').map(|p| p.trim().parse::<f32>().unwrap_or(0.0)).collect();
            if parts.len() >= 3 {
                let a = if has_alpha && parts.len() > 3 { parts[3] } else { 1.0 };
                return [parts[0] / 255.0, parts[1] / 255.0, parts[2] / 255.0, a];
            }
        }
    }
    [0.0, 0.0, 0.0, 1.0]
}

/// A stable seed per style and frame, the engine's own hash: the same frame of the same style grains the
/// same, always.
pub fn style_seed(style: &Style, frame: u32) -> u32 {
    let mut h: u32 = 2166136261 ^ frame;
    for b in style.slug.as_bytes() {
        h ^= *b as u32;
        h = h.wrapping_mul(16777619);
    }
    h % 100000
}

/// The tonal ramp as a 256-entry lookup table: quantise, then interpolate between the stops.
pub fn tonal_lut(style: &Style) -> Vec<u8> {
    let mut stops: Vec<(f32, [f32; 4])> = style.tonal.stops.iter().map(|(t, c)| (*t, colour(c))).collect();
    stops.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut out = vec![0u8; 256 * 3];
    for i in 0..256usize {
        let mut t = i as f32 / 255.0;
        let levels = style.tonal.levels;
        if levels > 0 {
            let l = levels as f32;
            t = ((t * l).floor() + 0.5) / l;
        }
        let mut k = 0usize;
        while k + 2 < stops.len() && t > stops[k + 1].0 { k += 1; }
        let (a, ca) = stops[k];
        let (b, cb) = stops[(k + 1).min(stops.len() - 1)];
        let f = if (b - a).abs() < f32::EPSILON { 0.0 } else { ((t - a) / (b - a)).clamp(0.0, 1.0) };
        for ch in 0..3 {
            let v = ca[ch] + (cb[ch] - ca[ch]) * f;
            // the engine writes this into a Uint8Array, whose assignment TRUNCATES: round() lifted every
            // frame by about a level, uniformly, because the ramp maps nearly every pixel
            out[i * 3 + ch] = (v.clamp(0.0, 1.0) * 255.0) as u8;
        }
    }
    out
}

/// What a pass is allowed to ask the engine for. `draw_inner` is the previous-frame hook: it draws the
/// kit at a given local frame into a canvas the pass supplies, at that canvas's size.
pub struct PassOpts<'a> {
    pub detail: f32,
    pub draw_inner: Option<&'a dyn Fn(&mut Canvas, u32, usize, usize)>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Stats { pub px: usize, pub edge_px: usize, pub halftone_cells: usize, pub quantised: i32, pub custom: bool }

/// The whole medium change. The caller has already cleared the ground and drawn the kit into `c`.
pub fn apply(c: &mut Canvas, style: &Style, frame: u32, o: &PassOpts) -> Stats {
    if style.custom {
        // a custom-pass style paints the frame itself; the generic pipeline below never runs for it
        crate::style_passes::run(c, style, frame, o);
        let (w, h) = c.size();
        return Stats { px: w * h, edge_px: 0, halftone_cells: 0, quantised: style.tonal.levels, custom: true };
    }
    let seed = style_seed(style, frame);
    let lut = tonal_lut(style);
    let mut f = read_frame(c);
    let (w, h) = (f.w, f.h);
    let n = w * h;
    let lum = f.lum();

    // 2. the map: the ramp, quantised. Every pixel, including the ground.
    let inv = style.tonal.invert;
    for i in 0..n {
        let v = if inv { 255 - lum[i] } else { lum[i] } as usize;
        let q = v * 3;
        f.d[i * 4] = lut[q];
        f.d[i * 4 + 1] = lut[q + 1];
        f.d[i * 4 + 2] = lut[q + 2];
    }

    // 3. the edges: over the source luminance, never over the mapped colours
    let edge_px = if style.edges.mode == EdgeMode::None { 0 } else { style_edges::pass(&mut f, &lum, style, seed) };

    write_frame(c, &f);

    // 4a. halftone cells: ink sized by the local tone, drawn as cells because 32k circles cost a
    // fraction of 2M dot tests
    let mut cells = 0usize;
    if let Some(ht) = &style.texture.halftone {
        cells = halftone(c, style, ht, &lum, seed, o.detail);
    }

    // 4b. misprint: the sheet went through the press twice and moved the second time
    if let Some(mp) = &style.texture.misprint {
        misprint(c, mp);
    }

    // 4c. grain, paper, speckle, dust: all seeded from (style, frame), never a clock
    texture(c, style, seed, o.detail);

    // 5. the overlay: what the medium has that the drawing does not
    style_overlays::draw(c, style, frame, seed);

    if let Some(sh) = &style.texture.sheen { sheen(c, sh); }
    if style.texture.vignette > 0.0 { vignette(c, style.texture.vignette); }

    Stats { px: n, edge_px, halftone_cells: cells, quantised: style.tonal.levels, custom: false }
}

fn halftone(c: &mut Canvas, style: &Style, ht: &Halftone, lum: &[u8], seed: u32, detail: f32) -> usize {
    let (w, h) = c.size();
    let pitch = ((ht.pitch * detail).round() as i32).max(5);
    let rad = pitch as f32 * 0.62;
    // the engine computes the screen's rotation in DOUBLES (Math.cos/Math.sin), so this does too: at a
    // cell boundary an f32 sine and an f64 sine can disagree in the last place, which moves the sample
    let a = ht.angle as f64 * std::f64::consts::PI / 180.0;
    let (ca, sa) = (a.cos(), a.sin());
    let col = colour(ht.color);
    let mut jr = Rng::new(seed.wrapping_add(31));
    let mut cells = 0usize;
    c.save();
    c.set_blend(crate::canvas::Blend::Multiply);
    let mut gy = -pitch;
    while gy < h as i32 + pitch {
        let mut gx = -pitch;
        while gx < w as i32 + pitch {
            let cx = gx as f32 + (jr.next() as f32 - 0.5) * pitch as f32 * ht.jitter;
            let cy = gy as f32 + (jr.next() as f32 - 0.5) * pitch as f32 * ht.jitter;
            let sx = (cx as f64 * ca - cy as f64 * sa).round();
            let sy = (cx as f64 * sa + cy as f64 * ca).round();
            if sx >= 0.0 && sy >= 0.0 && (sx as usize) < w && (sy as usize) < h {
                let mut v = lum[sy as usize * w + sx as usize] as f32 / 255.0;
                if style.tonal.invert { v = 1.0 - v; }
                let r = rad * (0.18 + 0.82 * (1.0 - v));
                if r >= 0.7 {
                    let alpha = 0.16 + 0.30 * (1.0 - v);
                    c.fill(&Path::circle(cx, cy, r), &Paint::solid([col[0], col[1], col[2], alpha]));
                    cells += 1;
                }
            }
            gx += pitch;
        }
        gy += pitch;
    }
    c.restore();
    // canvas.rs's save/restore carries transform, clip and dash, NOT the blend mode, so the multiply set
    // above would otherwise leak into the texture pass and the overlay and darken both
    c.set_blend(crate::canvas::Blend::Normal);
    cells
}

/// The sheet went through the press twice and the second time it moved: a self-multiply at an offset, so
/// every edge doubles and the ink thickens where the two passes disagree.
fn misprint(c: &mut Canvas, mp: &Misprint) {
    let (w, h) = c.size();
    let src: Vec<[f32; 3]> = {
        let px = c.pixels();
        (0..w * h).map(|i| [px[i * 4], px[i * 4 + 1], px[i * 4 + 2]]).collect()
    };
    let (dx, dy, op) = (mp.dx, mp.dy, mp.op);
    let px = c.pixels_mut();
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = (x as f32 - dx, y as f32 - dy);
            if sx < 0.0 || sy < 0.0 || sx >= w as f32 || sy >= h as f32 { continue; }
            let si = (sy as usize) * w + sx as usize;
            let i = y * w + x;
            for ch in 0..3 {
                // multiply, at `op` strength: dst * (1 - op + op * src)
                px[i * 4 + ch] *= 1.0 - op + op * src[si][ch];
            }
        }
    }
}

fn texture(c: &mut Canvas, style: &Style, seed: u32, detail: f32) {
    let (w, h) = c.size();
    let (wf, hf) = (w as f32, h as f32);
    let ink = colour(style.ink_or(style.bg));
    c.save();
    c.set_blend(crate::canvas::Blend::Normal);
    if style.texture.grain > 0.0 {
        let count = (9000.0 * style.texture.grain * detail).round() as usize;
        let mut g = Rng::new(seed);
        for _ in 0..count {
            let v = if g.next() > 0.5 { 1.0 } else { 0.0 };
            let alpha = style.texture.grain * 0.9 * 0.5;
            let s = (1.0 + (g.next() * 2.0).round()) as f32;
            let (x, y) = (g.next() as f32 * wf, g.next() as f32 * hf);
            c.fill(&Path::rect(x, y, s, s), &Paint::solid([v, v, v, alpha]));
        }
    }
    if style.texture.paper > 0.0 {
        let mut p = Rng::new(seed.wrapping_add(11));
        let alpha = style.texture.paper * 0.10;
        for _ in 0..(2600.0 * detail).round() as usize {
            let x = p.next() as f32 * wf;
            let y = p.next() as f32 * hf;
            let l = 4.0 + p.next() as f32 * 26.0;
            let a = p.next() as f32 * 6.2832;
            let mut path = Path::new();
            path.move_to(x, y);
            path.line_to(x + a.cos() * l, y + a.sin() * l);
            c.stroke(&path, 1.0, &Paint::solid([ink[0], ink[1], ink[2], alpha]));
        }
    }
    if style.texture.speckle > 0.0 {
        let mut p = Rng::new(seed.wrapping_add(13));
        let alpha = style.texture.speckle * 0.5;
        // the engine falls back to black here, not to the ground (palette.ink ?? "#000"); the two differ
        // only for a style with no ink key, and none of the 36 has one, so this changes no number today
        let ink = colour(style.colour("ink").unwrap_or("#000000"));
        for _ in 0..(1800.0 * detail).round() as usize {
            let r = 0.6 + p.next() as f32 * 2.2;
            let (x, y) = (p.next() as f32 * wf, p.next() as f32 * hf);
            c.fill(&Path::circle(x, y, r), &Paint::solid([ink[0], ink[1], ink[2], alpha]));
        }
    }
    if style.texture.dust > 0.0 {
        let mut p = Rng::new(seed.wrapping_add(17));
        let chalk = colour(style.colour("chalk").unwrap_or("#ffffff"));
        for _ in 0..(1500.0 * detail).round() as usize {
            let alpha = style.texture.dust * 0.05 * p.next() as f32;
            let r = 1.0 + p.next() as f32 * 3.5;
            let (x, y) = (p.next() as f32 * wf, p.next() as f32 * hf);
            c.fill(&Path::circle(x, y, r), &Paint::solid([chalk[0], chalk[1], chalk[2], alpha]));
        }
        // the ghost of a wiped lesson, so a clean board still looks used
        let mut q = Rng::new(seed.wrapping_add(19));
        let alpha = style.texture.dust * 0.045;
        for _ in 0..5 {
            let cx = q.next() as f32 * wf;
            let cy = hf * (0.3 + q.next() as f32 * 0.55);
            let rr = wf * (0.1 + q.next() as f32 * 0.16);
            let a0 = q.next() as f32 * 6.28;
            let mut path = Path::new();
            for k in 0..=10 {
                let a = a0 + (k as f32 / 10.0) * 2.1;
                let px = cx + a.cos() * rr;
                let py = cy + a.sin() * rr * 0.5;
                if k == 0 { path.move_to(px, py); } else { path.line_to(px, py); }
            }
            c.stroke(&path, 16.0, &Paint::solid([chalk[0], chalk[1], chalk[2], alpha]));
        }
    }
    c.restore();
}

/// A sheen is the one soft-light blend in the pipeline, so it is done in pixels: canvas.rs has no
/// SoftLight, and adding one to the shared file for a single style would be a wider change than this.
fn sheen(c: &mut Canvas, sh: &Sheen) {
    let (w, h) = c.size();
    let (cx, cy, r) = (w as f32 * sh.x, h as f32 * sh.y, w as f32 * sh.r);
    let col = colour(sh.color);
    let px = c.pixels_mut();
    for y in 0..h {
        for x in 0..w {
            let d = (((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt() / r).clamp(0.0, 1.0);
            // the gradient fades to rgba(0,0,0,0), and a canvas gradient interpolates in PREMULTIPLIED
            // space: the source the blend sees is the stop's colour times the fade, not the full colour
            // at a shrinking alpha. Getting that wrong made the sheen roughly twice as strong as the
            // engine's, which is what put clay at 7.55 and kurzgesagtFlat at 2.57.
            let fade = 1.0 - d;
            let a = sh.alpha * col[3] * fade;
            if a <= 0.0 { continue; }
            let i = (y * w + x) * 4;
            let al = px[i + 3];
            if al <= 0.0 { continue; }
            for ch in 0..3 {
                let dst = (px[i + ch] / al).clamp(0.0, 1.0);
                let src = col[ch] * fade;
                let mixed = if sh.soft_light { soft_light(dst, src) } else { overlay(dst, src) };
                let out = dst + (mixed - dst) * a;
                px[i + ch] = out.clamp(0.0, 1.0) * al;
            }
        }
    }
}

fn soft_light(b: f32, s: f32) -> f32 {
    // the W3C compositing formula, the one Chrome uses for soft-light
    if s <= 0.5 {
        b - (1.0 - 2.0 * s) * b * (1.0 - b)
    } else {
        let d = if b <= 0.25 { ((16.0 * b - 12.0) * b + 4.0) * b } else { b.sqrt() };
        b + (2.0 * s - 1.0) * (d - b)
    }
}
fn overlay(b: f32, s: f32) -> f32 {
    if b <= 0.5 { 2.0 * b * s } else { 1.0 - 2.0 * (1.0 - b) * (1.0 - s) }
}

fn vignette(c: &mut Canvas, strength: f32) {
    let (w, h) = c.size();
    let (cx, cy) = (w as f32 / 2.0, h as f32 * 0.46);
    let (r0, r1) = (h as f32 * 0.22, h as f32 * 0.86);
    let px = c.pixels_mut();
    for y in 0..h {
        for x in 0..w {
            let d = (((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt() - r0) / (r1 - r0);
            let a = d.clamp(0.0, 1.0) * strength;
            if a <= 0.0 { continue; }
            let i = (y * w + x) * 4;
            for ch in 0..3 { px[i + ch] *= 1.0 - a; }
        }
    }
}

/// The style's type: tracking, case and plate are the style's, not the kit's. A kit that wants the
/// style's words calls this instead of drawing its own. `align`: 0 left, 1 centre, 2 right.
pub fn style_type(c: &mut Canvas, style: &Style, text: &str, x: f32, y: f32, size: f32, align: u8, alpha: f32, plate: bool) {
    let t = &style.type_;
    let body = if t.upper { text.to_uppercase() } else { text.to_string() };
    let face = face_for(t);
    let track = t.track * size / 100.0;
    let mut w = crate::canvas::text_width(face, size, &body);
    if body.chars().count() > 0 { w += track * (body.chars().count() as f32 - 1.0); }
    let x0 = match align { 1 => x - w / 2.0, 2 => x - w, _ => x };
    if plate {
        if let Some(p) = t.plate {
            let col = colour(p);
            let pad = size * 0.28;
            c.fill(&Path::rect(x0 - pad, y - size * 0.92, w + pad * 2.0, size * 1.24), &Paint::solid([col[0], col[1], col[2], alpha * 0.92]));
        }
    }
    let ink = colour(t.ink);
    let paint = Paint::solid([ink[0], ink[1], ink[2], alpha]);
    if track <= 0.01 {
        c.text(face, size, x0, y, &body, &paint);
    } else {
        let mut cx = x0;
        for ch in body.chars() {
            let s = ch.to_string();
            c.text(face, size, cx, y, &s, &paint);
            cx += crate::canvas::text_width(face, size, &s) + track;
        }
    }
}

/// Which baked face a style's type rule asks for. The engine's families are CSS stacks; the port has
/// four faces, so this is a mapping and not an identity - see the note at the head of style_facets.rs.
pub fn face_for(t: &TypeRule) -> Face {
    match t.family {
        Family::Mono => Face::MonoMedium,
        Family::Serif => Face::SerifBoldItalic,
        Family::Sans => if t.weight >= 600 { Face::SansBold } else { Face::SansRegular },
    }
}
