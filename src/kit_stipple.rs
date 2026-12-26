//! kit_stipple.rs: the stipple kit, ported from the engine's `stippleKit.ts` (0.18.0, 125 lines).
//! The sectioned nautilus as a TONE FIELD: no drawing here, only the question "how much ink belongs
//! at this point?", answered from the shell's real structure and one lamp. The stipple plate turns
//! that raster into dots.
//!
//! Geometry (median section of Nautilus pompilius): outer wall R(phi) = A * exp(B * phi) with the
//! whorl expanding ~3x per turn; each whorl is involute, sitting on the one before; septa every
//! DELTA of phi, each bowed back toward the apex; the last BODY of phi is the open body chamber.
//!
//! This kit is pure arithmetic - no canvas, no randomness - so the port is the function itself and
//! the proof is the raster, dumped from both sides and compared pixel for pixel. The plate cuts
//! dots from it with a plain deterministic pass; the kit's own scene (`stipple.ts`) places them with
//! variable-radius Poisson sampling, which is scene work and is not in the plate.
use crate::canvas::Canvas;
use crate::gallery::{self as gl, P};
use crate::texpass::Noise;

pub const KIT: &str = "stipple";

pub fn plates() -> usize { 1 }

pub fn manifest() -> &'static [(&'static str, &'static str)] {
    &[
        ("plate", "the sectioned nautilus as a stipple field: the kit's tone raster, cut into dots on hot-press paper"),
        ("shellTone", "shellTone(): whorl geometry, septa, siphuncle, chamber depth, the lamp's wrap light and the cast shadow, evaluated per pixel"),
        ("raster", "the raster is the kit's whole output: 0 = paper, 1 = the darkest cut face, and every tone in between"),
    ]
}

pub const A_FRAC: f64 = 0.418;
pub const POLE: P = [0.415, 0.405];
pub const SENSE: f64 = -1.0;
pub const TH0: f64 = 0.52;
pub const BOW: f64 = 0.5;
pub const SIPH: f64 = 0.47;
pub const WIDTH: f64 = 0.44;
pub const RMIN: f64 = 7.0;

fn b_coil() -> f64 { 3.0f64.ln() / (2.0 * std::f64::consts::PI) }
fn delta() -> f64 { 2.0 * std::f64::consts::PI / 11.0 }
fn body_len() -> f64 { 2.0 * std::f64::consts::PI * 0.36 }

fn clamp(v: f64, a: f64, b: f64) -> f64 { if v < a { a } else if v > b { b } else { v } }

/// the lamp: upper left, ~48 degrees up
fn lamp() -> [f64; 3] {
    let (x, y, z) = (-0.6f64, -0.66f64, 1.0f64);
    let l = (x * x + y * y + z * z).sqrt();
    [x / l, y / l, z / l]
}
fn ul() -> [f64; 2] { let l = lamp(); let lxy = (l[0] * l[0] + l[1] * l[1]).sqrt(); [l[0] / lxy, l[1] / lxy] }
fn cot() -> f64 { let l = lamp(); let lxy = (l[0] * l[0] + l[1] * l[1]).sqrt(); lxy / l[2] }
/// half vector for the nacre's flash
fn hh() -> [f64; 3] {
    let l = lamp();
    let (x, y, z) = (l[0], l[1], l[2] + 1.0);
    let n = (x * x + y * y + z * z).sqrt();
    [x / n, y / n, z / n]
}

fn septum_bow(s: f64) -> f64 { BOW * (std::f64::consts::PI * clamp(s, 0.0, 1.0).powf(0.85)).sin() }
fn aperture_at(s: f64) -> f64 { -0.1 * s * s + 0.05 * (1.0 - s) }

/// kind: 0 paper, 1 cut face (wall, septum, neck), 2 chamber floor, 3 siphuncle trough,
/// 4 outer rim sliver, 5 umbilical core
#[derive(Clone, Copy, Default)]
struct Hit { kind: u8, id: i32, s: f64, q: f64, h: f64, r: f64, th: f64, v: f64, body: bool, phi: f64 }

fn locate(w: f64, x: f64, y: f64, o: &mut Hit) {
    let tau = std::f64::consts::TAU;
    let a = A_FRAC * w;
    let b = b_coil();
    let (px, py) = (POLE[0] * w, POLE[1] * w);
    let (dx, dy) = (x - px, y - py);
    let r = dx.hypot(dy);
    let th = dy.atan2(dx);
    o.r = r; o.th = th; o.kind = 0; o.id = 0; o.body = false;
    if r < RMIN { o.kind = 5; return; }
    let u = (r / a).ln() / b;
    let pth = SENSE * (th - TH0);
    let mut phi = pth + tau * ((u - pth) / tau).ceil();
    if phi < u { phi += tau; }
    let r1 = a * (b * phi).exp();
    let r0 = r1 / 3.0;
    let h = r1 - r0;
    let s = (r - r0) / h;
    o.phi = phi; o.s = s; o.h = h;
    let lip = aperture_at(clamp(s, 0.0, 1.0));
    if phi > lip {
        // beyond the last whorl: paper, or the rounded outer surface seen as a sliver
        let rin = r0;
        let rim = 3.0 + 0.016 * rin;
        let beyond = r - rin;
        let ph2 = phi - tau;
        if ph2 <= aperture_at(0.99) && beyond < rim && beyond >= 0.0 {
            o.kind = 4; o.phi = ph2; o.q = beyond / rim; return;
        }
        return;
    }
    let tw = 0.026 * r1 + 1.1;
    let td = 0.006 * r1 + 0.7;
    let lip_px = (lip - phi) * r;
    if r1 - r < tw || r - r0 < td || lip_px < tw * 0.9 { o.kind = 1; return; }
    let last = -body_len();
    let d = delta();
    let v = (phi + d * septum_bow(s) - last) / d;
    o.v = v;
    let ts = 0.0042 * r1 + 1.25;
    if v > 0.0 {
        o.body = true; o.id = 1; o.q = v;
        if v * d * r < ts { o.kind = 1; return; }
        o.kind = 2; return;
    }
    let c = v.floor();
    let q = v - c;
    o.id = c as i32 - 10;
    o.q = q;
    if q.min(1.0 - q) * d * r * 0.93 < ts { o.kind = 1; return; }
    // the siphuncle: a trough (the tube cut open) with its wall, and the septal neck pointing back
    let ds = (s - SIPH).abs() * h;
    let rho = 0.036 * h + 1.6;
    if ds < rho { o.kind = 3; return; }
    if ds < rho + 2.1 + if q > 0.72 { 1.6 + 0.016 * h } else { 0.0 } { o.kind = 1; return; }
    o.kind = 2;
}

/// depth of the chamber floor below the cut, and its gradient across (s, q)
fn depth_sq(s: f64, q: f64, h: f64, body: bool, r: f64) -> f64 {
    let ss = clamp(s, 0.0, 1.0);
    let across = (1.0 - (2.0 * ss.powf(1.08) - 1.0).powi(2)).max(0.0).sqrt();
    let along = if body {
        clamp(q * delta() * r / (0.32 * h), 0.0, 1.0).sqrt()
    } else {
        (1.0 - (2.0 * q - 1.0).abs().powf(2.6)).max(0.0).sqrt()
    };
    WIDTH * h * across * along
}

/// The kit's whole output: the tone raster, 0 = paper .. 1 = the darkest cut face.
pub fn shell_tone(w: usize, h: usize) -> Vec<f32> {
    let wf = w as f64;
    let hf = h as f64;
    let mut raster = vec![0f32; (w * h) as usize];
    let a = A_FRAC * wf;
    let d = delta();
    let mut nz = Noise::new();
    let lampv = lamp();
    let ulv = ul();
    let hhv = hh();
    let c = cot();

    // THE CAST SHADOW: the half shell lies on its flank with the cut face as its flat top, so the
    // shadow is the silhouette swept away from the lamp by up to HT * cot(elevation).
    let g = 3usize;
    let gw = (wf / g as f64).ceil() as usize;
    let gh = (hf / g as f64).ceil() as usize;
    let mut solid = vec![0u8; gw * gh];
    let mut hit = Hit::default();
    for j in 0..gh {
        for i in 0..gw {
            locate(wf, i as f64 * 3.0 + 1.0, j as f64 * 3.0 + 1.0, &mut hit);
            solid[j * gw + i] = if hit.kind != 0 { 1 } else { 0 };
        }
    }
    let ht = 0.2 * a * 1.58;
    let tmax = ht * c;
    let in_s = |x: f64, y: f64| -> bool {
        let i = ((x - 1.0) / 3.0).round();
        let j = ((y - 1.0) / 3.0).round();
        if i < 0.0 || j < 0.0 { return false; }
        let (i, j) = (i as usize, j as usize);
        i < gw && j < gh && solid[j * gw + i] == 1
    };
    let mut shadow = vec![0f32; gw * gh];
    for j in 0..gh {
        for i in 0..gw {
            if solid[j * gw + i] == 1 { continue; }
            let (x, y) = (i as f64 * 3.0 + 1.0, j as f64 * 3.0 + 1.0);
            let mut near = -1.0f64;
            let mut t = 1.5f64;
            while t < tmax + 40.0 {
                if in_s(x + ulv[0] * t, y + ulv[1] * t) { near = t; break; }
                t += 1.5;
            }
            if near < 0.0 { continue; }
            let f = near / tmax;
            let body = clamp((1.12 - f) / 0.5, 0.0, 1.0);
            let contact = (-near / 9.0).exp();
            shadow[j * gw + i] = clamp(body * (0.5 - 0.14 * f) + 0.32 * contact, 0.0, 1.0) as f32;
        }
    }
    let sh_at = |x: f64, y: f64| -> f64 {
        let fx = (x - 1.0) / 3.0;
        let fy = (y - 1.0) / 3.0;
        let i = fx.floor();
        let j = fy.floor();
        let (aa, bb) = (fx - i, fy - j);
        let get = |ii: f64, jj: f64| -> f64 {
            if ii < 0.0 || jj < 0.0 || ii >= gw as f64 || jj >= gh as f64 { return 0.0; }
            shadow[jj as usize * gw + ii as usize] as f64
        };
        (get(i, j) * (1.0 - aa) + get(i + 1.0, j) * aa) * (1.0 - bb) + (get(i, j + 1.0) * (1.0 - aa) + get(i + 1.0, j + 1.0) * aa) * bb
    };

    let mut h2 = Hit::default();
    for y in 0..h {
        for x in 0..w {
            let k = y * w + x;
            locate(wf, x as f64 + 0.5, y as f64 + 0.5, &mut hit);
            let t: f64 = match hit.kind {
                0 => sh_at(x as f64, y as f64),
                5 => 0.42,
                1 => 0.035 + (nz.fractal(71, x as f64, y as f64, 0.02, 0.05, 2, 0.0) - 0.5) * 0.05,
                3 => 0.66,
                4 => {
                    // the rounded outside of the shell, turning away
                    let (nx, ny) = (hit.th.cos(), hit.th.sin());
                    let face = clamp(-(nx * ulv[0] + ny * ulv[1]) * 0.5 + 0.5, 0.0, 1.0);
                    let stripe = if hit.phi < -1.4 {
                        clamp((hit.phi * 7.5 + 2.2 * nz.fractal(9, x as f64, y as f64, 0.03, 0.03, 2, 0.0)).sin() * 3.0 - 1.6, 0.0, 1.0)
                    } else { 0.0 };
                    clamp(0.1 + 0.55 * face * face + 0.3 * stripe + 0.25 * hit.q, 0.0, 1.0)
                }
                _ => {
                    let (s, q, hh_, body, r) = (hit.s, hit.q, hit.h, hit.body, hit.r);
                    let e = 0.02;
                    let d0 = depth_sq(s, q, hh_, body, r);
                    let ds_ = (depth_sq(s + e, q, hh_, body, r) - depth_sq(s - e, q, hh_, body, r)) / (2.0 * e * hh_);
                    let dq_ = (depth_sq(s, q + e, hh_, body, r) - depth_sq(s, q - e, hh_, body, r)) / (2.0 * e * d * r);
                    let (cc, sn) = (hit.th.cos(), hit.th.sin());
                    let (tx, ty) = (-sn * SENSE, cc * SENSE);
                    let (mut nx, mut ny, mut nz2) = (ds_ * cc + dq_ * tx, ds_ * sn + dq_ * ty, 1.0);
                    let nl = (nx * nx + ny * ny + nz2 * nz2).sqrt();
                    nx /= nl; ny /= nl; nz2 /= nl;
                    let lam = clamp(nx * lampv[0] + ny * lampv[1] + nz2 * lampv[2], 0.0, 1.0);
                    // is this floor point in the shadow of the rim nearer the lamp?
                    locate(wf, x as f64 + 0.5 + lampv[0] / lampv[2] * d0, y as f64 + 0.5 + lampv[1] / lampv[2] * d0, &mut h2);
                    let lit = if h2.kind == 2 && h2.id == hit.id { 1.0 } else { 0.0 };
                    let spec = clamp(nx * hhv[0] + ny * hhv[1] + nz2 * hhv[2], 0.0, 1.0).powi(60) * lit;
                    let deep = clamp(d0 / (WIDTH * hh_), 0.0, 1.0);
                    let mut t = if lit > 0.5 {
                        0.1 + 0.62 * (1.0 - clamp(lam / lampv[2], 0.0, 1.0)).powf(1.15) + 0.08 * deep - 0.5 * spec * if body { 1.0 } else { 0.0 }
                    } else {
                        0.66 + 0.24 * deep - 0.1 * (1.0 - lam)
                    };
                    // the innermost camerae are too small for the pen to model
                    let small = clamp((60.0 - hh_) / 35.0, 0.0, 1.0);
                    t = t * (1.0 - small) + small * (0.62 - 0.3 * clamp((q - 0.45) / 0.5, 0.0, 1.0));
                    clamp(t, 0.0, 1.0)
                }
            };
            raster[k] = t as f32;
        }
    }
    raster
}

// ---------------------------------------------------------------- the plate: the raster, cut into dots
pub const INK: &str = "#15120e";
pub const PAPER: &str = "#fbfaf5";

pub fn plate(w: usize, h: usize, _t: f32, _probe: bool) -> Vec<u8> {
    let mut c = Canvas::new(w, h);
    c.clear(gl::rgba(PAPER, 1.0));
    let tone = shell_tone(w, h);
    let step = 3.0;
    let dot = 1.22;
    let mut y = 0.0;
    while y < h as f64 {
        let mut x = 0.0;
        while x < w as f64 {
            let i = (y as usize).min(h - 1) * w + (x as usize).min(w - 1);
            let t = tone[i] as f64;
            // the number of dots per square centimetre IS the tone: a jittered lattice whose
            // density follows the raster, the way the kit's own plate spends its pen
            let keep = clamp((t - 0.02) * 1.15, 0.0, 1.0);
            if keep > 0.0 {
                let jx = ((x * 12.9898 + y * 78.233).sin() * 43758.5453).fract().abs();
                let jy = ((x * 39.3468 + y * 11.135).sin() * 24634.6345).fract().abs();
                if jx < keep {
                    let (cx, cy) = (x + jy * 2.0, y + jx * 2.0);
                    let r = dot * (0.75 + 0.5 * jy);
                    let mut p = crate::canvas::Path::new();
                    p.move_to((cx + r) as f32, cy as f32);
                    for k in 1..=12 {
                        let a = k as f64 / 12.0 * std::f64::consts::TAU;
                        p.line_to((cx + a.cos() * r) as f32, (cy + a.sin() * r) as f32);
                    }
                    p.close();
                    c.fill(&p, &crate::canvas::Paint::solid(gl::rgba(INK, 0.55 + 0.45 * t)));
                }
            }
            x += step;
        }
        y += step;
    }
    let mut rgb = vec![0u8; w * h * 3];
    c.compose_into(&mut rgb);
    rgb
}
