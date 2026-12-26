//! kit_scratchboard.rs: the scratchboard kit, ported from the engine's `scratchboardKit.ts`
//! (0.18.0, 163 lines). The lynx as FIELDS, no marks: where the animal is (`part`), how much
//! moonlight reaches each point of its fur (`tone`: 0 = the board stays black, 1 = scraped to white
//! clay), which way the fur lies there (`ang`), and how long the hair is (`len`). The plate cuts
//! marks from them.
//!
//! Ported whole: the authored anatomy (head, ears, tufts, body, eyes, nose leather), `eyeOutline`,
//! the grid fills, the chamfer distance transform, the markings, the fur-flow anchors with their
//! inverse-distance weighting, the height field and its shading, and the blur that keeps anatomy
//! from having creases. The cut itself belongs to the scene (`scratchboard.ts`); the plate cuts a
//! flick per sample point, which is what the scene does at its simplest.
use crate::canvas::Canvas;
use crate::gallery::{self as gl, P};

pub const KIT: &str = "scratchboard";

pub fn plates() -> usize { 1 }

pub fn manifest() -> &'static [(&'static str, &'static str)] {
    &[
        ("plate", "the lynx in moonlight: the kit's four fields (part, tone, ang, len) with a cut flick per sample point, white clay scraped out of black ink"),
        ("field", "lynxField(): anatomy, markings, the height field, the moon's wrap lighting and a cast-shadow march, all at grid resolution"),
        ("flow", "the fur-flow anchors: inverse-distance weighted direction and hair length, with the muzzle radiating from under the nose"),
    ]
}

pub const BOARD: &str = "#0c0b0a";
pub const CLAY: &str = "#ebe5d8";

fn clamp(v: f64, a: f64, b: f64) -> f64 { if v < a { a } else if v > b { b } else { v } }
fn sstep(a: f64, b: f64, v: f64) -> f64 { let t = clamp((v - a) / (b - a), 0.0, 1.0); t * t * (3.0 - 2.0 * t) }

// ---------------------------------------------------------------- authored shapes (1080 space)
pub fn head() -> Vec<P> {
    vec![
        [400.0, 342.0], [384.0, 374.0], [352.0, 410.0], [322.0, 452.0], [306.0, 500.0], [308.0, 548.0],
        [320.0, 600.0], [338.0, 650.0], [360.0, 700.0], [382.0, 746.0], [408.0, 722.0], [446.0, 724.0],
        [480.0, 750.0], [512.0, 722.0], [546.0, 706.0], [566.0, 712.0], [588.0, 706.0], [622.0, 728.0],
        [654.0, 748.0], [686.0, 722.0], [724.0, 736.0], [748.0, 690.0], [760.0, 650.0], [768.0, 610.0],
        [786.0, 560.0], [798.0, 506.0], [794.0, 456.0], [778.0, 410.0], [758.0, 376.0], [742.0, 348.0],
        [700.0, 302.0], [640.0, 282.0], [566.0, 276.0], [494.0, 284.0], [440.0, 302.0], [412.0, 322.0],
    ]
}
pub fn ear_n() -> Vec<P> { vec![[392.0, 352.0], [392.0, 290.0], [396.0, 230.0], [403.0, 184.0], [410.0, 156.0], [418.0, 152.0], [440.0, 188.0], [466.0, 236.0], [492.0, 290.0], [440.0, 306.0]] }
pub fn ear_f() -> Vec<P> { vec![[642.0, 290.0], [670.0, 236.0], [698.0, 190.0], [716.0, 158.0], [724.0, 152.0], [732.0, 176.0], [738.0, 232.0], [744.0, 296.0], [748.0, 356.0], [700.0, 304.0]] }
pub fn body_poly() -> Vec<P> {
    vec![
        [330.0, 500.0], [312.0, 600.0], [282.0, 700.0], [224.0, 800.0], [124.0, 900.0], [10.0, 970.0],
        [-30.0, 990.0], [-30.0, 1110.0], [1110.0, 1110.0], [1110.0, 940.0], [1060.0, 900.0], [960.0, 820.0],
        [880.0, 730.0], [830.0, 640.0], [796.0, 540.0], [700.0, 700.0], [566.0, 720.0], [430.0, 700.0],
    ]
}
pub struct Eye { pub inner: P, pub top: P, pub outer: P, pub bottom: P, pub pupil: P, pub pr: f64 }
pub const EYE_N: Eye = Eye { inner: [528.0, 448.0], top: [484.0, 415.0], outer: [438.0, 420.0], bottom: [486.0, 460.0], pupil: [485.0, 437.0], pr: 16.0 };
pub const EYE_F: Eye = Eye { inner: [602.0, 446.0], top: [638.0, 413.0], outer: [680.0, 416.0], bottom: [642.0, 456.0], pupil: [641.0, 434.0], pr: 14.5 };
pub const NOSE: P = [566.0, 536.0];
pub fn nose_leather() -> Vec<P> { vec![[540.0, 522.0], [566.0, 516.0], [594.0, 520.0], [598.0, 532.0], [584.0, 548.0], [567.0, 556.0], [550.0, 548.0], [536.0, 534.0]] }
pub const MOON: [f64; 3] = [0.84, -0.46, 0.3];

pub fn eye_outline(e: &Eye, n: usize) -> Vec<P> {
    gl::sample(&[
        e.inner,
        [(e.inner[0] + e.top[0]) / 2.0, e.top[1] + 4.0],
        e.top,
        [(e.top[0] + e.outer[0]) / 2.0, (e.top[1] + e.outer[1]) / 2.0 - 2.0],
        e.outer,
        [(e.outer[0] + e.bottom[0]) / 2.0, e.bottom[1] - 3.0],
        e.bottom,
        [(e.bottom[0] + e.inner[0]) / 2.0, e.bottom[1] - 1.0],
    ], true, ((n as f64) / 8.0).ceil() as usize)
}

// ---------------------------------------------------------------- grid helpers
fn fill_poly(grid: &mut [u8], gw: usize, gh: usize, g: f64, pts0: &[P], val: u8) {
    let pts = gl::sample(pts0, true, 8);
    for j in 0..gh {
        let y = j as f64 * g + g / 2.0;
        let mut xs: Vec<f64> = Vec::new();
        let n = pts.len();
        let mut k = n - 1;
        for i in 0..n {
            let a = pts[i];
            let b = pts[k];
            if (a[1] > y) != (b[1] > y) { xs.push(a[0] + (y - a[1]) * (b[0] - a[0]) / (b[1] - a[1])); }
            k = i;
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let mut q = 0;
        while q + 1 < xs.len() {
            let lo = ((xs[q] - g / 2.0) / g).ceil().max(0.0) as usize;
            let hi = (((xs[q + 1] - g / 2.0) / g).floor() as i64).min(gw as i64 - 1);
            let mut i = lo;
            while (i as i64) <= hi {
                grid[j * gw + i] = val;
                i += 1;
            }
            q += 2;
        }
    }
}

fn dist_in(m: &[u8], gw: usize, gh: usize, test: impl Fn(u8) -> bool) -> Vec<f32> {
    let mut d = vec![0f32; gw * gh];
    let big = 1e6f32;
    for i in 0..d.len() { d[i] = if test(m[i]) { big } else { 0.0 }; }
    for j in 0..gh {
        for i in 0..gw {
            let k = j * gw + i;
            if d[k] == 0.0 { continue; }
            let mut v = d[k];
            if i > 0 { v = v.min(d[k - 1] + 1.0); }
            if j > 0 { v = v.min(d[k - gw] + 1.0); }
            if i > 0 && j > 0 { v = v.min(d[k - gw - 1] + 1.414); }
            if j > 0 && i < gw - 1 { v = v.min(d[k - gw + 1] + 1.414); }
            d[k] = v;
        }
    }
    for j in (0..gh).rev() {
        for i in (0..gw).rev() {
            let k = j * gw + i;
            if d[k] == 0.0 { continue; }
            let mut v = d[k];
            if i < gw - 1 { v = v.min(d[k + 1] + 1.0); }
            if j < gh - 1 { v = v.min(d[k + gw] + 1.0); }
            if i < gw - 1 && j < gh - 1 { v = v.min(d[k + gw + 1] + 1.414); }
            if j < gh - 1 && i > 0 { v = v.min(d[k + gw - 1] + 1.414); }
            d[k] = v;
        }
    }
    d
}

pub fn seg_dist(x: f64, y: f64, pl: &[P]) -> f64 {
    let mut best = 1e9f64;
    for i in 1..pl.len() {
        let (a, b) = (pl[i - 1], pl[i]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        let l2 = if l2 == 0.0 { 1.0 } else { l2 };
        let t = clamp(((x - a[0]) * dx + (y - a[1]) * dy) / l2, 0.0, 1.0);
        let d = (a[0] + dx * t - x).hypot(a[1] + dy * t - y);
        if d < best { best = d; }
    }
    best
}

fn gauss(x: f64, y: f64, c: P, sx: f64, sy: f64, rot: f64) -> f64 {
    let (dx, dy) = (x - c[0], y - c[1]);
    let (cs, sn) = (rot.cos(), rot.sin());
    let u = (dx * cs + dy * sn) / sx;
    let v = (-dx * sn + dy * cs) / sy;
    (-(u * u + v * v)).exp()
}

pub fn inside_poly(pts: &[P], x: f64, y: f64) -> bool { gl::inside(pts, x, y) }

// ---------------------------------------------------------------- fur flow: hand-placed anchors, inverse-distance weighted
const FLOW: [[f64; 4]; 52] = [
    [566.0, 480.0, -90.0, 1.4],
    [566.0, 420.0, -90.0, 1.2],
    [566.0, 360.0, -92.0, 1.0],
    [520.0, 340.0, -105.0, 1.0],
    [612.0, 338.0, -78.0, 1.0],
    [470.0, 330.0, -120.0, 1.0],
    [660.0, 320.0, -60.0, 1.0],
    [566.0, 300.0, -90.0, 1.0],
    [520.0, 400.0, -150.0, 1.0],
    [610.0, 398.0, -30.0, 1.0],
    [430.0, 470.0, 175.0, 1.0],
    [460.0, 500.0, 165.0, 1.0],
    [680.0, 466.0, 5.0, 1.0],
    [650.0, 500.0, 15.0, 1.0],
    [380.0, 500.0, 112.0, 1.3],
    [360.0, 570.0, 96.0, 1.3],
    [390.0, 640.0, 72.0, 1.2],
    [450.0, 684.0, 52.0, 1.1],
    [500.0, 660.0, 70.0, 1.0],
    [750.0, 480.0, 68.0, 1.3],
    [760.0, 560.0, 86.0, 1.3],
    [792.0, 500.0, 82.0, 1.6],
    [792.0, 560.0, 94.0, 1.6],
    [772.0, 624.0, 112.0, 1.4],
    [318.0, 520.0, 98.0, 1.6],
    [326.0, 600.0, 82.0, 1.4],
    [730.0, 640.0, 108.0, 1.2],
    [680.0, 680.0, 128.0, 1.1],
    [640.0, 660.0, 110.0, 1.0],
    [520.0, 580.0, 150.0, 1.0],
    [612.0, 578.0, 30.0, 1.0],
    [566.0, 612.0, 90.0, 1.0],
    [566.0, 740.0, 90.0, 1.0],
    [470.0, 780.0, 100.0, 1.0],
    [680.0, 780.0, 80.0, 1.0],
    [566.0, 900.0, 90.0, 1.0],
    [340.0, 460.0, 130.0, 1.0],
    [250.0, 600.0, 130.0, 1.0],
    [140.0, 740.0, 142.0, 1.0],
    [260.0, 860.0, 112.0, 1.0],
    [120.0, 960.0, 115.0, 1.0],
    [400.0, 900.0, 100.0, 1.0],
    [820.0, 700.0, 60.0, 1.0],
    [920.0, 790.0, 40.0, 1.0],
    [1000.0, 880.0, 60.0, 1.0],
    [780.0, 900.0, 85.0, 1.0],
    [420.0, 250.0, -80.0, 1.3],
    [400.0, 210.0, -86.0, 1.0],
    [445.0, 280.0, -60.0, 1.0],
    [712.0, 240.0, -84.0, 1.3],
    [700.0, 280.0, -110.0, 1.0],
    [736.0, 270.0, -92.0, 1.0],
];
const LEN: [[f64; 3]; 23] = [
    [566.0, 536.0, 5.0],
    [566.0, 470.0, 8.0],
    [566.0, 380.0, 11.0],
    [566.0, 300.0, 13.0],
    [485.0, 436.0, 5.0],
    [640.0, 434.0, 5.0],
    [520.0, 575.0, 8.0],
    [612.0, 572.0, 8.0],
    [566.0, 612.0, 10.0],
    [440.0, 480.0, 20.0],
    [690.0, 476.0, 20.0],
    [360.0, 540.0, 50.0],
    [400.0, 650.0, 58.0],
    [770.0, 520.0, 44.0],
    [730.0, 640.0, 52.0],
    [566.0, 690.0, 34.0],
    [566.0, 820.0, 40.0],
    [300.0, 560.0, 34.0],
    [160.0, 760.0, 30.0],
    [300.0, 920.0, 26.0],
    [900.0, 800.0, 30.0],
    [420.0, 240.0, 11.0],
    [712.0, 240.0, 11.0],
];

// MARKINGS, evaluated once per grid cell inside their own box
struct Mk { b: [f64; 4], f: Box<dyn Fn(f64, f64, f64) -> f64> }

fn line_m(pl: &[P], w: f64, dark: f64) -> Mk {
    let xs: Vec<f64> = pl.iter().map(|p| p[0]).collect();
    let ys: Vec<f64> = pl.iter().map(|p| p[1]).collect();
    let b = [xs.iter().cloned().fold(1e9, f64::min) - w, ys.iter().cloned().fold(1e9, f64::min) - w, xs.iter().cloned().fold(-1e9, f64::max) + w, ys.iter().cloned().fold(-1e9, f64::max) + w];
    let pl = pl.to_vec();
    Mk { b, f: Box::new(move |x, y, a| { let d = seg_dist(x, y, &pl); if d < w { a * (1.0 - dark * sstep(w, w * 0.3, d)) } else { a } }) }
}

fn spot_m(c: P, r: f64, dark: f64) -> Mk {
    Mk { b: [c[0] - r, c[1] - r, c[0] + r, c[1] + r], f: Box::new(move |x, y, a| { let d = (x - c[0]).hypot(y - c[1]); if d < r { a * (1.0 - dark * sstep(r, r * 0.35, d)) } else { a } }) }
}

fn pale_m(c: P, sx: f64, sy: f64, to: f64) -> Mk {
    Mk { b: [c[0] - sx * 2.2, c[1] - sy * 2.2, c[0] + sx * 2.2, c[1] + sy * 2.2], f: Box::new(move |x, y, a| a + (to - a) * clamp(gauss(x, y, c, sx, sy, 0.0) * 1.7, 0.0, 1.0)) }
}

fn head_marks() -> Vec<Mk> {
    let mut v: Vec<Mk> = Vec::new();
    v.push(pale_m([566.0, 576.0], 64.0, 34.0, 1.05));
    v.push(pale_m([566.0, 624.0], 34.0, 24.0, 1.05));
    v.push(pale_m([484.0, 466.0], 44.0, 13.0, 1.05));
    v.push(pale_m([642.0, 462.0], 40.0, 13.0, 1.05));
    v.push(pale_m([486.0, 400.0], 40.0, 11.0, 0.95));
    v.push(pale_m([640.0, 398.0], 36.0, 11.0, 0.95));
    v.push(pale_m([352.0, 560.0], 40.0, 110.0, 0.75));
    v.push(pale_m([774.0, 560.0], 34.0, 100.0, 0.8));
    v.push(line_m(&[[442.0, 426.0], [420.0, 446.0], [398.0, 478.0], [386.0, 516.0]], 10.0, 0.85));
    v.push(line_m(&[[676.0, 424.0], [700.0, 444.0], [720.0, 474.0], [730.0, 510.0]], 9.0, 0.8));
    for pl in [
        [[540.0, 384.0], [534.0, 340.0], [530.0, 300.0]],
        [[556.0, 382.0], [555.0, 336.0], [554.0, 290.0]],
        [[578.0, 382.0], [580.0, 336.0], [582.0, 290.0]],
        [[594.0, 384.0], [602.0, 342.0], [608.0, 302.0]],
    ] { v.push(line_m(&pl.map(|p| [p[0], p[1]]), 6.0, 0.75)); }
    for pl in [
        [[330.0, 470.0], [328.0, 540.0], [350.0, 620.0], [386.0, 690.0]],
        [[362.0, 480.0], [366.0, 552.0], [392.0, 624.0], [440.0, 690.0]],
        [[780.0, 470.0], [780.0, 540.0], [760.0, 612.0], [716.0, 668.0]],
        [[750.0, 482.0], [752.0, 552.0], [730.0, 616.0], [684.0, 672.0]],
    ] { v.push(line_m(&pl.map(|p| [p[0], p[1]]), 12.0, 0.88)); }
    v.push(line_m(&[[566.0, 556.0], [566.0, 576.0], [548.0, 590.0], [522.0, 596.0], [506.0, 592.0]], 3.0, 0.95));
    v.push(line_m(&[[566.0, 576.0], [586.0, 590.0], [610.0, 594.0], [624.0, 588.0]], 3.0, 0.95));
    for i in 0..12 {
        let r = (i / 4) as f64;
        let c = (i % 4) as f64;
        v.push(spot_m([530.0 - c * 11.0 - r * 3.0, 568.0 + r * 9.0 + c * 1.5], 2.4, 0.9));
        v.push(spot_m([602.0 + c * 11.0 + r * 3.0, 566.0 + r * 9.0 + c * 1.5], 2.4, 0.9));
    }
    for c in [[420.0, 520.0], [436.0, 552.0], [404.0, 548.0], [700.0, 520.0], [684.0, 548.0], [712.0, 552.0], [540.0, 330.0], [596.0, 332.0]] {
        v.push(spot_m([c[0], c[1]], 5.0, 0.4));
    }
    v
}

/// Smooth a grid in place (separable box, a few passes): anatomy has no creases.
fn blur_grid(g: &mut [f32], gw: usize, gh: usize, r: i64, passes: usize) {
    let mut tmp = vec![0f32; g.len()];
    let span = (2 * r + 1) as f32;
    for _ in 0..passes {
        for j in 0..gh {
            let row = j * gw;
            let mut acc = 0.0f32;
            for i in -r..=r { acc += g[row + (i.max(0).min(gw as i64 - 1)) as usize]; }
            for i in 0..gw as i64 {
                tmp[row + i as usize] = acc / span;
                let add = row + (i + r + 1).min(gw as i64 - 1) as usize;
                let sub = row + (i - r).max(0) as usize;
                acc += g[add] - g[sub];
            }
        }
        for i in 0..gw {
            let mut acc = 0.0f32;
            for j in -r..=r { acc += tmp[(j.max(0).min(gh as i64 - 1)) as usize * gw + i]; }
            for j in 0..gh as i64 {
                g[j as usize * gw + i] = acc / span;
                let add = (j + r + 1).min(gh as i64 - 1) as usize * gw + i;
                let sub = (j - r).max(0) as usize * gw + i;
                acc += tmp[add] - tmp[sub];
            }
        }
    }
}

pub struct LynxField { pub w: usize, pub h: usize, pub g: f64, pub gw: usize, pub gh: usize, pub tone: Vec<f32>, pub ang: Vec<f32>, pub len: Vec<f32>, pub part: Vec<u8> }

pub fn lynx_field(w: usize, h: usize) -> LynxField {
    let g = 2.0f64;
    let gw = (w as f64 / g).ceil() as usize;
    let gh = (h as f64 / g).ceil() as usize;
    let n = gw * gh;
    let k = w as f64 / 1080.0;
    let s = |pts: &[P]| -> Vec<P> { pts.iter().map(|[x, y]| [x * k, y * k]).collect() };
    let mut part = vec![0u8; n];
    let mut tone = vec![0f32; n];
    let mut ang = vec![0f32; n];
    let mut len = vec![0f32; n];
    fill_poly(&mut part, gw, gh, g, &s(&body_poly()), 3);
    fill_poly(&mut part, gw, gh, g, &s(&ear_n()), 2);
    fill_poly(&mut part, gw, gh, g, &s(&ear_f()), 2);
    fill_poly(&mut part, gw, gh, g, &s(&head()), 1);
    let d_head = dist_in(&part, gw, gh, |v| v == 1);
    let d_body = dist_in(&part, gw, gh, |v| v == 3 || v == 1);
    let d_ear = dist_in(&part, gw, gh, |v| v == 2);
    let e_n = s(&eye_outline(&EYE_N, 40));
    let e_f = s(&eye_outline(&EYE_F, 40));
    let nl = s(&nose_leather());
    let marks = head_marks();

    // HEIGHT: smooth anatomical masses (gaussians, so no mass shows an edge), rolled off at each silhouette
    let mut hh = vec![0f32; n];
    for j in 0..gh {
        for i in 0..gw {
            let q = j * gw + i;
            let x = (i as f64 * g + 1.0) / k;
            let y = (j as f64 * g + 1.0) / k;
            let p = part[q];
            if p == 0 { continue; }
            if p == 2 {
                let ed = d_ear[q] as f64 * g;
                hh[q] = (160.0 + 12.0 * sstep(0.0, 16.0, ed) - 10.0 * gauss(x, y, if x < 560.0 { [430.0, 262.0] } else { [706.0, 262.0] }, 20.0, 46.0, 0.0)) as f32;
                continue;
            }
            let body = 130.0 * sstep(0.0, 240.0, d_body[q] as f64 * g).sqrt();
            if p == 3 { hh[q] = body as f32; continue; }
            let rim = sstep(0.0, 110.0, d_head[q] as f64 * g).sqrt();
            let mut v = 90.0 * gauss(x, y, [566.0, 400.0], 170.0, 150.0, 0.0) + 150.0 * gauss(x, y, [566.0, 470.0], 240.0, 270.0, 0.0);
            v += 58.0 * gauss(x, y, [566.0, 560.0], 62.0, 48.0, 0.0) + 18.0 * gauss(x, y, [522.0, 574.0], 30.0, 22.0, 0.0) + 18.0 * gauss(x, y, [612.0, 572.0], 30.0, 22.0, 0.0);
            v += 22.0 * gauss(x, y, [566.0, 470.0], 22.0, 55.0, 0.0);
            v += 12.0 * gauss(x, y, [484.0, 404.0], 40.0, 12.0, -0.15) + 12.0 * gauss(x, y, [640.0, 402.0], 36.0, 12.0, 0.15);
            v -= 16.0 * gauss(x, y, [485.0, 438.0], 34.0, 20.0, 0.0) + 14.0 * gauss(x, y, [640.0, 436.0], 30.0, 20.0, 0.0);
            v += 22.0 * gauss(x, y, [440.0, 486.0], 70.0, 55.0, 0.0) + 22.0 * gauss(x, y, [690.0, 482.0], 60.0, 55.0, 0.0);
            v += 14.0 * gauss(x, y, [566.0, 616.0], 30.0, 22.0, 0.0);
            hh[q] = body.max(70.0 + 70.0 * rim + v * (0.35 + 0.65 * rim)) as f32;
        }
    }
    blur_grid(&mut hh, gw, gh, 4, 2);
    let at = |i: i64, j: i64| -> f64 { hh[(j.max(0).min(gh as i64 - 1)) as usize * gw + (i.max(0).min(gw as i64 - 1)) as usize] as f64 };

    let ml = (MOON[0] * MOON[0] + MOON[1] * MOON[1] + MOON[2] * MOON[2]).sqrt();
    let (lx, ly, lz) = (MOON[0] / ml, MOON[1] / ml, MOON[2] / ml);
    let lxy = (lx * lx + ly * ly).sqrt();
    let (dx, dy, rise) = (lx / lxy, ly / lxy, lz / lxy);

    for j in 0..gh {
        for i in 0..gw {
            let q = j * gw + i;
            let p = part[q];
            if p == 0 { continue; }
            let x = (i as f64 * g + 1.0) / k;
            let y = (j as f64 * g + 1.0) / k;
            let hx = (at(i as i64 + 1, j as i64) - at(i as i64 - 1, j as i64)) / (2.0 * g);
            let hy = (at(i as i64, j as i64 + 1) - at(i as i64, j as i64 - 1)) / (2.0 * g);
            let (mut nx, mut ny, mut nz) = (-hx, -hy, 1.0);
            let nn = (nx * nx + ny * ny + nz * nz).sqrt();
            nx /= nn; ny /= nn; nz /= nn;
            let lam = clamp((nx * lx + ny * ly + nz * lz + 0.3) / 1.3, 0.0, 1.0);
            let side = (nx * nx + ny * ny).sqrt().max(1e-9);
            let rim = (1.0 - nz).powf(1.5) * clamp((nx * dx + ny * dy) / side, 0.0, 1.0);
            let sky = 0.16 * (-nx * 0.5 + nz * 0.8).max(0.0);
            let mut sh = 0.0f64;
            let mut t = 3.0;
            while t < 300.0 {
                let ii = (i as f64 + (dx * t) / g).round() as i64;
                let jj = (j as f64 + (dy * t) / g).round() as i64;
                if ii < 0 || jj < 0 || ii >= gw as i64 || jj >= gh as i64 { break; }
                sh = sh.max(clamp((hh[jj as usize * gw + ii as usize] as f64 - hh[q] as f64 - t * rise) / (24.0 + t * 0.9), 0.0, 1.0));
                if sh >= 1.0 { break; }
                t += 3.0;
            }
            // ALBEDO: the lynx's own markings
            let mut a = if p == 3 { 0.1 } else { 0.42 };
            if p == 1 {
                for m in &marks {
                    if x >= m.b[0] && x <= m.b[2] && y >= m.b[1] && y <= m.b[3] { a = (m.f)(x, y, a); }
                }
            }
            if p == 2 {
                let ed = d_ear[q] as f64 * g;
                let inner = gauss(x, y, if x < 560.0 { [446.0, 280.0] } else { [700.0, 282.0] }, 22.0, 36.0, 0.0);
                a = 0.22 + 0.72 * inner;
                if ed < 6.0 { a = 0.06; }
            }
            if p == 3 {
                a *= sstep(1100.0, 780.0, y) * (0.6 + 0.4 * sstep(300.0, 700.0, x));
                let f = (x * 0.05 + (y * 0.031).sin() * 2.2).sin() * (y * 0.055 + x * 0.013).sin();
                if f > 0.55 { a *= 0.75; }
            }
            let lit = if p == 2 { 0.8 } else { lam.powf(1.2) * 2.15 * (1.0 - 0.9 * sh) };
            let back = (1.0 - nz).powi(2) * clamp(-nx / side - 0.25, 0.0, 1.0) * clamp(1.0 - 2.0 * (ny / side).max(0.0), 0.0, 1.0) * if p == 3 { 0.4 } else { 1.0 };
            let white = clamp((a - 0.75) / 0.3, 0.0, 1.0) * 0.22;
            let mut tt = a * (0.05 + lit + if p == 3 { 0.0 } else { sky } + 0.9 * back) + white + 0.55 * rim * (1.0 - sh) * if p == 2 { 0.4 } else { 1.0 };
            if y > 400.0 && y < 470.0 && x > 430.0 && x < 690.0 && (inside_poly(&e_n, x, y) || inside_poly(&e_f, x, y)) {
                part[q] = 4;
                tt = 0.0;
            } else if y > 505.0 && y < 565.0 && x > 530.0 && x < 605.0 && inside_poly(&nl, x, y) {
                part[q] = 5;
            }
            tone[q] = clamp(tt, 0.0, 1.0) as f32;
            let (mut sx, mut sy, mut ws) = (0.0f64, 0.0f64, 0.0f64);
            for f in FLOW.iter() {
                let d2 = (x - f[0]).powi(2) + (y - f[1]).powi(2) + 400.0;
                let wgt = f[3] / (d2 * d2);
                let r = f[2] * std::f64::consts::PI / 180.0;
                sx += r.cos() * wgt;
                sy += r.sin() * wgt;
                ws += wgt;
            }
            let nd = (x - NOSE[0]).hypot(y - (NOSE[1] + 24.0));
            let radial = if p == 1 && y > NOSE[1] { (-((nd / 70.0).powi(2))).exp() } else { 0.0 };
            let ndv = if nd == 0.0 { 1.0 } else { nd };
            ang[q] = ((sy / ws) * (1.0 - radial) + ((y - NOSE[1] - 24.0) / ndv) * radial)
                .atan2((sx / ws) * (1.0 - radial) + ((x - NOSE[0]) / ndv) * radial) as f32;
            let (mut ls, mut lw) = (0.0f64, 0.0f64);
            for f in LEN.iter() {
                let d2 = (x - f[0]).powi(2) + (y - f[1]).powi(2) + 400.0;
                let wgt = 1.0 / (d2 * d2);
                ls += f[2] * wgt;
                lw += wgt;
            }
            len[q] = ((ls / lw) * k) as f32;
        }
    }
    LynxField { w, h, g, gw, gh, tone, ang, len, part }
}

impl LynxField {
    fn idx(&self, x: f64, y: f64) -> usize {
        let j = (y / self.g).floor().max(0.0).min(self.gh as f64 - 1.0) as usize;
        let i = (x / self.g).floor().max(0.0).min(self.gw as f64 - 1.0) as usize;
        j * self.gw + i
    }
    fn part_at(&self, x: f64, y: f64) -> u8 { self.part[self.idx(x, y)] }
    fn bil(&self, arr: &[f32], x: f64, y: f64) -> f64 {
        let fx = x / self.g - 0.5;
        let fy = y / self.g - 0.5;
        let i = fx.floor().max(0.0).min(self.gw as f64 - 2.0);
        let j = fy.floor().max(0.0).min(self.gh as f64 - 2.0);
        let a = clamp(fx - i, 0.0, 1.0);
        let b = clamp(fy - j, 0.0, 1.0);
        let q = j as usize * self.gw + i as usize;
        let g = self.gw;
        (arr[q] as f64 * (1.0 - a) + arr[q + 1] as f64 * a) * (1.0 - b) + (arr[q + g] as f64 * (1.0 - a) + arr[q + g + 1] as f64 * a) * b
    }
    fn tone_at(&self, x: f64, y: f64) -> f64 { if self.part_at(x, y) == 0 { 0.0 } else { self.bil(&self.tone, x, y) } }
    fn len_at(&self, x: f64, y: f64) -> f64 { self.bil(&self.len, x, y) }
    fn dir(&self, x: f64, y: f64) -> P {
        let fx = x / self.g - 0.5;
        let fy = y / self.g - 0.5;
        let i = fx.floor().max(0.0).min(self.gw as f64 - 2.0);
        let j = fy.floor().max(0.0).min(self.gh as f64 - 2.0);
        let a = clamp(fx - i, 0.0, 1.0);
        let b = clamp(fy - j, 0.0, 1.0);
        let q = j as usize * self.gw + i as usize;
        let g = self.gw;
        let mut cx = 0.0;
        let mut cy = 0.0;
        for (k, w) in [(q, (1.0 - a) * (1.0 - b)), (q + 1, a * (1.0 - b)), (q + g, (1.0 - a) * b), (q + g + 1, a * b)] {
            if self.part[k] != 0 {
                cx += (self.ang[k] as f64).cos() * w;
                cy += (self.ang[k] as f64).sin() * w;
            }
        }
        let l = cx.hypot(cy);
        let l = if l == 0.0 { 1.0 } else { l };
        [cx / l, cy / l]
    }
}

// ---------------------------------------------------------------- the plate: the fields, cut
/// One cut flick: a tapered ribbon from `a` to `b`, widest in the middle, the knife's bite.
fn flick(c: &mut Canvas, a: P, b: P, w: f64, col: &str, alpha: f64) {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = dx.hypot(dy);
    if l < 0.3 { return; }
    let (nx, ny) = (-dy / l, dx / l);
    let steps = 4;
    let mut left: Vec<P> = Vec::new();
    let mut right: Vec<P> = Vec::new();
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let p = [a[0] + dx * t, a[1] + dy * t];
        // the knife bites in a third of the way along and lifts at the tip
        let prof = (t / 0.3).min(1.0).min((1.0 - t) / 0.55).max(0.08);
        let h = w * prof / 2.0;
        left.push([p[0] + nx * h, p[1] + ny * h]);
        right.push([p[0] - nx * h, p[1] - ny * h]);
    }
    right.reverse();
    left.extend(right);
    gl::fill_shape(c, &left, col, alpha);
}

/// The plate's window on the design sheet: the kit's anatomy is authored in 1080 space, so the
/// field is computed there at 1080 x 1920 and the frame looks at (OX, OY)..(OX + w, OY + h).
pub const DESIGN_W: f64 = 1080.0;
pub const DESIGN_H: f64 = 1920.0;
pub const OX: f64 = 180.0;
pub const OY: f64 = 110.0;

pub fn plate(w: usize, h: usize, _t: f32, _probe: bool) -> Vec<u8> {
    let mut c = Canvas::new(w, h);
    c.clear(gl::rgba(BOARD, 1.0));
    let f = lynx_field(DESIGN_W as usize, DESIGN_H as usize);
    let step = 4.0;
    let mut fy = 0.0;
    while fy < h as f64 {
        let mut fx = 0.0;
        while fx < w as f64 {
            let (x, y) = (fx + OX, fy + OY);
            let tone = f.tone_at(x, y);
            if tone > 0.02 {
                let d = f.dir(x, y);
                let ln = (f.len_at(x, y) * 0.85).max(2.0).min(20.0);
                let ww = 2.2 + 2.4 * tone;
                let a = 0.30 + 0.60 * tone;
                // every hair starts a little off the sample point so the cut has a direction
                let o = (ln * 0.35).min(6.0);
                flick(&mut c, [fx - d[0] * o, fy - d[1] * o], [fx + d[0] * (ln - o), fy + d[1] * (ln - o)], ww, CLAY, a);
            }
            fx += step;
        }
        fy += step;
    }
    let mut rgb = vec![0u8; w * h * 3];
    c.compose_into(&mut rgb);
    rgb
}
