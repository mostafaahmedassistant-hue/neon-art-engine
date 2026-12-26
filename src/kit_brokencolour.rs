// BROKEN-COLOUR KIT. Three primitives the core does not have, ported from the engine's
// `brokenColourKit.ts` (302 lines, 0.18.0):
//
//   staged(...)  a still that draws itself: an ordered list of timed ops, a cached canvas holding the
//                finished prefix, and the ops still in progress drawn on top at their progress.
//                NOT ported: a still plate has no frame to run, and the plate does not call it.
//   brush(...)   one loaded oil brush stroke: blunt where the flat brush lands, full through the body,
//                dragged thin where it lifts, with an impasto ridge on one side and a groove on the other.
//   weave(...)   a primed linen canvas: a seeded, periodic plain-weave tile multiplied over the frame.
//
// The plate: a primed linen ground with all three kinds of loaded brush mark on it - an opaque dab
// with its ridge and groove, a rigger line tapered at both ends, and a thin scrubbed lay-in whose
// bristles skip so the ground shows between them.
// Divergence: the linen multiplies the tile into the plate's own pixels instead of filling with a
// repeating pattern under Blend::Multiply. Same arithmetic, same seed, one pass.
use crate::canvas::{Canvas, Paint, Path};
use crate::gallery;
use crate::texpass::{Noise, Rng};

pub const KIT: &str = "brokenColour";

pub type Rgb = [f64; 3];

pub fn mix_c(a: Rgb, b: Rgb, t: f64) -> Rgb { [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t] }

pub fn css(c: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0].clamp(0.0, 255.0).round() as u8, c[1].clamp(0.0, 255.0).round() as u8, c[2].clamp(0.0, 255.0).round() as u8)
}

pub fn smoothstep(a: f64, b: f64, x: f64) -> f64 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }

fn fractal(seed: i64, x: f64, y: f64, fx: f64, fy: f64, oct: u32, tile: f64) -> f64 {
    let mut n = Noise::new();
    n.fractal(seed, x, y, fx, fy, oct, tile)
}

// ---------------------------------------------------------------- one loaded brush stroke
/// kind 0: an opaque dab (flat brush, ridge + groove). kind 1: a rigger/liner line, tapered both ends.
/// kind 2: a thin scrubbed lay-in stroke, bristles skipping, the ground showing between them.
#[derive(Clone)]
pub struct Mark { pub a: [f64; 2], pub b: [f64; 2], pub bend: f64, pub w: f64, pub rgb: Rgb, pub alpha: f64, pub seed: u32, pub kind: u8 }

fn quad(m: &Mark, t: f64) -> [f64; 2] {
    let (dx, dy) = (m.b[0] - m.a[0], m.b[1] - m.a[1]);
    let l = dx.hypot(dy);
    let l = if l == 0.0 { 1.0 } else { l };
    let (nx, ny) = (-dy / l, dx / l);
    let s = 4.0 * t * (1.0 - t) * m.bend;
    [m.a[0] + dx * t + nx * s, m.a[1] + dy * t + ny * s]
}

#[allow(clippy::too_many_arguments)]
fn fill_ribbon(c: &mut Canvas, m: &Mark, prog: f64, prof: &dyn Fn(f64) -> f64, w: f64, off: f64, n: usize, jit: f64, seed: u32, col: &str, alpha: f64) {
    let mut r = Rng::new(seed);
    let (mut l, mut rr): (Vec<[f64; 2]>, Vec<[f64; 2]>) = (Vec::new(), Vec::new());
    for i in 0..=n {
        let t = (i as f64 / n as f64) * prog;
        let p = quad(m, t);
        let q = quad(m, (t + 0.02).min(1.0));
        let o = quad(m, (t - 0.02).max(0.0));
        let (dx, dy) = (q[0] - o[0], q[1] - o[1]);
        let l0 = dx.hypot(dy);
        let l0 = if l0 == 0.0 { 1.0 } else { l0 };
        let (nx, ny) = (-dy / l0, dx / l0);
        let hw = (w / 2.0) * prof(t);
        let j1 = 1.0 + (r.next() - 0.5) * jit;
        let j2 = 1.0 + (r.next() - 0.5) * jit;
        let (cx, cy) = (p[0] + nx * off, p[1] + ny * off);
        l.push([cx + nx * hw * j1, cy + ny * hw * j1]);
        rr.push([cx - nx * hw * j2, cy - ny * hw * j2]);
    }
    let mut poly = l;
    rr.reverse();
    poly.extend(rr);
    c.fill(&gallery::trace(&poly, true), &Paint::solid(gallery::rgba(col, alpha)));
}

fn flat(t: f64) -> f64 { if t < 0.1 { 0.8 + 2.0 * t } else if t > 0.6 { 1.0 - 0.62 * ((t - 0.6) / 0.4).powf(1.5) } else { 1.0 } }
fn liner(t: f64) -> f64 { (std::f64::consts::PI * (t * 0.92 + 0.04).clamp(0.0, 1.0)).sin().powf(0.6) }

/// one loaded oil brush stroke on the surface it is given
pub fn brush(c: &mut Canvas, m: &Mark, prog: f64) {
    let lighter = mix_c(m.rgb, [255.0, 250.0, 238.0], 0.2);
    let darker = mix_c(m.rgb, [20.0, 18.0, 40.0], 0.14);
    match m.kind {
        0 => {
            fill_ribbon(c, m, prog, &flat, m.w, 0.0, 8, 0.2, m.seed, &css(m.rgb), m.alpha);
            if m.w >= 3.2 {
                // the ridge the bristles push up, and the groove beside it
                fill_ribbon(c, m, prog, &flat, m.w * 0.2, m.w * 0.24, 6, 0.4, m.seed + 1, &css(lighter), m.alpha * 0.5);
                fill_ribbon(c, m, prog, &flat, m.w * 0.12, -m.w * 0.3, 6, 0.5, m.seed + 2, &css(darker), m.alpha * 0.32);
            }
            if m.w >= 11.0 {
                let mut r = Rng::new(m.seed + 3);
                for k in 0..3 {
                    let a = m.alpha * (0.4 + r.next() * 0.4);
                    let col = css(if k == 1 { lighter } else { m.rgb });
                    let tail = move |t: f64| if t < 0.55 { 0.0 } else { 0.9 };
                    fill_ribbon(c, m, prog, &tail, m.w * 0.09, (r.next() - 0.5) * m.w * 0.7, 6, 0.3, m.seed + 4 + k, &col, a);
                }
            }
        }
        1 => fill_ribbon(c, m, prog, &liner, m.w, 0.0, 14, 0.25, m.seed, &css(m.rgb), m.alpha),
        _ => {
            let mut r = Rng::new(m.seed);
            for k in 0..7 {
                let off = ((k as f64 + 0.5) / 7.0 - 0.5) * m.w;
                let len = 0.82 + r.next() * 0.18;
                let a = m.alpha * (0.45 + r.next() * 0.55);
                let col = css(mix_c(m.rgb, if k % 2 == 1 { [255.0, 244.0, 228.0] } else { m.rgb }, 0.18));
                let w = (m.w / 7.0) * (1.2 + r.next() * 0.5);
                let p = prog * len;
                let prof = move |t: f64| if t / len > 0.85 { ((1.0 - t / len) / 0.15).max(0.1) } else { 1.0 };
                fill_ribbon(c, m, p, &prof, w, off, 10, 0.6, m.seed + 10 + k, &col, a);
            }
        }
    }
}

// ---------------------------------------------------------------- the primed linen
const TILE: f64 = 512.0;
const PITCH: f64 = TILE / 190.0;

/// a plain weave: warp and weft alternate over/under, each thread a rounded ridge, thread thickness
/// wandering along its length. Near white, so multiplied at full opacity it only darkens the valleys.
pub fn weave() -> Vec<f64> {
    let n = TILE as usize;
    let mut t = vec![0.0f64; n * n * 3];
    for y in 0..n {
        for x in 0..n {
            let (lx, ly) = (x as f64, y as f64);
            let cx = (lx / PITCH).floor();
            let cy = (ly / PITCH).floor();
            let fx = lx / PITCH - cx;
            let fy = ly / PITCH - cy;
            let warp_over = ((cx as i64 + cy as i64) & 1) == 0;
            let thick = 0.75 + 0.5 * fractal(61, if warp_over { lx } else { ly }, if warp_over { ly } else { lx }, 0.35, 0.012, 2, TILE);
            let (across, along) = if warp_over { (fx, fy) } else { (fy, fx) };
            let ridge = (std::f64::consts::PI * across).sin().powf(thick);
            let dip = 0.55 + 0.45 * (std::f64::consts::PI * along).sin();
            let v = ridge * dip * (0.85 + 0.3 * fractal(67, lx, ly, 0.08, 0.08, 2, TILE));
            let g = 255.0 * (1.0 - 0.26 * (1.0 - v)).min(1.0);
            let i = (y * n + x) * 3;
            t[i] = g;
            t[i + 1] = g * 0.995;
            t[i + 2] = g * 0.985;
        }
    }
    t
}

/// the weave multiplied over the whole frame at `opacity`
pub fn linen(c: &mut Canvas, tile: &[f64], opacity: f64) {
    let (w, h) = c.size();
    let n = TILE as usize;
    let px = c.pixels_mut();
    for y in 0..h {
        for x in 0..w {
            let t = ((y % n) * n + (x % n)) * 3;
            let o = (y * w + x) * 4;
            for k in 0..3 {
                let src = (tile[t + k] / 255.0) as f32;
                let dst = px[o + k];
                px[o + k] = dst * ((1.0 - opacity as f32) + src * opacity as f32);
            }
        }
    }
}

// ---------------------------------------------------------------- the plate
fn draw(c: &mut Canvas) {
    c.clear(gallery::rgba("#efe6d2", 1.0));
    let tile = weave();
    linen(c, &tile, 0.75);
    let red: Rgb = [186.0, 58.0, 44.0];
    let blue: Rgb = [44.0, 86.0, 150.0];
    let ochre: Rgb = [206.0, 150.0, 52.0];
    let m = |a: [f64; 2], b: [f64; 2], bend: f64, w: f64, rgb: Rgb, alpha: f64, seed: u32, kind: u8| Mark { a, b, bend, w, rgb, alpha, seed, kind };
    brush(c, &m([180.0, 300.0], [430.0, 250.0], 0.22, 74.0, red, 0.95, 11, 0), 1.0);
    brush(c, &m([470.0, 250.0], [700.0, 320.0], -0.18, 58.0, ochre, 0.9, 12, 0), 1.0);
    brush(c, &m([150.0, 470.0], [420.0, 520.0], 0.3, 34.0, blue, 0.85, 13, 0), 1.0);
    brush(c, &m([200.0, 640.0], [780.0, 560.0], -0.24, 9.0, red, 0.95, 21, 1), 1.0);
    brush(c, &m([240.0, 720.0], [820.0, 780.0], 0.2, 6.0, blue, 0.9, 22, 1), 1.0);
    brush(c, &m([180.0, 880.0], [880.0, 820.0], 0.28, 62.0, mix_c(ochre, red, 0.45), 0.7, 31, 2), 1.0);
    brush(c, &m([220.0, 950.0], [840.0, 960.0], -0.16, 48.0, mix_c(blue, ochre, 0.4), 0.65, 32, 2), 1.0);
}

pub fn plates() -> usize { 1 }

pub fn manifest() -> &'static [(&'static str, &'static str)] {
    &[("brokenColour", "a primed linen ground with the three kinds of loaded brush mark: an opaque dab with its impasto ridge and groove, a rigger line tapered at both ends, and a thin scrubbed lay-in whose bristles skip")]
}

/// One RGB frame. The design is 1080x1080 (the size its reference still was rendered at); any other
/// size is the same picture resampled, so a check at 1080x1080 compares pixel for pixel.
pub fn plate(w: usize, h: usize, _t: f32, _probe: bool) -> Vec<u8> {
    const S: usize = 1080;
    let mut c = Canvas::new(S, S);
    draw(&mut c);
    let mut rgb = vec![0u8; S * S * 3];
    crate::canvas::snap_plate(&c);
    c.compose_into(&mut rgb);
    if (w, h) == (S, S) { return rgb; }
    resample_rgb(&rgb, S, S, w, h)
}

/// Bilinear resample of an RGB buffer, appended so this file stands alone: the same function lives in
/// kit_folktale.rs, and a kit that reaches into a sibling kit only builds when that sibling is in the
/// crate too. One kit, one file.
fn resample_rgb(src: &[u8], sw: usize, sh: usize, w: usize, h: usize) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 3];
    for y in 0..h {
        let sy = (y as f64 + 0.5) * sh as f64 / h as f64 - 0.5;
        let y0 = sy.floor().max(0.0) as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let fy = (sy - y0 as f64).clamp(0.0, 1.0);
        for x in 0..w {
            let sx = (x as f64 + 0.5) * sw as f64 / w as f64 - 0.5;
            let x0 = sx.floor().max(0.0) as usize;
            let x1 = (x0 + 1).min(sw - 1);
            let fx = (sx - x0 as f64).clamp(0.0, 1.0);
            for ch in 0..3 {
                let p = |xx: usize, yy: usize| src[(yy * sw + xx) * 3 + ch] as f64;
                let top = p(x0, y0) + (p(x1, y0) - p(x0, y0)) * fx;
                let bot = p(x0, y1) + (p(x1, y1) - p(x0, y1)) * fx;
                out[(y * w + x) * 3 + ch] = (top + (bot - top) * fy).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    out
}
