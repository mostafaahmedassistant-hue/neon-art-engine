// MOTION KIT. Small helpers that keep a motion-graphics film from turning into a slide deck, ported
// from the engine's `motionKit.ts` (138 lines, 0.18.0). Each one exists because a brand launch film
// needed it and wrote it by hand (or got it wrong):
//
//   alternate(i, choices)     a side, direction or entry for the i-th item, never the same twice running
//   entry_from(i)             a different entry direction for each item: no carousel
//   chat_scroll(f, steps, o)  a chat column that scrolls over 18-24 frames on an ease-out, never a snap
//   temperament(name)         the brand's motion temperament as numbers: top speed, settle, overshoot
//   cubic_bezier(x1,y1,x2,y2) a CSS / Figma easing curve as a function
//   motion_tokens(tokens)     a brand's exported motion tokens as named eases and durations
//   type_exit(q)              how far a line of type has sunk on its way out
//   land_squash(t, land, o)   squash and stretch for a landing, volume kept
//   arc_move(from, to, u, l)  a curved entrance path: a lerp plus a lift that peaks mid-move
//
// Every function is pure arithmetic over its arguments: no clock, no state, any frame order.
// `speedCeiling` lives in seams.ts in the engine; it is the one line the temperament needs, so it is
// here, copied.
pub const KIT: &str = "motion";

pub fn speed_ceiling(w: f64, fps: f64) -> f64 { (2.5 * w) / fps }

fn clamp(v: f64, a: f64, b: f64) -> f64 { v.max(a).min(b) }

fn gcd(a: usize, b: usize) -> usize { if b == 0 { a } else { gcd(b, a % b) } }

/// The i-th choice of a list that never repeats twice running: alternate(i, [left, right]) gives
/// left, right, left. With three or more choices it walks a fixed shuffle.
pub fn alternate<T: Clone>(i: usize, choices: &[T]) -> T {
    if choices.len() < 2 { panic!("alternate: give at least two choices; one choice repeated is the carousel this helper exists to stop"); }
    if choices.len() == 2 { return choices[i % 2].clone(); }
    let n = choices.len();
    let mut s = 2usize;
    while gcd(s, n) != 1 { s += 1; }
    choices[(i * s) % n].clone()
}

#[derive(Clone, Copy, PartialEq)]
pub enum Entry { Left, Right, Below, Above }

/// A different entry for each item: left, right, below, above, in the alternate() walk.
pub fn entry_from(i: usize, from: &[Entry]) -> Entry {
    alternate(i, from)
}

pub fn entry_from_default(i: usize) -> Entry { entry_from(i, &[Entry::Left, Entry::Right, Entry::Below, Entry::Above]) }

/// Where a chat column sits at frame f: each step is (start frame, pixels to scroll), eased out.
pub fn chat_scroll(f: f64, steps: &[(f64, f64)], frames: f64) -> f64 {
    if !(18.0..=24.0).contains(&frames) { panic!("chat_scroll: a scroll takes 18 to 24 frames (got {frames})"); }
    let mut y = 0.0;
    for (sf, by) in steps {
        let u = clamp((f - sf) / frames, 0.0, 1.0);
        y += by * (1.0 - (1.0 - u).powi(3));
    }
    y
}

// ---------------------------------------------------------------- temperament
#[derive(Clone, Copy)]
pub struct Temperament { pub max_speed: f64, pub settle: (f64, f64), pub overshoot: bool }

pub const CALM: Temperament = Temperament { max_speed: 0.35, settle: (0.5, 1.0), overshoot: false };
pub const LIVELY: Temperament = Temperament { max_speed: 0.55, settle: (0.3, 0.7), overshoot: true };
pub const SNAPPY: Temperament = Temperament { max_speed: 0.8, settle: (0.2, 0.45), overshoot: true };

pub fn temperament(name: &str) -> Temperament {
    match name {
        "calm" => CALM,
        "lively" => LIVELY,
        "snappy" => SNAPPY,
        _ => panic!("temperament: '{name}' is not one of calm, lively, snappy"),
    }
}

/// an arrival curve that matches the temperament: with overshoot a small back-ease, without it a quintic out
pub fn arrive(t: &Temperament, u: f64) -> f64 {
    if t.overshoot {
        let c = clamp(u, 0.0, 1.0);
        let s = 1.2;
        1.0 + (s + 1.0) * (c - 1.0).powi(3) + s * (c - 1.0).powi(2)
    } else {
        1.0 - (1.0 - clamp(u, 0.0, 1.0)).powi(5)
    }
}

pub fn px_per_frame(t: &Temperament, w: f64, fps: f64) -> f64 { t.max_speed * speed_ceiling(w, fps) }
pub fn settle_frames(t: &Temperament, fps: f64) -> (usize, usize) {
    ((t.settle.0 * fps).round() as usize, (t.settle.1 * fps).round() as usize)
}

// ---------------------------------------------------------------- brand motion tokens
/// cubic-bezier(x1, y1, x2, y2) as an easing function of u in [0, 1]: the curve a designer types in
/// Figma or CSS.
pub fn cubic_bezier(x1: f64, y1: f64, x2: f64, y2: f64) -> impl Fn(f64) -> f64 {
    assert!(x1 >= 0.0 && x1 <= 1.0 && x2 >= 0.0 && x2 <= 1.0, "cubic_bezier: x1 and x2 must lie in [0, 1]");
    move |u: f64| {
        let x = clamp(u, 0.0, 1.0);
        if x == 0.0 || x == 1.0 { return x; }
        let bx = |t: f64| 3.0 * x1 * t * (1.0 - t).powi(2) + 3.0 * x2 * t * t * (1.0 - t) + t.powi(3);
        let by = |t: f64| 3.0 * y1 * t * (1.0 - t).powi(2) + 3.0 * y2 * t * t * (1.0 - t) + t.powi(3);
        let (mut lo, mut hi) = (0.0f64, 1.0f64);
        for _ in 0..40 {
            let m = (lo + hi) / 2.0;
            if bx(m) < x { lo = m; } else { hi = m; }
        }
        by((lo + hi) / 2.0)
    }
}

#[derive(Clone, Copy)]
pub enum Ease { Linear, Bezier(f64, f64, f64, f64) }

#[derive(Clone, Copy)]
pub struct Token { pub ease: Ease, pub ms: f64, pub distance: Option<f64> }

pub struct TokenOut { pub ease: Box<dyn Fn(f64) -> f64>, pub frames: usize, pub distance: Option<f64> }

/// Named eases and frame counts from the tokens: motion_tokens(&[("turn", token)], 60) -> turn.ease(u)
pub fn motion_tokens(tokens: &[(&str, Token)], fps: f64) -> Vec<(String, TokenOut)> {
    tokens.iter().map(|(k, t)| {
        assert!(t.ms > 0.0, "motion_tokens: token \"{k}\" has no duration");
        let ease: Box<dyn Fn(f64) -> f64> = match t.ease {
            Ease::Linear => Box::new(|u: f64| clamp(u, 0.0, 1.0)),
            Ease::Bezier(a, b, c, d) => Box::new(cubic_bezier(a, b, c, d)),
        };
        (k.to_string(), TokenOut { ease, frames: (((t.ms / 1000.0) * fps).round() as usize).max(1), distance: t.distance })
    }).collect()
}

// ---------------------------------------------------------------- type exits
/// How far type travels when it sinks out, as a share of its font size.
pub const TYPE_EXIT_TRAVEL: f64 = 1.3;

/// A line of type leaving: q 0..1 is its exit progress, the result is how far it has sunk in font
/// sizes. EASE-IN, so it accelerates away and nothing lingers at the clip edge.
pub fn type_exit(q: f64) -> f64 { TYPE_EXIT_TRAVEL * clamp(q, 0.0, 1.0).powi(3) }

// ---------------------------------------------------------------- landings
/// Squash and stretch for a landing, volume kept: [sx, sy] at frame t for a body landing at frame
/// `land`. A brand mark keeps its shape: pass `brand` and this refuses unless `gag` names why.
pub fn land_squash(t: f64, land: f64, amount: f64, frames: f64, brand: bool, gag: Option<&str>) -> [f64; 2] {
    if brand && gag.map(|g| g.trim().is_empty()).unwrap_or(true) {
        panic!("land_squash: a brand mark keeps its shape; pass a gag or squash a shape that is not the brand's");
    }
    let amt = amount;
    let n = frames;
    let u = t - land;
    if u < -n || u > n { return [1.0, 1.0]; }
    let sy = if u < 0.0 { 1.0 + amt * 0.6 * (1.0 + u / n) } else { 1.0 - amt * (1.0 - u / n).powi(2) };
    [1.0 / sy.sqrt(), sy]
}

// ---------------------------------------------------------------- arc entrances
/// A curved path from `from` to `to` at progress u in [0, 1]: the straight lerp plus a vertical lift
/// shaped 4u(1-u), so it is 0 at both ends and peaks at u = 0.5.
pub fn arc_move(from: [f64; 2], to: [f64; 2], u: f64, lift: f64) -> [f64; 2] {
    let c = clamp(u, 0.0, 1.0);
    [from[0] + (to[0] - from[0]) * c, from[1] + (to[1] - from[1]) * c - lift * 4.0 * c * (1.0 - c)]
}


// ---------------------------------------------------------------- the plate
use crate::canvas::{Canvas, Paint, Path};
use crate::gallery;

fn poly(c: &mut Canvas, pts: &[[f64; 2]], col: &str, w: f64) {
    let mut p = Path::new();
    for (i, q) in pts.iter().enumerate() {
        if i == 0 { p.move_to(q[0] as f32, q[1] as f32); } else { p.line_to(q[0] as f32, q[1] as f32); }
    }
    c.stroke(&p, w as f32, &Paint::solid(gallery::rgba(col, 1.0)));
}

fn dot(c: &mut Canvas, x: f64, y: f64, r: f64, col: &str) {
    c.fill(&Path::circle(x as f32, y as f32, r as f32), &Paint::solid(gallery::rgba(col, 1.0)));
}

fn rect(c: &mut Canvas, x: f64, y: f64, w: f64, h: f64, col: &str) {
    c.fill(&Path::rect(x as f32, y as f32, w as f32, h as f32), &Paint::solid(gallery::rgba(col, 1.0)));
}

fn draw(c: &mut Canvas) {
    c.clear(gallery::rgba("#e8e2d4", 1.0));
    let curve = |c: &mut Canvas, f: &dyn Fn(f64) -> f64, x0: f64, y0: f64, w: f64, h: f64, col: &str, tint: &str| {
        c.fill(&Path::rect((x0 - 18.0) as f32, (y0 - 18.0) as f32, (w + 36.0) as f32, (h + 36.0) as f32), &Paint::solid(gallery::rgba(tint, 1.0)));
        let pts: Vec<[f64; 2]> = (0..=60).map(|i| { let u = i as f64 / 60.0; [x0 + u * w, y0 + h - f(u) * h] }).collect();
        poly(c, &pts, col, 6.0);
    };
    let calm = temperament("calm");
    let lively = temperament("lively");
    let snappy = temperament("snappy");
    curve(c, &|u| arrive(&calm, u), 50.0, 70.0, 140.0, 130.0, "#c0392b", "#f6e3d8");
    curve(c, &|u| arrive(&lively, u), 220.0, 70.0, 140.0, 130.0, "#e0a13a", "#f1ead8");
    curve(c, &|u| arrive(&snappy, u), 390.0, 70.0, 140.0, 130.0, "#2f6f6a", "#dde8e2");
    let bez = cubic_bezier(0.4, 0.0, 0.2, 1.0);
    curve(c, &|u| bez(u), 560.0, 70.0, 140.0, 130.0, "#20262e", "#e2ded2");
    curve(c, &|u| (u * 1.6).min(1.0), 730.0, 70.0, 140.0, 130.0, "#6f665a", "#e8e2d4");
    curve(c, &|u| u * u, 900.0, 70.0, 130.0, 130.0, "#a9471a", "#f6e3d8");
    let steps = [(0.0, 60.0), (24.0, 60.0), (48.0, 60.0), (72.0, 60.0)];
    c.fill(&Path::rect(30.0, 300.0, 130.0, 480.0), &Paint::solid(gallery::rgba("#d9d2c2", 1.0)));
    let mut f = 0.0;
    while f <= 96.0 {
        let y = chat_scroll(f, &steps, 20.0);
        c.fill(&Path::rect(40.0, (320.0 + y) as f32, 110.0, 16.0), &Paint::solid(gallery::rgba("#20262e", 1.0)));
        f += 4.0;
    }
    for i in 0..6 {
        let from = [200.0, 700.0 + i as f64 * 40.0];
        let to = [900.0, 640.0 + i as f64 * 40.0];
        let pts: Vec<[f64; 2]> = (0..=40).map(|k| arc_move(from, to, k as f64 / 40.0, 70.0 + i as f64 * 18.0)).collect();
        poly(c, &pts, if i % 2 == 1 { "#2f6f6a" } else { "#c0392b" }, 3.0);
        let p = arc_move(from, to, 1.0, 70.0 + i as f64 * 18.0);
        dot(c, p[0], p[1], 8.0, "#e0a13a");
    }
    let sides = [Entry::Left, Entry::Right, Entry::Below, Entry::Above];
    for i in 0..8usize {
        let s = entry_from(i, &sides);
        let (x, y) = (120.0 + i as f64 * 110.0, 980.0);
        let (dx, dy) = match s { Entry::Left => (-22.0, 0.0), Entry::Right => (22.0, 0.0), Entry::Below => (0.0, 22.0), Entry::Above => (0.0, -22.0) };
        rect(c, x + dx - 18.0, y + dy - 18.0, 36.0, 36.0, &alternate(i, &["#c0392b", "#2f6f6a", "#e0a13a"]));
    }
    for i in 0..5 {
        let q = (i as f64 + 1.0) / 6.0;
        rect(c, 80.0, 400.0 + i as f64 * 26.0 + type_exit(q) * 18.0, 40.0, 10.0, "#20262e");
    }
    let tk = motion_tokens(&[("turn", Token { ease: Ease::Bezier(0.4, 0.0, 0.2, 1.0), ms: 480.0, distance: Some(12.0) })], 30.0);
    let turn = &tk[0].1;
    let pts: Vec<[f64; 2]> = (0..=30).map(|i| { let u = i as f64 / 30.0; [560.0 + i as f64 * 8.0, 420.0 + 60.0 - (turn.ease)(u) * 60.0] }).collect();
    poly(c, &pts, "#6f665a", 3.0);
    let sq = land_squash(9.0, 12.0, 0.3, 6.0, false, None);
    c.save();
    c.translate(950.0, 430.0);
    c.scale(sq[0] as f32, sq[1] as f32);
    dot(c, 0.0, 0.0, 24.0, "#c0392b");
    c.restore();
}

pub fn plates() -> usize { 1 }

pub fn manifest() -> &'static [(&'static str, &'static str)] {
    &[("motion", "the motion kit as its own graph: the three arrive curves and a bezier token, a chatScroll column, arcMove entrances, alternate/entryFrom sides, typeExit and a landSquash landing")]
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
