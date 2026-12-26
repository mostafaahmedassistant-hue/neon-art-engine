// LAUNCH KIT. The pieces of the launch film that are not artwork, ported from the engine's
// `launchKit.ts` (350 lines, 0.18.0): timing curves, a camera, an ink blot and a pointer.
//
// Ported here: clamp, ramp, lerp, lerpP, inOut, out3, in3, expo, spring, press, the Cam type with
// camLerp (zoom travels in log space or it lurches) and toScreen, rr, blot and pointer.
//
// NOT ported, and named in STATE.md rather than faked:
//   - plateLayer: it draws another whole film into an offscreen surface, so it needs the film
//     renderer, not this kit. Every plate in the launch film is a real film drawn live by its code.
//   - drawChatFrame and every SANS/MONO call: the engine sets its type in CSS fonts ("Avenir Next",
//     "SF Mono"), which this renderer does not have; drawing them in a baked face would be a
//     different picture wearing the same numbers.
//   - softShadow: it stacks five rounded rects at low alpha, which is exact only where the engine's
//     own soften is; a shadow here would need that pass, so the plate does not claim one.
use crate::canvas::{Canvas, Paint, Path};
use crate::gallery::{self, P};
use crate::texpass::Noise;

pub const KIT: &str = "launch";

pub const C_BG: &str = "#ece6da";
pub const C_INK: &str = "#1d1a16";
pub const C_SOFT: &str = "#6f675c";
pub const C_MUTE: &str = "#a39a8c";
pub const C_ACCENT: &str = "#d4622b";
pub const C_ACCENT_DEEP: &str = "#a9471a";

// ---------------------------------------------------------------- time
pub fn clamp(v: f64, a: f64, b: f64) -> f64 { v.max(a).min(b) }
pub fn ramp(f: f64, a: f64, b: f64) -> f64 { clamp((f - a) / (b - a), 0.0, 1.0) }
pub fn lerp(a: f64, b: f64, t: f64) -> f64 { a + (b - a) * t }
pub fn lerp_p(a: P, b: P, t: f64) -> P { [lerp(a[0], b[0], t), lerp(a[1], b[1], t)] }

pub fn in_out(t: f64) -> f64 { let c = clamp(t, 0.0, 1.0); if c < 0.5 { 4.0 * c * c * c } else { 1.0 - (-2.0 * c + 2.0).powi(3) / 2.0 } }
pub fn out3(t: f64) -> f64 { 1.0 - (1.0 - clamp(t, 0.0, 1.0)).powi(3) }
pub fn in3(t: f64) -> f64 { clamp(t, 0.0, 1.0).powi(3) }

/// expo in/out: the camera move of motion design, slow off the mark, fast through, slow landing
pub fn expo(t: f64) -> f64 {
    let c = clamp(t, 0.0, 1.0);
    if c == 0.0 { 0.0 } else if c == 1.0 { 1.0 } else if c < 0.5 { 2f64.powf(20.0 * c - 10.0) / 2.0 } else { (2.0 - 2f64.powf(-20.0 * c + 10.0)) / 2.0 }
}

/// a closed-form damped spring step: 0 before t0, settles to 1. zeta < 1 overshoots a little.
pub fn spring(f: f64, t0: f64, omega: f64, zeta: f64) -> f64 {
    let t = f - t0;
    if t <= 0.0 { return 0.0; }
    let wd = omega * (1.0 - zeta * zeta).sqrt();
    1.0 - (-zeta * omega * t).exp() * ((wd * t).cos() + ((zeta * omega) / wd) * (wd * t).sin())
}

/// a press: 0 -> dips toward 1 -> springs back past 0 and settles
pub fn press(f: f64, down: f64, up: f64) -> f64 {
    if f < down { 0.0 } else if f < up { out3((f - down) / (up - down)) } else { 1.0 - spring(f, up, 0.55, 0.45) }
}

// ---------------------------------------------------------------- camera
/// world coordinates are the 1920x1080 frame; the camera looks at `c` with magnification `z`
#[derive(Clone, Copy)]
pub struct Cam { pub c: P, pub z: f64 }

pub const HOME: Cam = Cam { c: [960.0, 540.0], z: 1.0 };

pub fn cam_lerp(a: Cam, b: Cam, t: f64) -> Cam {
    let z = (lerp(a.z.ln(), b.z.ln(), t)).exp(); // zoom travels in log space or it lurches
    // keep the path of the centre steady on screen, not in world: weight it by the zoom
    let w = (z - a.z) / if (b.z - a.z) != 0.0 { b.z - a.z } else { 1.0 };
    Cam { z, c: lerp_p(a.c, b.c, if (b.z - a.z).abs() < 1e-6 { t } else { clamp(w, 0.0, 1.0) }) }
}

pub fn to_screen(cam: Cam, p: P, w: f64, h: f64) -> P { [w / 2.0 + (p[0] - cam.c[0]) * cam.z, h / 2.0 + (p[1] - cam.c[1]) * cam.z] }

// ---------------------------------------------------------------- shapes
/// a rounded rectangle as a path
pub fn rr(x: f64, y: f64, w: f64, h: f64, r: f64) -> Path { Path::rrect(x as f32, y as f32, w as f32, h as f32, r.min(w / 2.0).min(h / 2.0) as f32) }

/// an ink blot of radius R about c: a wobbling rim, seeded
pub fn blot(c: P, r: f64, seed: i64, n: usize) -> Vec<P> {
    let mut noise = Noise::new();
    (0..n).map(|i| {
        let a = (i as f64 / n as f64) * std::f64::consts::PI * 2.0;
        let k = noise.fractal(seed, a.cos() * 1.6 + 5.0, a.sin() * 1.6 + 5.0, 1.0, 1.0, 3, 0.0);
        let rr = r * (0.9 + 0.22 * k);
        [c[0] + a.cos() * rr, c[1] + a.sin() * rr]
    }).collect()
}

/// the pointer: a dark arrow with a light edge, squashed a little when pressed
pub fn pointer(c: &mut Canvas, p: P, down: f64, s: f64) {
    let k = s * (1.0 - 0.12 * down);
    let shape: [[f64; 2]; 7] = [[0.0, 0.0], [0.0, 25.0], [6.4, 19.2], [10.6, 29.0], [14.8, 27.2], [10.8, 17.8], [19.0, 17.8]];
    c.save();
    c.translate(p[0] as f32, p[1] as f32);
    c.scale(k as f32, k as f32);
    let shadow: Vec<P> = shape.iter().map(|q| [q[0] + 1.2, q[1] + 2.0]).collect();
    c.fill(&gallery::trace(&shadow, true), &Paint::solid(gallery::rgba("#000000", 0.18)));
    let path = gallery::trace(&shape.map(|q| [q[0], q[1]]), true);
    c.fill(&path, &Paint::solid(gallery::rgba("#111111", 1.0)));
    c.stroke(&path, 1.6, &Paint::solid(gallery::rgba("#ffffff", 1.0)));
    c.restore();
}

// ---------------------------------------------------------------- the plate
fn draw(c: &mut Canvas) {
    c.clear(gallery::rgba(C_BG, 1.0));
    let poly = |c: &mut Canvas, pts: &[[f64; 2]], col: &str, w: f64| {
        let mut p = Path::new();
        for (i, q) in pts.iter().enumerate() {
            if i == 0 { p.move_to(q[0] as f32, q[1] as f32); } else { p.line_to(q[0] as f32, q[1] as f32); }
        }
        c.stroke(&p, w as f32, &Paint::solid(gallery::rgba(col, 1.0)));
    };
    let curve = |c: &mut Canvas, f: &dyn Fn(f64) -> f64, x0: f64, y0: f64, w: f64, h: f64, col: &str| {
        let pts: Vec<[f64; 2]> = (0..=60).map(|i| { let u = i as f64 / 60.0; [x0 + u * w, y0 + h - f(u) * h] }).collect();
        poly(c, &pts, col, 3.0);
    };
    curve(c, &|u| in_out(u), 50.0, 60.0, 150.0, 140.0, C_ACCENT);
    curve(c, &|u| out3(u), 220.0, 60.0, 150.0, 140.0, C_INK);
    curve(c, &|u| in3(u), 390.0, 60.0, 150.0, 140.0, C_SOFT);
    curve(c, &|u| expo(u), 560.0, 60.0, 150.0, 140.0, C_ACCENT_DEEP);
    curve(c, &|u| clamp(spring(u * 30.0, 0.0, 0.45, 0.72), 0.0, 1.0), 730.0, 60.0, 150.0, 140.0, C_INK);
    curve(c, &|u| clamp(press(u * 30.0, 6.0, 16.0), 0.0, 1.0), 900.0, 60.0, 130.0, 140.0, C_SOFT);

    // the camera move: home to a pushed-in view, the grid's spacing following the zoom
    let a = HOME;
    let b = Cam { c: [1180.0, 470.0], z: 2.4 };
    for i in 0..=4 {
        let cam = cam_lerp(a, b, i as f64 / 4.0);
        let s = cam.z;
        for gx in 0..6 {
            for gy in 0..3 {
                let p = to_screen(cam, [900.0 + gx as f64 * 60.0, 300.0 + gy as f64 * 60.0], 1080.0, 540.0);
                c.stroke(&Path::rect((p[0] - 8.0 * s) as f32, (p[1] - 8.0 * s) as f32, (16.0 * s) as f32, (16.0 * s) as f32), 1.0, &Paint::solid(gallery::rgba(C_MUTE, 1.0)));
            }
        }
    }
    // the blot, three seeds, and the pointer at rest and pressed
    for (x, y, r, s) in [(260.0, 800.0, 120.0, 7i64), (520.0, 860.0, 90.0, 8), (820.0, 820.0, 110.0, 9)] {
        let pts = blot([x, y], r, s, 96);
        c.fill(&gallery::trace(&pts, true), &Paint::solid(gallery::rgba(C_INK, 1.0)));
    }
    pointer(c, [300.0, 960.0], 0.0, 1.35);
    pointer(c, [380.0, 960.0], 1.0, 1.35);
    c.stroke(&rr(60.0, 700.0, 200.0, 120.0, 18.0), 1.5, &Paint::solid(gallery::rgba(C_SOFT, 1.0)));
    c.fill(&rr(640.0, 690.0, 120.0, 60.0, 12.0), &Paint::solid(gallery::rgba(C_ACCENT, 0.25)));
}

pub fn plates() -> usize { 1 }

pub fn manifest() -> &'static [(&'static str, &'static str)] {
    &[("launch", "the launch kit's arithmetic and geometry: six time curves, a spring and a press, a camera move over a grid, an ink blot at three seeds and the pointer at rest and pressed. plateLayer (film-in-film), the CSS-font chat frame and softShadow are not ported and are named in STATE")]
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
