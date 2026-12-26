// HALFTONE KIT, ported from art-engine 0.18.0 src/canvas-core/halftoneKit.ts (115 lines).
// What a newspaper press needs that the core does not have: a continuous-tone ORIGINAL held as two
// float separations (black and spot), an AM screen that turns one of them into irregular, ink-spread
// dots, the newsprint sheet with its fibres, and the ink-starve mottle of a press coming up to colour.
//
// The TypeScript holds separations in Float32Arrays and plates in cached Layers with getImageData /
// drawImage. This tree holds pixels as f32 RGBA (straight alpha, as texpass::paper reads them), so:
//   - the separations are the same two Vec<f32>;
//   - `over` reads a scratch canvas through `pixels()`;
//   - `plate_layer`'s ink spread is done BY HAND (box downsample, bilinear upsample, composed under
//     the crisp dots at 50%) because Canvas::draw_image takes a file path, not a canvas. That is the
//     engine's own downscale-then-upscale blur, written out.
// Divergence, named: the cache is the caller's business here - a plate draws each layer once, so the
// `env.cache` keys the TypeScript uses are not reproduced.
use crate::canvas::{Canvas, Paint, Path, Rgba};
use crate::gallery::clamp;
use crate::texpass::{self, Rng};

pub const KIT: &str = "halftone";
pub fn plates() -> usize { 1 }
pub fn manifest() -> &'static [(&'static str, &'static str)] {
    &[("Tone", "two float separations: black and spot"), ("toneAt", "bilinear read at a logical point"),
      ("over", "composite a painted surface over the separations"), ("ks", "a colour for a separation surface"),
      ("screenDots", "the AM screen: area-true dots, with gain"), ("inkDots", "irregular heptagon dots"),
      ("plateLayer", "dots inked once, with the wet halo of ink spreading"), ("newsprint", "the sheet and its fibres"),
      ("starve", "the press coming up to colour")]
}

pub fn smoothstep(a: f64, b: f64, v: f64) -> f64 { let t = clamp((v - a) / (b - a), 0.0, 1.0); t * t * (3.0 - 2.0 * t) }

// ---------------------------------------------------------------- the original: two separations
/// k = black density 0..1, s = spot density 0..1, both at w x h over the logical frame W x H
pub struct Tone { pub w: usize, pub h: usize, pub fw: f64, pub fh: f64, pub k: Vec<f32>, pub s: Vec<f32> }

impl Tone {
    pub fn new(w: usize, h: usize, fw: f64, fh: f64) -> Tone { Tone { w, h, fw, fh, k: vec![0.0; w * h], s: vec![0.0; w * h] } }
    /// bilinear read of one separation at a LOGICAL point
    pub fn at(&self, ch: &[f32], x: f64, y: f64) -> f64 {
        let fx = clamp((x / self.fw) * self.w as f64 - 0.5, 0.0, self.w as f64 - 1.001);
        let fy = clamp((y / self.fh) * self.h as f64 - 0.5, 0.0, self.h as f64 - 1.001);
        let (i, j) = (fx.floor() as usize, fy.floor() as usize);
        let (u, v) = (fx - i as f64, fy - j as f64);
        let a = j * self.w + i;
        let f = |q: f32| q as f64;
        (f(ch[a]) * (1.0 - u) + f(ch[a + 1]) * u) * (1.0 - v) + (f(ch[a + self.w]) * (1.0 - u) + f(ch[a + self.w + 1]) * u) * v
    }
}

/// Composite a painted surface over the separations: R = black, G = spot, A = coverage.
/// `tex` may alter the painted values per pixel (stone courses, weathering) and returns (k, s).
pub fn over(t: &mut Tone, painted: &Canvas, mut tex: Option<&mut dyn FnMut(f64, f64, f64, f64, f64) -> (f64, f64)>) {
    let sx = t.fw / t.w as f64;
    let sy = t.fh / t.h as f64;
    let px = painted.pixels();
    for j in 0..t.h {
        for i in 0..t.w {
            let p = (j * t.w + i) * 4;
            let a = px[p + 3] as f64;
            if a <= 0.0 { continue; }
            // the canvas stores premultiplied; getImageData hands back straight
            let mut k = (px[p] as f64 / a) as f64;
            let mut s = (px[p + 1] as f64 / a) as f64;
            let mat = (px[p + 2] as f64 / a) as f64;
            if let Some(f) = tex.as_mut() { let (nk, ns) = f((i as f64 + 0.5) * sx, (j as f64 + 0.5) * sy, mat, k, s); k = nk; s = ns; }
            let q = j * t.w + i;
            t.k[q] = (t.k[q] as f64 * (1.0 - a) + k * a) as f32;
            t.s[q] = (t.s[q] as f64 * (1.0 - a) + s * a) as f32;
        }
    }
}

/// a colour for painting a separation surface: black density k, spot density s, material m
pub fn ks(k: f64, s: f64, m: f64, a: f64) -> Rgba {
    [clamp(k, 0.0, 1.0) as f32, clamp(s, 0.0, 1.0) as f32, m as f32, a as f32]
}

// ---------------------------------------------------------------- the screen
/// A newspaper AM screen: dots on a rotated grid, area proportional to tone. On newsprint the finest
/// highlight dots do not hold, and every dot GAINS as the ink soaks sideways into the fibres, so the
/// shadows plug toward solid. `fan` is the paper's fan-out: the sheet stretches across its width.
pub type Dot = (f64, f64, f64);

pub fn screen_dots(b: [f64; 4], pitch: f64, ang: f64, tone: impl Fn(f64, f64) -> f64, gain: f64, fan: f64) -> Vec<Dot> {
    let a = ang * std::f64::consts::PI / 180.0;
    let (c, sn) = (a.cos(), a.sin());
    let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let r = (b[2] - b[0]).hypot(b[3] - b[1]) / 2.0 + pitch;
    let mut out: Vec<Dot> = Vec::new();
    let mut u = -r;
    while u <= r {
        let mut v = -r;
        while v <= r {
            let x = cx + u * c - v * sn;
            let y = cy + u * sn + v * c;
            v += pitch;
            if x < b[0] - pitch || x > b[2] + pitch || y < b[1] - pitch || y > b[3] + pitch { continue; }
            let t = clamp(tone(x, y), 0.0, 1.0);
            if t < 0.045 { continue; }
            // area-true, swelling past 70% so the dots join into a solid with pinholes, then the gain
            let rr = pitch * ((t / std::f64::consts::PI).sqrt() + 0.17 * t * t * t) + gain * (0.5 + 2.0 * t * (1.0 - t));
            out.push((x + (x - b[0]) * fan, y, rr));
        }
        u += pitch;
    }
    out
}

/// Ink the dots: each an irregular heptagon, its radius bitten by a fixed per-dot hash, so no two
/// dots are the same shape and the pattern never looks like a vector grid.
pub fn ink_dots(c: &mut Canvas, dots: &[Dot], seed: f64, colour: Rgba) {
    // ONE PATH PER DOT. The TypeScript puts every heptagon in one path and fills once; in this
    // rasteriser that fills the space BETWEEN distant subpaths as well as the dots (a multi-subpath
    // NonZero fill), which is what made the plate blotchy. Per-dot paths are the same picture as the
    // engine's and avoid the question. Reported to the port agent as a rasteriser finding.
    for (x, y, r) in dots {
        let mut path = Path::new();
        if *r < 0.35 { continue; }
        let h = ((x * 12.9898 + y * 78.233 + seed).sin() * 43758.5453).abs();
        let n = 7;
        let a0 = (h % 1.0) * 6.283;
        for k in 0..=n {
            let a = a0 + (k as f64 / n as f64) * 6.283;
            let w = 1.0 + 0.14 * (a * 2.0 + h).sin() + 0.08 * (a * 3.0 + h * 1.7).sin();
            let px = (x + a.cos() * r * w) as f32;
            let py = (y + a.sin() * r * w) as f32;
            if k == 0 { path.move_to(px, py) } else { path.line_to(px, py) }
        }
        path.close();
        c.fill(&path, &Paint::solid(colour));
    }
}

/// a box downsample of a canvas into a small buffer (the first half of the engine's blur)
fn box_down(px: &[f32], w: usize, h: usize, q: usize, qh: usize) -> Vec<[f32; 4]> {
    // AREA-WEIGHTED box: each destination pixel integrates its exact source span with fractional
    // weights at the edges. The integer-aligned version this replaces gave footprints that jump between
    // 6 and 7 source pixels, which thickens the halo - 13% more ink than the engine laid down, and wider
    // on the outside of every dot. Chrome weights the edges; so does this. Premultiplied throughout, so
    // averaging RGB and A together is the correct area filter.
    let mut out = vec![[0.0f32; 4]; q * qh];
    let sx = w as f64 / q as f64;
    let sy = h as f64 / qh as f64;
    for j in 0..qh {
        let y0 = j as f64 * sy;
        let y1 = y0 + sy;
        for i in 0..q {
            let x0 = i as f64 * sx;
            let x1 = x0 + sx;
            let mut acc = [0.0f64; 4];
            let mut tot = 0.0f64;
            let mut y = y0.floor() as usize;
            while (y as f64) < y1 && y < h {
                let wy = ((y as f64 + 1.0).min(y1) - (y as f64).max(y0)).max(0.0);
                if wy > 0.0 {
                    let mut x = x0.floor() as usize;
                    while (x as f64) < x1 && x < w {
                        let wx = ((x as f64 + 1.0).min(x1) - (x as f64).max(x0)).max(0.0);
                        let wgt = wx * wy;
                        if wgt > 0.0 {
                            let p = (y * w + x) * 4;
                            for k in 0..4 { acc[k] += px[p + k] as f64 * wgt; }
                            tot += wgt;
                        }
                        x += 1;
                    }
                }
                y += 1;
            }
            if tot > 0.0 {
                for k in 0..4 { out[j * q + i][k] = (acc[k] / tot) as f32; }
            }
        }
    }
    out
}

/// bilinear upsample of the small buffer into a canvas, multiplied by `alpha` (the second half)
fn bilinear_up(c: &mut Canvas, small: &[[f32; 4]], q: usize, qh: usize, w: usize, h: usize, alpha: f32) {
    let px = c.pixels_mut();
    for y in 0..h {
        let fy = ((y as f64 + 0.5) / h as f64 * qh as f64 - 0.5).max(0.0);
        let j = (fy.floor() as usize).min(qh - 1);
        let j2 = (j + 1).min(qh - 1);
        let v = fy - j as f64;
        for x in 0..w {
            let fx = ((x as f64 + 0.5) / w as f64 * q as f64 - 0.5).max(0.0);
            let i = (fx.floor() as usize).min(q - 1);
            let i2 = (i + 1).min(q - 1);
            let u = fx - i as f64;
            let mut o = [0.0f32; 4];
            for k in 0..4 {
                let a = small[j * q + i][k] as f64 * (1.0 - u) + small[j * q + i2][k] as f64 * u;
                let b = small[j2 * q + i][k] as f64 * (1.0 - u) + small[j2 * q + i2][k] as f64 * u;
                o[k] = ((a * (1.0 - v) + b * v) as f32) * alpha;
            }
            let p = (y * w + x) * 4;
            // source-over, premultiplied in and out
            let sa = o[3];
            let da = px[p + 3];
            let na = sa + da * (1.0 - sa);
            for k in 0..3 { px[p + k] = o[k] + px[p + k] * (1.0 - sa); }
            px[p + 3] = na;
        }
    }
}

/// A plate: its dots inked once onto a full-size transparent layer, with the soft wet halo of ink
/// spreading into newsprint (a blurred copy of the same dots, never the dots drawn twice).
pub fn plate_layer(dw: usize, dh: usize, dots: &[Dot], colour: Rgba, spread: f64, seed: f64) -> Canvas {
    let mut l = Canvas::new(dw, dh);
    ink_dots(&mut l, dots, seed, colour);
    let q = (dw as f64 / (spread * 2.2)).round().max(1.0) as usize;
    let qh = ((q * dh) as f64 / dw as f64).round().max(1.0) as usize;
    let small = box_down(l.pixels(), dw, dh, q, qh);
    // the halo goes UNDER the crisp dots: draw it first into a fresh canvas, then the dots over it
    let mut out = Canvas::new(dw, dh);
    bilinear_up(&mut out, &small, q, qh, dw, dh, 0.5);
    let src = l.pixels().to_vec();
    let dst = out.pixels_mut();
    for i in 0..(dw * dh) {
        let p = i * 4;
        let sa = src[p + 3];
        let da = dst[p + 3];
        let na = sa + da * (1.0 - sa);
        for k in 0..3 { dst[p + k] = src[p + k] + dst[p + k] * (1.0 - sa); }
        dst[p + 3] = na;
    }
    out
}

// ---------------------------------------------------------------- the sheet
pub const NEWSPRINT: [f64; 3] = [230.0, 223.0, 204.0]; // #e6dfcc

/// Newsprint: groundwood pulp, unbleached, so it is grey-cream and full of short dark fibres.
pub fn newsprint(c: &mut Canvas, w: f64, h: f64) {
    let p = Path::rect(0.0, 0.0, w as f32, h as f32);
    c.fill(&p, &Paint::solid([NEWSPRINT[0] as f32 / 255.0, NEWSPRINT[1] as f32 / 255.0, NEWSPRINT[2] as f32 / 255.0, 1.0]));
    {
        let px = c.pixels();
        let q = (10 * w as usize + 10) * 4;
    }
    // a slow cloud in the pulp: newsprint is never one flat colour
    {
        let mut n = texpass::Noise::new();
        let px = c.pixels_mut();
        for y in 0..h as usize {
            for x in 0..w as usize {
                let v = n.fractal(301, x as f64, y as f64, 0.006, 0.006, 3, 512.0) - 0.5;
                let g = n.fractal(302, x as f64, y as f64, 0.35, 0.35, 1, 512.0) - 0.5;
                // THE BUG: the engine's newsprint works on getImageData, 0..255, so `v*16 + g*7` is
                // a handful of LEVELS. This tree's pixels are 0..1 floats, so the same expression
                // adds 8.0 to a 1.0 channel and saturates the paper. Divide by 255, and clamp in the
                // same unit so nothing can ever saturate a channel again.
                let o = ((v * 16.0 + g * 7.0).max(-12.0).min(12.0) / 255.0) as f32;
                let q = (y * w as usize + x) * 4;
                px[q] += o;
                px[q + 1] += o;
                px[q + 2] += o * 1.2;
            }
        }
    }
    {
        let px = c.pixels();
        let q = (10 * w as usize + 10) * 4;
    }
    // short dark groundwood fibres, most tiny, a few longer
    let mut r = Rng::new(303);
    let area = w * h;
    let mut i = 0.0;
    while i < area / 900.0 {
        let x = r.next() * w;
        let y = r.next() * h;
        let len = 1.5 + r.next().powi(3) * 12.0;
        let a = r.next() * 6.283;
        let bend = (r.next() - 0.5) * 0.9;
        let dark = r.next() < 0.8;
        let col = if dark {
            let al = 0.1 + r.next() * 0.22;
            [92.0 / 255.0, 78.0 / 255.0, 58.0 / 255.0, al as f32]
        } else {
            let al = 0.3 + r.next() * 0.4;
            [250.0 / 255.0, 246.0 / 255.0, 236.0 / 255.0, al as f32]
        };
        let lw = 0.35 + r.next() * 0.5;
        let mut path = Path::new();
        path.move_to(x as f32, y as f32);
        path.quad_to((x + (a + bend).cos() * len * 0.5) as f32, (y + (a + bend).sin() * len * 0.5) as f32,
                     (x + a.cos() * len) as f32, (y + a.sin() * len) as f32);
        c.stroke(&path, lw as f32, &Paint::solid(col));
        i += 1.0;
    }
    // shives: bark flecks
    let mut i = 0.0;
    while i < area / 60000.0 {
        let x = r.next() * w;
        let y = r.next() * h;
        let s = 0.6 + r.next() * 1.1;
        let al = 0.25 + r.next() * 0.3;
        let p = Path::circle(x as f32, y as f32, s as f32);
        c.fill(&p, &Paint::solid([70.0 / 255.0, 55.0 / 255.0, 40.0 / 255.0, al as f32]));
        i += 1.0;
    }
}

/// A press coming up to colour lays ink unevenly: streaks running with the feed. Knocked OUT of a
/// plate by how starved it is.
pub fn starve(c: &mut Canvas, rect: [f64; 4], amount: f64, shift: (f64, f64)) {
    if amount <= 0.001 { return; }
    let (w, h) = c.size();
    let mut n = texpass::Noise::new();
    let px = c.pixels_mut();
    let (x0, y0) = (rect[0].max(0.0) as usize, rect[1].max(0.0) as usize);
    let (x1, y1) = ((rect[2] as usize).min(w), (rect[3] as usize).min(h));
    for y in y0..y1 {
        for x in x0..x1 {
            let sx = (x as f64 / 1.6 - shift.0) + 10.0;
            let sy = (y as f64 / 1.6 - shift.1) + 10.0;
            let v = n.fractal(311, sx, sy, 0.09, 0.012, 3, 256.0) * 0.7 + n.fractal(312, sx, sy, 0.5, 0.5, 1, 256.0) * 0.3;
            let a = (255.0 * clamp((v - 0.38) * 3.5, 0.0, 1.0)) as f64;
            let cut = a / 255.0 * amount;
            let q = (y * w + x) * 4;
            for k in 0..4 { px[q + k] *= (1.0 - cut) as f32; }
        }
    }
}

/// THE DRIVER PLATE: what harness/halftone/plate.ts draws. 720x1280.
pub fn plate(w: usize, h: usize, t: f32, probe: bool) -> Vec<u8> {
    let (fw, fh) = (720.0, 1280.0);
    let s = w as f64 / fw;
    let mut c = Canvas::new(w, h);
    c.scale(s as f32, s as f32);
    newsprint(&mut c, fw, fh);
    // the original: a painted subject, two separations
    let (tw, th) = (180usize, 320usize);
    let mut tone = Tone::new(tw, th, fw, fh);
    {
        let mut paint = Canvas::new(tw, th);
        // a lit sphere over a floor, painted in k/s: R = black, G = spot, B = material
        for j in 0..th {
            for i in 0..tw {
                let x = (i as f64 + 0.5) / tw as f64;
                let y = (j as f64 + 0.5) / th as f64;
                let (dx, dy) = ((x - 0.5) * 2.2, (y - 0.36) * 2.2);
                let d = (dx * dx + dy * dy).sqrt();
                let q = (j * tw + i) * 4;
                let px = paint.pixels_mut();
                if d < 0.42 {
                    let lit = clamp(1.0 - d * 1.05, 0.0, 1.0);
                    let k = (0.82 - lit * 0.72).max(0.0);
                    px[q] = k as f32;
                    px[q + 1] = (lit * 0.55) as f32;
                    px[q + 2] = 1.0;
                    px[q + 3] = 1.0;
                } else if y > 0.62 {
                    let k = (0.16 + (y - 0.62) * 0.45).min(0.42);
                    px[q] = k as f32;
                    px[q + 1] = 0.0;
                    px[q + 2] = 2.0;
                    px[q + 3] = 1.0;
                }
            }
        }
        over(&mut tone, &paint, None);
    }
    // the two plates: black at 45 degrees, spot at 15
    let dots_k = screen_dots([0.0, 0.0, fw, fh], 6.5, 45.0, |x, y| tone.at(&tone.k, x, y), 0.55, 0.02);
    let dots_s = screen_dots([0.0, 0.0, fw, fh], 7.4, 15.0, |x, y| tone.at(&tone.s, x, y), 0.45, 0.02);
    let dw = (fw * s) as usize;
    let dh = (fh * s) as usize;
    if probe {
        // ISOLATION: the dots alone, straight onto the newsprint. No plate_layer, no starve.
        ink_dots(&mut c, &dots_k, 11.0, [0.10, 0.09, 0.09, 1.0]);
        ink_dots(&mut c, &dots_s, 23.0, [0.80, 0.18, 0.15, 1.0]);
        let mut rgb = vec![255u8; w * h * 3];
        c.compose_into(&mut rgb);
        return rgb;
    }
    let black = plate_layer(dw, dh, &dots_k, [0.10, 0.09, 0.09, 1.0], 3.0, 11.0);
    let spot = plate_layer(dw, dh, &dots_s, [0.80, 0.18, 0.15, 1.0], 3.0, 23.0);
    {
        let src = black.pixels().to_vec();
        let dst = c.pixels_mut();
        for i in 0..(dw * dh) {
            let p = i * 4;
            let sa = src[p + 3];
            let da = dst[p + 3];
            for k in 0..3 { dst[p + k] = src[p + k] + dst[p + k] * (1.0 - sa); }
            dst[p + 3] = sa + da * (1.0 - sa);
        }
    }
    {
        let src = spot.pixels().to_vec();
        let dst = c.pixels_mut();
        for i in 0..(dw * dh) {
            let p = i * 4;
            let sa = src[p + 3];
            let da = dst[p + 3];
            for k in 0..3 { dst[p + k] = src[p + k] + dst[p + k] * (1.0 - sa); }
            dst[p + 3] = sa + da * (1.0 - sa);
        }
    }
    starve(&mut c, [0.0, 0.0, dw as f64, dh as f64], 0.10, (0.0, 0.0));
    let _ = (t, probe);
    let mut rgb = vec![255u8; w * h * 3];
    c.compose_into(&mut rgb);
    rgb
}

/// STAGE-BY-STAGE INK ACCOUNTING for the wet halo, used to find which stage diverges from the engine.
/// Additive: nothing in the file contract calls this. Darkness is measured as the ink that would appear
/// composited over white, so a premultiplied buffer and an opaque canvas are directly comparable.
pub fn halo_stages(dw: usize, dh: usize, dot: Dot, spread: f64, seed: f64, colour: Rgba) -> [f64; 4] {
    let dark_px = |px: &[f32], n: usize| -> f64 {
        let mut t = 0.0f64;
        for i in 0..n {
            let a = px[i * 4 + 3] as f64;
            for k in 0..3 { t += 255.0 * (1.0 - (px[i * 4 + k] as f64 + (1.0 - a))); }
        }
        t / 3.0
    };
    let dark_small = |s: &[[f32; 4]]| -> f64 {
        let mut t = 0.0f64;
        for p in s {
            let a = p[3] as f64;
            for k in 0..3 { t += 255.0 * (1.0 - (p[k] as f64 + (1.0 - a))); }
        }
        t / 3.0
    };
    // 1: the crisp dot layer
    let mut l = Canvas::new(dw, dh);
    ink_dots(&mut l, &[dot], seed, colour);
    let d1 = dark_px(l.pixels(), dw * dh);
    // 2: the intermediate
    let q = (dw as f64 / (spread * 2.2)).round().max(1.0) as usize;
    let qh = ((q * dh) as f64 / dw as f64).round().max(1.0) as usize;
    let small = box_down(l.pixels(), dw, dh, q, qh);
    let d2 = dark_small(&small);
    // 3: the upscaled halo at 0.5
    let mut out = Canvas::new(dw, dh);
    bilinear_up(&mut out, &small, q, qh, dw, dh, 0.5);
    let d3 = dark_px(out.pixels(), dw * dh);
    // 4: the assembled layer - dots over halo
    {
        let src = l.pixels().to_vec();
        let dst = out.pixels_mut();
        for i in 0..(dw * dh) {
            let p = i * 4;
            let sa = src[p + 3];
            let da = dst[p + 3];
            for k in 0..3 { dst[p + k] = src[p + k] + dst[p + k] * (1.0 - sa); }
            dst[p + 3] = sa + da * (1.0 - sa);
        }
    }
    let d4 = dark_px(out.pixels(), dw * dh);
    [d1, d2, d3, d4]
}
