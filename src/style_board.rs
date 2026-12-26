// style_board: the board (chalkboard) style. Ported from the Dec 10 port: `board.rs` is the Gfx kit
// (pen, ribbon, group, paper, tooth, radial), `kit.rs` is the board ground and the scene set, and
// `drafting.rs` is the single-stroke lettering. The geometry below is copied from those files, not
// refitted: a pixel difference against the engine's board stills is a defect, not a tolerance.
use crate::canvas::{Canvas, FillRule, Paint, Path, Rgba};
use crate::texpass;

pub type P = [f64; 2];
pub const W: f64 = 1080.0;
pub const H: f64 = 1920.0;
pub const CHALK: &str = "#f4f0e6";
pub const YEL: &str = "#f6e6a4";
pub const PINK: &str = "#f3c1cf";

pub fn parse_hex(c: &str) -> Rgba {
    let s = c.trim_start_matches('#');
    let v = |i: usize| u8::from_str_radix(&s[i..i + 2], 16).unwrap_or(0) as f32 / 255.0;
    [v(0), v(2), v(4), 1.0]
}

pub fn clampf(v: f64, a: f64, b: f64) -> f64 { v.max(a).min(b) }
pub fn clamp01(v: f64) -> f64 { clampf(v, 0.0, 1.0) }
/// JS `x >>> 0` for a float: truncate toward zero, then wrap modulo 2^32.
pub fn js_u32(x: f64) -> u32 { (x.trunc() as i64) as u32 }
// ---------------------------------------------------------------- deterministic randomness
pub struct Rng { a: i32 }
impl Rng {
    pub fn new(seed: u32) -> Rng { Rng { a: seed as i32 } }
    pub fn next(&mut self) -> f64 {
        self.a = self.a.wrapping_add(0x6d2b79f5u32 as i32);
        let t0 = self.a ^ (((self.a as u32) >> 15) as i32);
        let mut t = t0.wrapping_mul(1 | self.a);
        let t1 = t ^ (((t as u32) >> 7) as i32);
        t = t.wrapping_add(t1.wrapping_mul(61 | t)) ^ t;
        let u = (t ^ (((t as u32) >> 14) as i32)) as u32;
        u as f64 / 4294967296.0
    }
}

pub struct Table { perm: [u16; 512], gx: [f32; 256], gy: [f32; 256] }

pub fn jitter(pts: &[P], amt: f64, seed: u32) -> Vec<P> {
    if amt <= 0.0 { return pts.to_vec(); }
    let mut r = Rng::new(seed);
    pts.iter().map(|p| [p[0] + (r.next() - 0.5) * 2.0 * amt, p[1] + (r.next() - 0.5) * 2.0 * amt]).collect()
}

pub fn sample(pts: &[P], closed: bool, per: usize) -> Vec<P> {
    if pts.len() < 2 { return pts.to_vec(); }
    let n = pts.len();
    let at = |i: i64| -> P {
        if closed { pts[(((i % n as i64) + n as i64) % n as i64) as usize] }
        else { pts[i.max(0).min(n as i64 - 1) as usize] }
    };
    let mut out: Vec<P> = Vec::new();
    let segs = if closed { n } else { n - 1 };
    for i in 0..segs as i64 {
        let (p0, p1, p2, p3) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        for k in 0..per {
            let t = k as f64 / per as f64;
            let t2 = t * t;
            let t3 = t2 * t;
            out.push([
                0.5 * (2.0 * p1[0] + (-p0[0] + p2[0]) * t + (2.0 * p0[0] - 5.0 * p1[0] + 4.0 * p2[0] - p3[0]) * t2 + (-p0[0] + 3.0 * p1[0] - 3.0 * p2[0] + p3[0]) * t3),
                0.5 * (2.0 * p1[1] + (-p0[1] + p2[1]) * t + (2.0 * p0[1] - 5.0 * p1[1] + 4.0 * p2[1] - p3[1]) * t2 + (-p0[1] + 3.0 * p1[1] - 3.0 * p2[1] + p3[1]) * t3),
            ]);
        }
    }
    out.push(if closed { out[0] } else { pts[n - 1] });
    out
}

fn densify(s: &[P], step: f64) -> Vec<P> {
    let mut out = vec![s[0]];
    for i in 1..s.len() {
        let a = s[i - 1];
        let b = s[i];
        let n = ((b[0] - a[0]).hypot(b[1] - a[1]) / step).ceil().max(1.0) as usize;
        for k in 1..=n {
            out.push([a[0] + (b[0] - a[0]) * k as f64 / n as f64, a[1] + (b[1] - a[1]) * k as f64 / n as f64]);
        }
    }
    out
}

pub fn ribbon(s0: &[P], width: f64, seed: u32, taper: f64, pressure: f64, rough: f64) -> Vec<P> {
    let s = if rough > 0.0 { densify(s0, 1.5) } else { s0.to_vec() };
    if s.len() < 2 { return s; }
    let a = (seed % 17) as f64 * 0.37;
    let b = (seed % 11) as f64 * 0.53;
    let mut l: Vec<P> = Vec::new();
    let mut r: Vec<P> = Vec::new();
    let mut rr = Rng::new(seed.wrapping_mul(31).wrapping_add(7));
    let n = s.len();
    for i in 0..n {
        let t = i as f64 / (n - 1) as f64;
        let p = s[i];
        let q = s[(i + 1).min(n - 1)];
        let o = s[i.saturating_sub(1)];
        let dx = q[0] - o[0];
        let dy = q[1] - o[1];
        let len = dx.hypot(dy).max(1e-12);
        let ends = (1.0f64).min(t / 0.14).min((1.0 - t) / 0.2);
        let tp = 1.0 - taper + taper * ends.max(0.04).powf(0.7);
        let pr = (1.0 - 0.26 * pressure + pressure * (0.3 * (t * 5.5 + a).sin() + 0.14 * (t * 17.0 + b).sin())).max(0.14);
        let w = width * tp * pr / 2.0;
        let j1 = (rr.next() - 0.5) * rough;
        let j2 = (rr.next() - 0.5) * rough;
        l.push([p[0] - (dy / len) * (w + j1), p[1] + (dx / len) * (w + j1)]);
        r.push([p[0] + (dy / len) * (w + j2), p[1] - (dx / len) * (w + j2)]);
    }
    r.reverse();
    l.extend(r);
    l
}

pub fn up_to(s: &[P], progress: f64) -> Vec<P> {
    if progress >= 1.0 || s.len() < 2 { return s.to_vec(); }
    let n = (s.len() - 1) as f64 * progress;
    let i = n.floor() as usize;
    let f = n - i as f64;
    let mut head: Vec<P> = s[..(i + 1).min(s.len())].to_vec();
    if f > 1e-9 && i + 1 < s.len() {
        head.push([s[i][0] + (s[i + 1][0] - s[i][0]) * f, s[i][1] + (s[i + 1][1] - s[i][1]) * f]);
    }
    if head.len() > 1 { head } else { s[..2.min(s.len())].to_vec() }
}

// ---------------------------------------------------------------- lettering (drafting.ts)

const O_RING: [[f64; 2]; 9] = [[1.3, 0.1], [0.2, 1.3], [0.2, 4.7], [1.3, 5.9], [2.7, 5.9], [3.8, 4.7], [3.8, 1.3], [2.7, 0.1], [1.3, 0.1]];

pub struct Glyph { pub l: Vec<Vec<P>>, pub c: Vec<Vec<P>>, pub w: f64 }

pub fn js_seed(x: f64) -> u32 { (x.trunc() as i64) as u32 }
fn gp(v: &[[f64; 2]]) -> Vec<P> { v.iter().map(|p| [p[0], p[1]]).collect() }

pub fn glyph(ch: char) -> Glyph {
    let (l, c, w): (Vec<&[[f64; 2]]>, Vec<&[[f64; 2]]>, f64) = match ch {
        'A' => (vec![&[[0.0, 6.0], [2.0, 0.0], [4.0, 6.0]], &[[0.9, 3.9], [3.1, 3.9]]], vec![], 4.0),
        'B' => (vec![&[[0.0, 0.0], [0.0, 6.0]]], vec![&[[0.0, 0.0], [2.6, 0.0], [3.5, 0.8], [3.5, 2.2], [2.6, 3.0], [0.0, 3.0]], &[[2.6, 3.0], [3.8, 3.8], [3.8, 5.1], [2.8, 6.0], [0.0, 6.0]]], 4.0),
        'C' => (vec![], vec![&[[3.8, 1.2], [2.8, 0.1], [1.3, 0.1], [0.2, 1.3], [0.2, 4.7], [1.3, 5.9], [2.8, 5.9], [3.8, 4.8]]], 4.0),
        'D' => (vec![&[[0.0, 0.0], [0.0, 6.0]]], vec![&[[0.0, 0.0], [2.3, 0.0], [3.8, 1.5], [3.8, 4.5], [2.3, 6.0], [0.0, 6.0]]], 4.0),
        'E' => (vec![&[[3.6, 0.0], [0.0, 0.0], [0.0, 6.0], [3.7, 6.0]], &[[0.0, 3.0], [2.8, 3.0]]], vec![], 4.0),
        'F' => (vec![&[[3.6, 0.0], [0.0, 0.0], [0.0, 6.0]], &[[0.0, 3.0], [2.8, 3.0]]], vec![], 4.0),
        'G' => (vec![&[[3.8, 4.9], [3.8, 3.2], [2.2, 3.2]]], vec![&[[3.8, 1.2], [2.8, 0.1], [1.3, 0.1], [0.2, 1.3], [0.2, 4.7], [1.3, 5.9], [2.8, 5.9], [3.8, 4.8]]], 4.0),
        'H' => (vec![&[[0.0, 0.0], [0.0, 6.0]], &[[4.0, 0.0], [4.0, 6.0]], &[[0.0, 3.0], [4.0, 3.0]]], vec![], 4.0),
        'I' => (vec![&[[1.0, 0.0], [1.0, 6.0]]], vec![], 2.0),
        'J' => (vec![], vec![&[[3.4, 0.0], [3.4, 4.8], [2.4, 5.9], [1.2, 5.9], [0.2, 4.8]]], 4.0),
        'K' => (vec![&[[0.0, 0.0], [0.0, 6.0]], &[[3.8, 0.0], [0.0, 3.7]], &[[1.4, 2.5], [3.9, 6.0]]], vec![], 4.0),
        'L' => (vec![&[[0.0, 0.0], [0.0, 6.0], [3.6, 6.0]]], vec![], 4.0),
        'M' => (vec![&[[0.0, 6.0], [0.0, 0.0], [2.3, 3.8], [4.6, 0.0], [4.6, 6.0]]], vec![], 4.6),
        'N' => (vec![&[[0.0, 6.0], [0.0, 0.0], [4.0, 6.0], [4.0, 0.0]]], vec![], 4.0),
        'O' => (vec![], vec![&O_RING], 4.0),
        'P' => (vec![&[[0.0, 0.0], [0.0, 6.0]]], vec![&[[0.0, 0.0], [2.7, 0.0], [3.7, 0.9], [3.7, 2.4], [2.7, 3.3], [0.0, 3.3]]], 4.0),
        'Q' => (vec![&[[2.4, 4.2], [4.1, 6.3]]], vec![&O_RING], 4.0),
        'R' => (vec![&[[0.0, 0.0], [0.0, 6.0]], &[[2.0, 3.3], [3.9, 6.0]]], vec![&[[0.0, 0.0], [2.7, 0.0], [3.7, 0.9], [3.7, 2.4], [2.7, 3.3], [0.0, 3.3]]], 4.0),
        'S' => (vec![], vec![&[[3.7, 1.0], [2.7, 0.1], [1.2, 0.1], [0.3, 1.0], [0.3, 2.1], [1.2, 2.9], [2.8, 3.2], [3.7, 4.0], [3.7, 5.0], [2.8, 5.9], [1.2, 5.9], [0.2, 5.0]]], 4.0),
        'T' => (vec![&[[0.0, 0.0], [4.0, 0.0]], &[[2.0, 0.0], [2.0, 6.0]]], vec![], 4.0),
        'U' => (vec![], vec![&[[0.0, 0.0], [0.0, 4.7], [1.2, 5.9], [2.8, 5.9], [4.0, 4.7], [4.0, 0.0]]], 4.0),
        'V' => (vec![&[[0.0, 0.0], [2.0, 6.0], [4.0, 0.0]]], vec![], 4.0),
        'W' => (vec![&[[0.0, 0.0], [1.2, 6.0], [2.5, 2.0], [3.8, 6.0], [5.0, 0.0]]], vec![], 5.0),
        'X' => (vec![&[[0.0, 0.0], [4.0, 6.0]], &[[4.0, 0.0], [0.0, 6.0]]], vec![], 4.0),
        'Y' => (vec![&[[0.0, 0.0], [2.0, 3.1], [4.0, 0.0]], &[[2.0, 3.1], [2.0, 6.0]]], vec![], 4.0),
        'Z' => (vec![&[[0.0, 0.0], [4.0, 0.0], [0.0, 6.0], [4.0, 6.0]]], vec![], 4.0),
        '0' => (vec![], vec![&[[1.3, 0.1], [0.4, 1.2], [0.4, 4.8], [1.3, 5.9], [2.5, 5.9], [3.4, 4.8], [3.4, 1.2], [2.5, 0.1], [1.3, 0.1]]], 3.6),
        '1' => (vec![&[[0.6, 1.2], [1.8, 0.0], [1.8, 6.0]]], vec![], 2.6),
        '2' => (vec![&[[0.3, 6.0], [3.7, 6.0]]], vec![&[[0.3, 1.3], [1.1, 0.2], [2.7, 0.2], [3.5, 1.1], [3.5, 2.2], [0.3, 6.0]]], 3.7),
        '3' => (vec![], vec![&[[0.4, 0.9], [1.3, 0.1], [2.8, 0.1], [3.5, 1.0], [3.5, 2.1], [2.6, 3.0], [1.7, 3.0]], &[[2.6, 3.0], [3.7, 3.8], [3.7, 5.1], [2.8, 5.9], [1.2, 5.9], [0.3, 5.1]]], 3.7),
        '4' => (vec![&[[2.8, 6.0], [2.8, 0.0], [0.1, 4.3], [3.9, 4.3]]], vec![], 3.9),
        '5' => (vec![&[[3.5, 0.0], [0.7, 0.0], [0.4, 2.8]]], vec![&[[0.4, 2.8], [2.5, 2.5], [3.6, 3.6], [3.6, 5.0], [2.7, 5.9], [1.0, 5.9], [0.2, 5.1]]], 3.7),
        '6' => (vec![], vec![&[[3.2, 0.4], [1.5, 0.2], [0.4, 1.4], [0.3, 4.7], [1.2, 5.9], [2.6, 5.9], [3.5, 5.0], [3.5, 3.8], [2.6, 2.9], [1.2, 2.9], [0.3, 3.8]]], 3.7),
        '7' => (vec![&[[0.3, 0.0], [3.6, 0.0], [1.5, 6.0]]], vec![], 3.6),
        '8' => (vec![], vec![&[[1.9, 0.1], [3.0, 0.4], [3.5, 1.3], [3.3, 2.2], [1.9, 3.0], [0.5, 2.2], [0.3, 1.3], [0.8, 0.4], [1.9, 0.1]], &[[1.9, 3.0], [3.4, 3.7], [3.7, 4.6], [3.3, 5.5], [1.9, 5.9], [0.5, 5.5], [0.1, 4.6], [0.4, 3.7], [1.9, 3.0]]], 3.8),
        '9' => (vec![], vec![&[[3.5, 2.5], [2.6, 3.2], [1.2, 3.2], [0.3, 2.3], [0.3, 1.1], [1.2, 0.1], [2.6, 0.1], [3.5, 1.1], [3.5, 4.6], [2.5, 5.8], [0.7, 5.8]]], 3.7),
        '-' => (vec![&[[0.6, 3.2], [3.0, 3.2]]], vec![], 3.4),
        '.' => (vec![&[[0.7, 5.5], [0.9, 5.9]]], vec![], 1.8),
        ',' => (vec![&[[0.9, 5.4], [0.5, 6.8]]], vec![], 1.8),
        ':' => (vec![&[[0.7, 2.0], [0.9, 2.4]], &[[0.7, 5.4], [0.9, 5.8]]], vec![], 1.8),
        '/' => (vec![&[[0.2, 6.4], [3.2, -0.2]]], vec![], 3.4),
        '(' => (vec![], vec![&[[2.0, -0.4], [0.8, 1.6], [0.8, 4.6], [2.0, 6.6]]], 2.4),
        ')' => (vec![], vec![&[[0.4, -0.4], [1.6, 1.6], [1.6, 4.6], [0.4, 6.6]]], 2.4),
        '&' => (vec![], vec![&[[3.8, 6.0], [0.9, 1.9], [1.0, 0.7], [2.0, 0.1], [2.9, 0.8], [2.7, 1.9], [0.5, 3.8], [0.4, 5.0], [1.4, 5.9], [2.6, 5.7], [3.9, 3.6]]], 4.0),
        'x' => (vec![&[[0.5, 1.8], [3.1, 4.8]], &[[3.1, 1.8], [0.5, 4.8]]], vec![], 3.6),
        'o' => (vec![], vec![&[[1.2, -0.2], [0.4, 0.5], [0.5, 1.5], [1.3, 2.0], [2.1, 1.4], [2.1, 0.4], [1.2, -0.2]]], 2.8),
        '@' => (vec![&[[0.0, 6.6], [4.0, -0.6]]], vec![&O_RING], 4.0),
        ' ' => (vec![], vec![], 2.6),
        '\'' => (vec![&[[0.9, 0.0], [0.7, 1.7]]], vec![], 1.6),
        '"' => (vec![&[[0.6, 0.0], [0.5, 1.7]], &[[1.8, 0.0], [1.7, 1.7]]], vec![], 2.4),
        '?' => (vec![&[[1.7, 5.5], [1.9, 5.9]]], vec![&[[0.3, 1.2], [1.1, 0.1], [2.6, 0.1], [3.4, 1.0], [3.4, 2.0], [1.9, 3.1], [1.8, 4.3]]], 3.6),
        '!' => (vec![&[[1.0, 0.0], [0.9, 4.3]], &[[0.8, 5.5], [1.0, 5.9]]], vec![], 1.9),
        ';' => (vec![&[[0.7, 2.0], [0.9, 2.4]], &[[0.9, 5.4], [0.5, 6.8]]], vec![], 1.8),
        '+' => (vec![&[[0.3, 3.2], [3.3, 3.2]], &[[1.8, 1.7], [1.8, 4.7]]], vec![], 3.6),
        '=' => (vec![&[[0.4, 2.4], [3.2, 2.4]], &[[0.4, 4.0], [3.2, 4.0]]], vec![], 3.6),
        '%' => (vec![&[[3.4, 0.2], [0.2, 5.8]]], vec![&[[0.9, 0.2], [0.3, 0.8], [0.9, 1.6], [1.5, 0.8], [0.9, 0.2]], &[[2.8, 4.3], [2.2, 5.0], [2.8, 5.8], [3.4, 5.0], [2.8, 4.3]]], 3.6),
        _ => (vec![&[[0.6, 3.2], [3.0, 3.2]]], vec![], 3.4), // G["-"] is the fallback
    };
    Glyph { l: l.iter().map(|s| gp(s)).collect(), c: c.iter().map(|s| gp(s)).collect(), w }
}

fn strokes(gl: &Glyph) -> f64 {
    let mut n = 0.0;
    for st in &gl.l { n += (st.len() - 1) as f64; }
    n += gl.c.len() as f64;
    n
}


pub fn stroke_count(text: &str) -> f64 { text.chars().map(|c| strokes(&glyph(c))).sum() }

pub fn width(text: &str, cap: f64, track: f64) -> f64 {
    let s = cap / 6.0;
    let mut acc = 0.0;
    for ch in text.chars() { acc += glyph(ch).w * s + track * s; }
    acc - track * s
}

#[derive(Clone)]
pub struct LetterOpts {
    pub cap: f64, pub color: String, pub seed: u32, pub align: String,
    pub w: Option<f64>, pub opacity: f64, pub track: f64, pub progress: f64, pub slant: f64,
}
impl Default for LetterOpts {
    fn default() -> Self {
        LetterOpts { cap: 12.0, color: "#eef6fb".into(), seed: 1, align: "left".into(), w: None, opacity: 0.95, track: 1.25, progress: 1.0, slant: 0.2 }
    }
}

pub fn letter(g: &mut Board, text: &str, x: f64, y: f64, o: &LetterOpts) {
    if o.progress <= 0.0 || text.is_empty() { return; }
    let s = o.cap / 6.0;
    let mut r = Rng::new(js_seed(o.seed as f64 * 131.0 + 7.0));
    let tw = width(text, o.cap, o.track);
    let mut cx = match o.align.as_str() { "center" => x - tw / 2.0, "right" => x - tw, _ => x };
    let x0 = cx;
    let mut written = if o.progress >= 1.0 { f64::INFINITY } else { o.progress * stroke_count(text) };
    let pen_w = o.w.unwrap_or((1.1f64).max(o.cap * 0.115));
    for (i, ch0) in text.chars().enumerate() {
        let gl = glyph(ch0);
        let dy = (r.next() - 0.5) * o.cap * 0.07;
        let k = 1.0 + (r.next() - 0.5) * 0.06;
        let cx0 = cx;
        let tf = |p: P| -> P { [cx0 + (p[0] + (6.0 - p[1]) * o.slant) * s * k, y + dy + p[1] * s * k] };
        let mut j = 0u32;
        let mut draw_stroke = |g: &mut Board, pts: Vec<P>, jj: u32| {
            let p = if written == f64::INFINITY { 1.0 } else { clamp01(written) };
            if written != f64::INFINITY { written -= 1.0; }
            if p > 0.0 {
                let seed = js_seed(o.seed as f64 + i as f64 * 37.0 + jj as f64 * 11.0);
                g.pen(&pts, pen_w, &o.color, seed, 0.25, 0.0, 0.35, o.opacity, true, p);
            }
        };
        for st in &gl.l {
            for q in 1..st.len() {
                let pts = vec![tf(st[q - 1]), tf(st[q])];
                draw_stroke(g, pts, j);
                j += 1;
            }
        }
        for st in &gl.c {
            let pts: Vec<P> = st.iter().map(|p| tf(*p)).collect();
            draw_stroke(g, pts, j);
            j += 1;
        }
        cx += (gl.w + o.track) * s;
    }
}



// ---------------------------------------------------------------- the board surface
/// The board surface: a Canvas plus the frame number the chalk boils on.
pub struct Board<'a> {
    pub c: &'a mut Canvas,
    pub frame: u32,
    /// device pixels per logical unit (1.0 when drawing at the engine's 1080x1920)
    pub s: f64,
    pub beat: Option<usize>,
    /// the clip in force, in device pixels: the engine's paper pass reads it, because a pass over
    /// pixels has to know the box it is allowed to touch
    pub clip: Option<[f64; 4]>,
}

impl<'a> Board<'a> {
    pub fn new(c: &'a mut Canvas, frame: u32) -> Board<'a> {
        let s = c.size().0 as f64 / W;
        Board { c, frame, s, beat: None, clip: None }
    }

    pub fn fill_poly(&mut self, pts: &[P], color: &str, alpha: f64) {
        let _lap = Lap2::new(&T_FILL, &N_FILL);
        if pts.len() < 3 || alpha <= 0.0 { return; }
        let s = self.s;
        let mut p = Path::new();
        p.move_to((pts[0][0] * s) as f32, (pts[0][1] * s) as f32);
        for q in &pts[1..] { p.line_to((q[0] * s) as f32, (q[1] * s) as f32); }
        p.close();
        let mut col = parse_hex(color);
        col[3] = alpha as f32;
        self.c.fill(&p, &Paint::solid(col));
    }

    /// pen(): a jittered, sampled, tapered ribbon along the points, with an optional retrace.
    #[allow(clippy::too_many_arguments)]
    pub fn pen(&mut self, pts: &[P], w: f64, color: &str, seed: u32, wobble: f64, boil: f64, taper: f64, opacity: f64, retrace: bool, progress: f64) {
        let _lap = Lap2::new(&T_PEN, &N_PEN);
        if progress <= 0.0 { return; }
        let (nib, med_taper, pressure, med_retrace, med_wobble, rough) = (2.1f64, 0.55f64, 0.95f64, true, 1.4f64, 1.2f64);
        // the hand's boil: four distinct jitters, cycling. `frame / 4` alone advanced forever, so no
        // two frames ever repeated and nothing could be cached across boil groups; % 4 makes the cycle
        // four long, which is what a boiling line looks like anyway.
        let b = ((self.frame / 4) % 4) as f64;
        let base_pts = jitter(pts, wobble * med_wobble, seed);
        let wd = w * nib;
        let j1 = jitter(&base_pts, boil, js_u32(seed as f64 * 911.0 + b));
        let s1 = sample(&j1, false, 10);
        let main = ribbon(&up_to(&s1, progress), wd, seed, taper * med_taper, pressure, rough);
        self.fill_poly(&main, color, opacity);
        if retrace && med_retrace {
            let j2 = jitter(&base_pts, boil + 1.3 * med_wobble, js_u32(seed as f64 * 577.0 + b));
            let s2 = sample(&j2, false, 10);
            let re = ribbon(&up_to(&s2, progress), wd * 0.5, seed + 5, 1.0, pressure, rough);
            self.fill_poly(&re, color, opacity * 0.4);
        }
    }

    /// group(): draw into its own layer, run the passes over it, composite with the group's alpha.
    pub fn group(&mut self, textures: &[&str], blur: f64, alpha: f64, f: impl FnOnce(&mut Board)) {
        let _lap = Lap2::new(&T_GROUP, &N_GROUP);
        self.c.push_group(alpha as f32);
        let _b = std::time::Instant::now();
        f(self);
        T_GRP_BODY.fetch_add(_b.elapsed().as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);
        if blur > 0.0 {
            let _t = std::time::Instant::now();
            // NOT bounded: a boxed blur was proved exact in a standalone two-pass test (dilate the
            // content box by 3k+2 and the restriction is exact) but still moved pixels in the
            // renderer, so the second cause is not found yet. Whole canvas until it is.
            self.c.blur((blur * self.s) as f32);
            N_BLUR.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        for t in textures {
            let _t = std::time::Instant::now();
            let (w, h) = self.c.size();
            // tooth only multiplies by a factor, so it cannot change a pixel whose alpha is zero, and
            // the group's layer starts empty: run it over the box the group actually drew into.
            match self.c.content_box() {
                Some((x0, y0, x1, y1)) => texpass::tooth_rect(self.c.pixels_mut(), w, h, t, self.s, x0, y0, x1, y1),
                None => {}
            }
            T_TOOTH.fetch_add(_t.elapsed().as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);
            N_TOOTH.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        self.c.pop_group();
    }

    pub fn radial(&mut self, cx: f64, cy: f64, r0: f64, r1: f64, stops: &[(f64, &str)]) {
        let _lap = Lap2::new(&T_RAD, &N_RAD);
        let s = self.s as f32;
        let st: Vec<Rgba> = stops.iter().map(|(_t, c)| parse_hex(c)).collect();
        let (w, h) = self.c.size();
        let paint = Paint::radial((cx as f32 * s, cy as f32 * s), r0 as f32 * s, r1 as f32 * s, st);
        let rect = Path::rect(0.0, 0.0, w as f32, h as f32);
        self.c.fill(&rect, &paint);
    }

    /// Clip to a rect, tracking the box here as well: the pixel passes below have to respect it.
    pub fn clip_rect(&mut self, x: f64, y: f64, w: f64, h: f64) {
        let s = self.s;
        self.c.clip_rect((x * s) as f32, (y * s) as f32, (w * s) as f32, (h * s) as f32);
        let r = [x * s, y * s, (x + w) * s, (y + h) * s];
        self.clip = Some(match self.clip {
            Some(c) => [c[0].max(r[0]), c[1].max(r[1]), c[2].min(r[2]), c[3].min(r[3])],
            None => r,
        });
    }

    pub fn clip_clear(&mut self) { self.clip = None; }

    /// The engine's paper pass runs over the clip box only. A pass over raw pixels does not obey the
    /// canvas clip by itself, so the pixels outside the box are put back afterwards: same pixels, same
    /// tile phase (the tile is indexed by absolute x and y, so a sub-buffer would shift the pattern).
    pub fn paper(&mut self, kind: &str, opacity: f64) {
        let _lap = Lap2::new(&T_PAPER, &N_PAPER);
        let (w, h) = self.c.size();
        let box4 = self.clip;
        let saved = box4.map(|b| {
            let (x0, y0) = (b[0].floor().max(0.0) as usize, b[1].floor().max(0.0) as usize);
            let (x1, y1) = ((b[2].ceil() as usize).min(w), (b[3].ceil() as usize).min(h));
            let mut keep: Vec<(usize, [f32; 4])> = Vec::new();
            {
                let px = self.c.pixels();
                for y in 0..h {
                    for x in 0..w {
                        if y >= y0 && y < y1 && x >= x0 && x < x1 { continue; }
                        let i = (y * w + x) * 4;
                        keep.push((i, [px[i], px[i + 1], px[i + 2], px[i + 3]]));
                    }
                }
            }
            keep
        });
        texpass::paper(self.c.pixels_mut(), w, h, kind, opacity);
        if let Some(keep) = saved {
            let px = self.c.pixels_mut();
            for (i, v) in keep { px[i] = v[0]; px[i + 1] = v[1]; px[i + 2] = v[2]; px[i + 3] = v[3]; }
        }
    }

    /// chalk(): one pass of dust (wide, soft, faint), then the stroke itself broken by the board's tooth
    pub fn chalk(&mut self, dust_alpha: f64, f: impl Fn(&mut Board, bool)) {
        self.group(&[], 3.2, dust_alpha, |g| f(g, true));
        self.group(&["pencilTooth", "risoSpeck"], 0.0, 1.0, |g| f(g, false));
    }

    pub fn letter(&mut self, text: &str, x: f64, y: f64, o: &LetterOpts) {
        let _lap = Lap2::new(&T_LET, &N_LET);
        letter(self, text, x, y, o);
    }

    /// the board ground: a radial ground, the sheet's coldpress, and the ghosts of erased lessons
    pub fn ground(&mut self) {
        self.radial(W * 0.5, H * 0.45, W * 0.07, H * 0.78, &[(0.0, "#35493f"), (0.62, "#27352f"), (1.0, "#161f1c")]);
        self.paper("coldpress", 0.3);
        self.ghosts();
    }

    /// the ghosts of erased lessons, so the board is a board and not a background
    pub fn ghosts(&mut self) {
        self.group(&[], 0.0, 1.0, |g| {
            let mut r = Rng::new(5);
            for i in 0..6 {
                let cx = W * (0.1 + r.next() * 0.8);
                let cy = H * (0.26 + r.next() * 0.62);
                let rr = W * (0.13 + r.next() * 0.19);
                let a0 = r.next() * 6.0;
                let mut pts: Vec<P> = Vec::new();
                for k in 0..=12 {
                    let a = a0 + (k as f64 / 12.0) * 2.2;
                    pts.push([cx + a.cos() * rr, cy + a.sin() * rr * 0.55]);
                }
                let w = W * (0.035 + r.next() * 0.025);
                g.pen(&pts, w, CHALK, 6 + i as u32, 3.0, 0.0, 0.4, 0.028, false, 1.0);
            }
        });
    }
}

fn at(f: f64, a: f64, b: f64) -> f64 { clamp01((f - a) / (b - a).max(1.0)) }

fn lo(cap: f64, color: &str, seed: u32, align: &str, w: f64, opacity: f64, progress: f64) -> LetterOpts {
    LetterOpts { cap, color: color.into(), seed, align: align.into(), w: Some(w), opacity, progress, ..Default::default() }
}

// ---------------------------------------------------------------- scenes
fn hold_punchline(g: &mut Board, p: f64, lines: &[&str], cap: f64, y: f64, color: &str, last: &str, seed: u32) {
    let n = lines.len();
    for (i, t) in lines.iter().enumerate() {
        let q = clamp01(p / 0.5 - i as f64 * 0.1);
        if q <= 0.0 { continue; }
        let c = if i == n - 1 { last } else { color };
        let ly = y + i as f64 * cap * 1.45;
        let l = lo(cap, c, seed + i as u32, "center", (1.6f64).max(cap * 0.055), 0.96, q);
        g.chalk(0.18, |g, _d| g.letter(t, W / 2.0, ly, &l));
    }
}

fn label(g: &mut Board, p: f64, txt: &str, at_p: [f64; 2], cap: f64, align: &str, color: &str, seed: u32) {
    g.chalk(0.18, |g, _d| {
        let prog = clamp01(p * 2.8 - 0.4);
        g.letter(txt, at_p[0], at_p[1], &lo(cap, color, seed + 1, align, (1.2f64).max(cap * 0.06), 0.95, prog));
    });
}


// ---------------------------------------------------------------- subjects (kit.rs)
const THERMO_CAP: f64 = 52.0;

/// line(): the kit's chalk line - a wide faint dust pass, then the stroke itself
#[allow(clippy::too_many_arguments)]
fn line(g: &mut Board, dust: bool, pts: &[P], w: f64, color: &str, seed: u32, op: f64, wob: f64, progress: f64) {
    g.pen(pts, if dust { w * 2.6 } else { w }, color, seed, wob, 0.0, 1.0, op, !dust, progress);
}

fn chalk_box(g: &mut Board, dust: bool, x: f64, y: f64, w: f64, h: f64, p: f64, color: &str, seed: u32) {
    let edges: [&[P]; 4] = [
        &[[x, y], [x + w, y]],
        &[[x + w, y], [x + w, y + h]],
        &[[x + w, y + h], [x, y + h]],
        &[[x, y + h], [x, y]],
    ];
    for (i, e) in edges.iter().enumerate() {
        let q = clamp01(p * 4.0 - i as f64);
        if q > 0.0 { line(g, dust, e, 3.4, color, seed + i as u32, 0.9, 1.1, q); }
    }
}

/// LETTER: the kit's one way into the lettering. Capitals only; lowercase is uppercased.
fn LETTER(g: &mut Board, text: &str, x: f64, y: f64, o: &LetterOpts) {
    let t = text.to_uppercase();
    if t.is_empty() { return; }
    g.letter(&t, x, y, o);
}

pub struct Thermo { pub cx: f64, pub bulb: [f64; 2], pub bulb_r: f64, pub tube_w: f64, pub top: f64, pub bottom: f64, pub level: f64, pub level_y: f64, pub text: String, pub read_x: f64, pub read_y: f64 }

pub fn thermometer_parts(b: [f64; 4], value: f64, range: [f64; 2], unit: &str) -> Thermo {
    let (x, y, w, h) = (b[0], b[1], b[2], b[3]);
    let cx = x + w / 2.0;
    let bulb_r = (w * 0.3).min(h * 0.2);
    let bulb = [cx, y + h - bulb_r];
    let tube_w = w * 0.3;
    let top = y;
    let bottom = bulb[1] - bulb_r;
    let level = (value - range[0]) / (range[1] - range[0]).max(1e-9);
    let shown = if value.fract() == 0.0 { format!("{}", value as i64) } else { format!("{}", value) };
    let text = format!("{}{}", shown, unit);
    let level_y = bottom - level * (bottom - top);
    let read_y = (level_y - THERMO_CAP / 2.0).max(top + 4.0).min(bottom - THERMO_CAP - 4.0);
    let read_x = cx + tube_w / 2.0 + 58.0;
    Thermo { cx, bulb, bulb_r, tube_w, top, bottom, level, level_y, text, read_x, read_y }
}

fn thermometer(g: &mut Board, dust: bool, b: [f64; 4], p: f64, seed: u32, value: f64, range: [f64; 2], unit: &str) {
    let t = thermometer_parts(b, value, range, unit);
    let q = clamp01(p);
    let qs = clamp01(q / 0.55);
    let qf = clamp01((q - 0.5) / 0.5);
    let half = t.tube_w / 2.0;
    let (cx, top, bottom) = (t.cx, t.top, t.bottom);
    line(g, dust, &[[cx - half, bottom], [cx - half, top]], 3.2, CHALK, seed + 31, 0.92, 0.7, qs);
    line(g, dust, &[[cx + half, bottom], [cx + half, top]], 3.2, CHALK, seed + 32, 0.92, 0.7, qs);
    line(g, dust, &[[cx - half, top], [cx + half, top]], 3.0, CHALK, seed + 33, 0.92, 0.6, clamp01((q - 0.45) / 0.2));
    let mut ring: Vec<P> = Vec::new();
    for i in 0..=16 {
        let a = (i as f64 / 16.0) * std::f64::consts::PI * 2.0;
        ring.push([t.bulb[0] + a.cos() * t.bulb_r, t.bulb[1] + a.sin() * t.bulb_r]);
    }
    let qk = clamp01((q - 0.3) / 0.4);
    if qk > 0.0 {
        for i in 0..=10 {
            let ty = bottom - (i as f64 / 10.0) * (bottom - top);
            let len = if i % 5 == 0 { 30.0 } else { 17.0 };
            if i as f64 / 10.0 > qk { break; }
            line(g, dust, &[[cx + half + 8.0, ty], [cx + half + 8.0 + len, ty]], 2.2, CHALK, seed + 40 + i as u32, 0.7, 0.6, 1.0);
        }
    }
    if qf > 0.0 {
        let col_w = (6.0f64).max(t.tube_w * 0.72);
        let col_top = t.level_y;
        let col_bot = t.bulb[1];
        let chord_gap = 4.0;
        let mut yy = col_bot;
        while yy > col_top {
            let hw = col_w / 2.0;
            line(g, false, &[[cx - hw, yy.max(col_top)], [cx + hw, yy.max(col_top)]], chord_gap + 1.2, PINK, seed + 51, 0.95, 0.5, qf);
            yy -= chord_gap;
        }
        let bands = 44;
        for k in 0..bands {
            let yy = t.bulb[1] - t.bulb_r + ((k as f64 + 0.5) * 2.0 * t.bulb_r) / bands as f64;
            let dy = yy - t.bulb[1];
            let hw = (t.bulb_r * t.bulb_r - dy * dy).max(0.0).sqrt() - 2.0;
            if hw > 1.0 { line(g, false, &[[t.bulb[0] - hw, yy], [t.bulb[0] + hw, yy]], 4.0, PINK, seed + 60 + k as u32, 0.7, 0.3, qf); }
        }
    }
    line(g, dust, &ring, 3.2, CHALK, seed + 34, 0.92, 0.7, qs);
    let qr = clamp01((q - 0.45) / 0.18);
    if qr > 0.0 {
        let (rx, ry) = (t.read_x, t.read_y);
        // The unit is drawn at 1.5x cap, on the same baseline, so the degree sign is legible at 720
        // wide: at the reading's own cap the degree glyph is a two-pixel mark that a viewer reads as
        // a hyphen. This is the thermometer beat only - it is a deliberate departure from the
        // engine's rendering, whose degree sign is correct but invisible at this size.
        let num = t.text.strip_suffix(unit).unwrap_or(&t.text).to_string();
        let l = lo(THERMO_CAP, YEL, seed + 70, "left", 3.0, 0.95, qr);
        LETTER(g, &num, rx, ry, &l);
        if !unit.is_empty() {
            let adv = width(&num, THERMO_CAP, 1.25);
            // The face's degree glyph is two pixels at this cap and reads as a hyphen at 720 wide, so
            // the degree is drawn as its own ring element at a size that survives the downscale, and
            // the rest of the unit is drawn normally after it. Thermometer readings only.
            if let Some(rest) = unit.strip_prefix('\u{b0}') {
                let r = THERMO_CAP * 0.15;
                let (ccx, ccy) = (rx + adv + 3.0 + r, ry + r * 1.6);
                let mut ring: Vec<P> = Vec::new();
                for i in 0..=20 {
                    let a = i as f64 / 20.0 * std::f64::consts::TAU;
                    ring.push([ccx + a.cos() * r, ccy + a.sin() * r]);
                }
                g.pen(&ring, 4.6, YEL, seed + 72, 0.35, 0.25, 1.0, 0.95, false, qr);
                let l2 = lo(THERMO_CAP, YEL, seed + 71, "left", 3.0, 0.95, qr);
                LETTER(g, rest, rx + adv + 6.0 + 2.0 * r, ry, &l2);
            } else {
                let l2 = lo(THERMO_CAP, YEL, seed + 71, "left", 3.0, 0.95, qr);
                LETTER(g, unit, rx + adv + 2.0, ry, &l2);
            }
        }
    }
}

pub struct Note { pub text: String, pub at: [f64; 2], pub cap: f64 }

fn subject(g: &mut Board, p: f64, kind: &str, b: [f64; 4], value: f64, range: [f64; 2], unit: &str, notes: &[Note], seed: u32) {
    let pp = clamp01(p / 0.8);
    match kind {
        "thermometer" => g.chalk(0.2, |g, dust| thermometer(g, dust, b, pp, seed, value, range, unit)),
        "metalBlock" => g.chalk(0.2, |g, dust| metal_block(g, dust, b, pp, seed, if value.is_nan() { None } else { Some(value) }, unit)),
        "woodBlock" => g.chalk(0.2, |g, dust| wood_block(g, dust, b, pp, seed, if value.is_nan() { None } else { Some(value) }, unit)),
        other => panic!("subject {other} is not ported yet"),
    }
    let note_p = clamp01((p - 0.42) / 0.34);
    for (i, n) in notes.iter().enumerate() {
        if note_p <= 0.0 { continue; }
        let prog = clamp01(note_p * 1.4 - i as f64 * 0.2);
        let l = lo(n.cap, CHALK, seed + 20 + i as u32, "center", (1.6f64).max(n.cap * 0.06), 0.95, prog);
        g.chalk(0.16, |g, _d| LETTER(g, &n.text, n.at[0], n.at[1], &l));
    }
}



const BLUE: &str = "#a9d3e8";

fn block_reading(g: &mut Board, b: [f64; 4], p: f64, seed: u32, value: Option<f64>, unit: &str) {
    let v = match value { Some(v) => v, None => return };
    let q = clamp01((p - 0.78) / 0.22);
    if q <= 0.0 { return; }
    let shown = if v.fract() == 0.0 { format!("{}", v as i64) } else { format!("{}", v) };
    let txt = format!("{}{}", shown, unit);
    let l = lo(52.0, YEL, seed + 95, "center", 3.0, 0.95, q);
    let (x, y, w, h) = (b[0], b[1], b[2], b[3]);
    LETTER(g, &txt, x + w / 2.0, y + h * 0.60, &l);
}

fn metal_block(g: &mut Board, dust: bool, b: [f64; 4], p: f64, seed: u32, value: Option<f64>, unit: &str) {
    let (x, y, w, h) = (b[0], b[1], b[2], b[3]);
    chalk_box(g, dust, x, y, w, h, clamp01(p / 0.5), CHALK, seed);
    let q = clamp01((p - 0.3) / 0.7);
    if q <= 0.0 { return; }
    let gap = 17.0;
    let mut lines: Vec<Vec<P>> = Vec::new();
    let mut c = x + y + h;
    while c <= x + w + y + h {
        let xa = (x + 4.0f64).max(c - (y + h - 4.0));
        let ya = c - xa;
        let xb = (x + w - 4.0f64).min(c - (y + 4.0));
        let yb = c - xb;
        if xa < xb { lines.push(vec![[xa, ya], [xb, yb]]); }
        c += gap;
    }
    let n = lines.len();
    for (i, seg) in lines.iter().enumerate() {
        if i as f64 / (n.max(2) - 1) as f64 > q { continue; }
        line(g, dust, seg, 2.1, BLUE, seed + i as u32, 0.42, 0.5, 1.0);
    }
    if q > 0.6 {
        let a = clamp01((q - 0.6) / 0.4);
        line(g, dust, &[[x + w * 0.22, y + h * 0.72], [x + w * 0.52, y + h * 0.26]], 4.5, CHALK, seed + 91, 0.5, 0.4, a);
    }
    block_reading(g, b, p, seed, value, unit);
}

fn wood_block(g: &mut Board, dust: bool, b: [f64; 4], p: f64, seed: u32, value: Option<f64>, unit: &str) {
    let (x, y, w, h) = (b[0], b[1], b[2], b[3]);
    chalk_box(g, dust, x, y, w, h, clamp01(p / 0.5), CHALK, seed);
    let q = clamp01((p - 0.3) / 0.7);
    if q <= 0.0 { return; }
    let mut rows: Vec<Vec<P>> = Vec::new();
    let mut gy = y + 20.0;
    while gy < y + h - 10.0 {
        let mut pts: Vec<P> = Vec::new();
        let mut gx = x + 8.0;
        while gx <= x + w - 8.0 {
            pts.push([gx, gy + ((gx - x) * 0.028 + gy * 0.05).sin() * 3.2]);
            gx += 36.0;
        }
        rows.push(pts);
        gy += 26.0;
    }
    let n = rows.len();
    for (i, pts) in rows.iter().enumerate() {
        if i as f64 / (n.max(2) - 1) as f64 > q { continue; }
        line(g, dust, pts, 2.0, YEL, seed + i as u32, 0.4, 1.7, 1.0);
    }
    if q > 0.7 {
        let kx = x + w * 0.24;
        let ky = y + h * 0.26;
        let r = w.min(h) * 0.09;
        let mut pts: Vec<P> = Vec::new();
        for i in 0..=14 {
            let a = (i as f64 / 14.0) * std::f64::consts::PI * 2.0;
            pts.push([kx + a.cos() * r * 1.5, ky + a.sin() * r]);
        }
        line(g, dust, &pts, 2.2, YEL, seed + 71, 0.6, 1.1, clamp01((q - 0.7) / 0.3));
    }
    block_reading(g, b, p, seed, value, unit);
}

// ---------------------------------------------------------------- counters and bars (kit.rs)
fn fmt_fixed(v: f64, dec: usize) -> String { format!("{:.*}", dec, v) }

#[allow(clippy::too_many_arguments)]
fn counter(g: &mut Board, p: f64, from: f64, target: f64, dec: usize, at_p: [f64; 2], cap: f64,
           label: Option<&str>, note: Option<&str>, unit: &str, label_cap: f64, note_cap: f64) {
    let from_text = format!("{}{}", fmt_fixed(from, dec), unit);
    let to_text = format!("{}{}", fmt_fixed(target, dec), unit);
    let falls = (target - from).abs() > 1e-9;
    g.chalk(0.18, |g, dust| {
        if let Some(l) = label {
            LETTER(g, l, at_p[0], at_p[1] - cap * 0.95, &lo(label_cap, CHALK, 860, "center", 2.0, 0.95, clamp01(p * 4.0)));
        }
        LETTER(g, &from_text, at_p[0], at_p[1], &lo(cap, YEL, 870, "center", (2.0f64).max(cap * 0.06), 0.96, clamp01(p * 2.6)));
        if !falls {
            if let Some(n) = note {
                LETTER(g, n, at_p[0], at_p[1] + cap * 1.5, &lo(note_cap, CHALK, 880, "center", 1.8, 0.9, clamp01((p - 0.5) * 3.0)));
            }
            return;
        }
        let half = width(&from_text, cap, 1.25) / 2.0;
        let ax = at_p[0] - half - 46.0;
        let a0 = at_p[1] + cap * 0.42;
        let a1 = at_p[1] + cap * 1.62;
        let aw = (5.0f64).max(cap * 0.13);
        let qa = clamp01((p - 0.40) / 0.16);
        if qa > 0.0 { line(g, dust, &[[ax, a0], [ax, a0 + (a1 - a0) * qa]], aw, YEL, 875, 0.9, 0.5, 1.0); }
        let qh = clamp01((p - 0.54) / 0.08);
        let hl = (20.0f64).max(cap * 0.34);
        if qh > 0.0 {
            line(g, dust, &[[ax, a1], [ax - hl, a1 - hl]], aw, YEL, 876, 0.9, 0.5, qh);
            line(g, dust, &[[ax, a1], [ax + hl, a1 - hl]], aw, YEL, 877, 0.9, 0.5, qh);
        }
        LETTER(g, &to_text, at_p[0], at_p[1] + cap * 1.22, &lo(cap, YEL, 890, "center", (2.0f64).max(cap * 0.06), 0.96, clamp01((p - 0.46) / 0.22)));
        if let Some(n) = note {
            LETTER(g, n, at_p[0], at_p[1] + cap * 2.62, &lo(note_cap, CHALK, 895, "center", 1.8, 0.9, clamp01((p - 0.58) / 0.22)));
        }
    });
}

pub struct Bar { pub label: String, pub value: f64 }

#[allow(clippy::too_many_arguments)]
fn bars(g: &mut Board, p: f64, list: &[Bar], maxv: f64, x0: f64, w: f64, h: f64, gap: f64, y0: f64,
        cap: f64, num_cap: f64, unit: &str, vs: Option<&str>) {
    g.chalk(0.18, |g, dust| {
        for (i, b) in list.iter().enumerate() {
            let y = y0 + i as f64 * (h + gap);
            let frac = clamp01(b.value / maxv);
            chalk_box(g, dust, x0, y, w, h, clamp01(p / 0.13), CHALK, 700 + i as u32);
            let q = clamp01((p - 0.065) / 0.13);
            let bw = (11.0f64).max(frac * (w - 6.0));
            if q > 0.0 {
                let bands = (3.0f64).max((h / 12.0).round());
                for k in 0..bands as u32 {
                    let yy = y + 3.0 + (k as f64 + 0.5) * ((h - 6.0) / bands);
                    let x1 = x0 + 3.0 + (5.0f64).max(bw - 6.0) * q;
                    line(g, false, &[[x0 + 3.0, yy], [x1, yy]], (h - 6.0) / bands - 1.5, PINK, 760 + i as u32 * 12 + k, 0.5, 0.3, 1.0);
                }
            }
            let ql = clamp01((p - 0.02) / 0.11);
            if ql > 0.0 {
                LETTER(g, &b.label, x0, y - cap - 10.0, &lo(cap, CHALK, 800 + i as u32, "left", (1.4f64).max(cap * 0.06), 0.95, ql));
            }
            let qn = clamp01((p - 0.11) / 0.15);
            if qn > 0.0 {
                let shown = if b.value.fract() == 0.0 { format!("{}", b.value as i64) } else { format!("{}", b.value) };
                let txt = format!("{}{}", shown, unit);
                LETTER(g, &txt, x0 + w, y - num_cap - 14.0, &lo(num_cap, YEL, 820 + i as u32, "right", (1.6f64).max(num_cap * 0.06), 0.95, qn));
            }
        }
        let qv = clamp01((p - 0.55) / 0.15);
        if qv > 0.0 {
            if let Some(vs) = vs {
                let y = y0 + list.len() as f64 * (h + gap) + 30.0;
                LETTER(g, vs, 540.0, y, &lo(52.0, YEL, 840, "center", 3.0, 0.95, qv));
            }
        }
    });
}


// ---------------------------------------------------------------- before/after, annotate, wipe (kit.rs)
fn before_after(g: &mut Board, p: f64, y: f64, ltitle: &str, lvalue: &str, rtitle: &str, rvalue: &str, vs: Option<&str>) {
    let bw = W * 0.34;
    let bh = bw * 0.9;
    let xl = W * 0.08;
    let xr = W * 0.58;
    let tcap = 48.0;
    let vcap = 64.0;
    let side_at = |x: f64| ([x + bw / 2.0, y + bh + 22.0], [x + bw / 2.0, y + bh * 0.5 - vcap / 2.0]);
    let (lt, lv) = side_at(xl);
    let (rt, rv) = side_at(xr);
    let p1 = clamp01(p / 0.45);
    let p2 = clamp01((p - 0.35) / 0.45);
    let p3 = clamp01((p - 0.8) / 0.2);
    g.chalk(0.2, |g, dust| chalk_box(g, dust, xl, y, bw, bh, p1, CHALK, 71));
    g.chalk(0.2, |g, dust| chalk_box(g, dust, xr, y, bw, bh, p2, CHALK, 75));
    g.chalk(0.16, |g, _dust| {
        LETTER(g, ltitle, lt[0], lt[1], &lo(tcap, YEL, 72, "center", 2.4, 0.92, p1));
        LETTER(g, lvalue, lv[0], lv[1], &lo(vcap, CHALK, 73, "center", 3.0, 0.95, p1));
        LETTER(g, rtitle, rt[0], rt[1], &lo(tcap, YEL, 76, "center", 2.4, 0.92, p2));
        LETTER(g, rvalue, rv[0], rv[1], &lo(vcap, CHALK, 77, "center", 3.0, 0.95, p2));
        if let Some(vs) = vs {
            if !vs.trim().is_empty() && p3 > 0.0 {
                LETTER(g, vs, W / 2.0, y + bh * 0.5 - tcap / 2.0, &lo(tcap, PINK, 79, "center", 2.4, 0.9, p3));
            }
        }
    });
}

fn draw_then_annotate(g: &mut Board, p: f64, b: [f64; 4], color: &str, notes: &[Note], seed: u32) {
    let draw_p = clamp01(p / 0.6);
    let note_p = clamp01((p - 0.42) / 0.34);
    g.chalk(0.2, |g, dust| chalk_box(g, dust, b[0], b[1], b[2], b[3], draw_p, color, seed));
    for (i, n) in notes.iter().enumerate() {
        if note_p <= 0.0 { continue; }
        let prog = clamp01(note_p * 1.4 - i as f64 * 0.2);
        let l = lo(n.cap, CHALK, seed + 10 + i as u32, "center", (1.2f64).max(n.cap * 0.06), 0.95, prog);
        g.chalk(0.16, |g, _d| LETTER(g, &n.text, n.at[0], n.at[1], &l));
    }
}

/// wipe: the same board redrawn inside the clip, so an erased board is a clean board, not a lighter patch
fn wipe(g: &mut Board, p: f64) {
    let front = -0.06 * H + clamp01(p) * 1.12 * H;
    g.c.save();
    g.clip_rect(0.0, 0.0, W, front.max(0.0));
    g.ground();
    g.clip_clear();
    g.c.restore();
    g.group(&[], 0.0, 1.0, |g| {
        for i in 0..3 {
            let y0 = front - 30.0 + i as f64 * 20.0;
            let y1 = front - 18.0 + i as f64 * 26.0;
            let y2 = front - 34.0 + i as f64 * 18.0;
            g.pen(&[[W * 0.05, y0], [W * 0.5, y1], [W * 0.95, y2]], 30.0, CHALK, 300 + i as u32, 2.4, 0.0, 0.5, 0.045, false, 1.0);
        }
    });
}


// ---------------------------------------------------------------- hand and arrow (kit.rs)
const HAND_PALM: [[f64; 2]; 35] = [
    [-0.30, 0.66], [-0.305, 0.50], [-0.31, 0.44], [-0.305, 0.37], [-0.285, 0.345], [-0.215, 0.345],
    [-0.195, 0.38], [-0.19, 0.47], [-0.14, 0.47], [-0.135, 0.30], [-0.115, 0.265], [-0.045, 0.26],
    [-0.025, 0.30], [-0.02, 0.47], [0.03, 0.47], [0.035, 0.28], [0.055, 0.235], [0.125, 0.23],
    [0.145, 0.28], [0.15, 0.47], [0.20, 0.47], [0.205, 0.35], [0.225, 0.305], [0.295, 0.31],
    [0.315, 0.37], [0.31, 0.46], [0.305, 0.58], [0.285, 0.72], [0.245, 0.84], [0.13, 0.93],
    [0.0, 0.95], [-0.14, 0.93], [-0.255, 0.84], [-0.30, 0.72], [-0.30, 0.66],
];
const HAND_THUMB: [[f64; 2]; 7] = [[0.30, 0.74], [0.42, 0.69], [0.51, 0.59], [0.50, 0.50], [0.41, 0.51], [0.31, 0.59], [0.30, 0.74]];

fn hand_pts(b: [f64; 4]) -> (Vec<P>, Vec<P>, [Vec<P>; 3]) {
    let (x, y, w, h) = (b[0], b[1], b[2], b[3]);
    let cx = x + w / 2.0;
    let u = |uu: f64, vv: f64| -> P { [cx + uu * w, y + vv * h] };
    let palm: Vec<P> = HAND_PALM.iter().map(|p| u(p[0], p[1])).collect();
    let thumb: Vec<P> = HAND_THUMB.iter().map(|p| u(p[0], p[1])).collect();
    let wrist = [vec![u(-0.16, 0.95), u(-0.15, 1.10)], vec![u(0.16, 0.95), u(0.15, 1.10)], vec![u(0.15, 1.10), u(0.0, 1.12), u(-0.15, 1.10)]];
    (palm, thumb, wrist)
}

pub fn hand_anchor(b: [f64; 4], point: &str) -> Option<[f64; 2]> {
    let (palm, thumb, _) = hand_pts(b);
    let mid = |a: P, c: P| -> [f64; 2] { [(a[0] + c[0]) / 2.0, (a[1] + c[1]) / 2.0] };
    Some(match point {
        "fingertip:pinky" => mid(palm[4], palm[5]),
        "fingertip:ring" => mid(palm[10], palm[11]),
        "fingertip:middle" => mid(palm[16], palm[17]),
        "fingertip:index" => mid(palm[22], palm[23]),
        "thumb-tip" => mid(thumb[2], thumb[3]),
        "palm-centre" => mid(palm[0], palm[26]),
        "heel" => mid(palm[29], palm[31]),
        _ => return None,
    })
}

fn hand(g: &mut Board, dust: bool, b: [f64; 4], p: f64, seed: u32) {
    let q = clamp01(p);
    let (palm, thumb, wrist) = hand_pts(b);
    line(g, dust, &palm, 3.4, CHALK, seed + 21, 0.94, 0.8, clamp01(q * 1.25));
    let qt = clamp01(q * 2.0 - 0.55);
    if qt > 0.0 { line(g, dust, &thumb, 3.2, CHALK, seed + 24, 0.9, 0.9, qt); }
    let qw = clamp01(q * 1.6 - 0.5);
    if qw > 0.0 {
        line(g, dust, &wrist[0], 3.2, CHALK, seed + 25, 0.9, 0.9, qw);
        line(g, dust, &wrist[1], 3.2, CHALK, seed + 26, 0.9, 0.9, qw);
        line(g, dust, &wrist[2], 3.0, CHALK, seed + 28, 0.9, 1.0, qw);
    }
    let qc = clamp01(q * 2.4 - 1.1);
    if qc > 0.0 {
        let (x, y, w, h) = (b[0], b[1], b[2], b[3]);
        let cx = x + w / 2.0;
        let u = |uu: f64, vv: f64| -> P { [cx + uu * w, y + vv * h] };
        for (i, uu) in [-0.255f64, -0.08, 0.085, 0.25].iter().enumerate() {
            line(g, dust, &[u(uu - 0.035, 0.44), u(uu + 0.035, 0.45)], 2.2, CHALK, seed + 50 + i as u32, 0.5, 1.0, qc);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn arrow(g: &mut Board, p: f64, from: [f64; 2], to: [f64; 2], color: &str, draw_s: Option<f64>, beat_s: f64,
         freeze: Option<f64>, resume: Option<f64>, label: Option<&str>, label_at: Option<[f64; 2]>,
         label_cap: f64, shaft_w: f64, seed: u32, head_len: f64) {
    let draw_s = draw_s.unwrap_or(beat_s);
    let frac = if beat_s > 0.0 { clampf(draw_s / beat_s, 0.02, 1.0) } else { 1.0 };
    let stop = freeze.map(|v| clampf(v, 0.02, 1.0)).unwrap_or(1.0);
    let held = clamp01(p / frac).min(stop);
    let q = match resume {
        Some(r) if p > r => stop + (1.0 - stop) * clamp01((p - r) / (1.0 - r)),
        _ => held,
    };
    if q <= 0.0 { return; }
    let word_at: Option<[f64; 2]> = match (label, label_at) {
        (None, _) => None,
        (Some(_), Some(a)) => Some(a),
        (Some(_), None) => {
            let (x0, y0) = (from[0], from[1]);
            let (x1, y1) = (to[0], to[1]);
            let (dx, dy) = (x1 - x0, y1 - y0);
            let l = dx.hypot(dy).max(1e-9);
            let t = 0.72;
            let gap = 96.0;
            Some([x0 + dx * t + (-dy / l) * gap, y0 + dy * t + (dx / l) * gap])
        }
    };
    g.chalk(0.18, |g, dust| {
        let (x0, y0) = (from[0], from[1]);
        let (x1, y1) = (to[0], to[1]);
        let (mx, my) = (x0 + (x1 - x0) * q, y0 + (y1 - y0) * q);
        line(g, dust, &[[x0, y0], [mx, my]], shaft_w, color, seed, 0.9, 1.2, 1.0);
        let head = clamp01((q - 0.7) / 0.3);
        if head > 0.0 {
            let a = (y1 - y0).atan2(x1 - x0);
            line(g, dust, &[[mx, my], [mx - head_len * (a - 0.42).cos(), my - head_len * (a - 0.42).sin()]], shaft_w, color, seed + 1, 0.9, 1.1, head);
            line(g, dust, &[[mx, my], [mx - head_len * (a + 0.42).cos(), my - head_len * (a + 0.42).sin()]], shaft_w, color, seed + 2, 0.9, 1.1, head);
        }
    });
    if let (Some(w), Some(at)) = (label, word_at) {
        let qw = clamp01((p - 0.26) / 0.12);
        if qw > 0.0 {
            let l = lo(label_cap, YEL, seed + 40, "center", 2.4, 0.95, qw);
            g.chalk(0.18, |g, _d| LETTER(g, w, at[0], at[1], &l));
        }
    }
}

// ---------------------------------------------------------------- the plan
pub enum Scene {
    HoldPunchline { lines: Vec<String>, cap: f64, y: f64, color: String, last: String, seed: u32 },
    Label { text: String, at: [f64; 2], cap: f64, align: String, color: String, seed: u32 },
    Subject { kind: String, b: [f64; 4], value: f64, range: [f64; 2], unit: String, notes: Vec<Note>, seed: u32 },
    Counter { value: f64, target: f64, decimals: usize, at: [f64; 2], cap: f64, label: Option<String>, note: Option<String>, unit: String, label_cap: f64, note_cap: f64 },
    BeforeAfter { y: f64, ltitle: String, lvalue: String, rtitle: String, rvalue: String, vs: Option<String> },
    DrawAnnotate { b: [f64; 4], color: String, notes: Vec<Note>, seed: u32 },
    Wipe,
    Hand { b: [f64; 4], seed: u32 },
    Arrow { from: [f64; 2], to: [f64; 2], color: String, draw_s: Option<f64>, beat_s: f64, freeze: Option<f64>,
            resume: Option<f64>, label: Option<String>, label_at: Option<[f64; 2]>, label_cap: f64, shaft_w: f64, seed: u32, head_len: f64 },
    Bars { bars: Vec<Bar>, max: f64, x: f64, w: f64, h: f64, gap: f64, y: f64, cap: f64, num_cap: f64, unit: String, vs: Option<String> },
}

pub struct Beat { pub start: f64, pub end: f64, pub scene: Scene }

pub fn draw(g: &mut Board, beats: &[Beat], local: f64) { draw_from(g, beats, local, 0.0) }

/// `first_p0` starts the OPENING beat already partly drawn. The film pass passes 0.7 so the first
/// frame carries a readable title instead of 1.6 seconds of empty board: the first second is where a
/// viewer decides whether to keep watching, and a blank board spends it. This is a deliberate
/// departure from the engine, which starts the title from nothing - recorded as an improvement, not
/// as parity.
// scratch-only attribution: time and call count for each drawing primitive
pub static T_PEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static N_PEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static T_FILL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static N_FILL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static T_LET: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static N_LET: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static T_PAPER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static N_PAPER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static T_RAD: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static T_GROUP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static N_GROUP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static T_BLUR: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static N_BLUR: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static T_TOOTH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static N_TOOTH: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static T_GRP_BODY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub static N_RAD: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub struct Lap2<'a> { t: std::time::Instant, ns: &'a std::sync::atomic::AtomicU64 }
impl<'a> Lap2<'a> {
    fn new(ns: &'a std::sync::atomic::AtomicU64, n: &'a std::sync::atomic::AtomicU64) -> Lap2<'a> {
        n.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Lap2 { t: std::time::Instant::now(), ns }
    }
}
impl Drop for Lap2<'_> {
    fn drop(&mut self) { self.ns.fetch_add(self.t.elapsed().as_nanos() as u64, std::sync::atomic::Ordering::Relaxed); }
}

pub static BEATS_DRAWN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
pub static BEAT_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn draw_from(g: &mut Board, beats: &[Beat], local: f64, first_p0: f64) {
    g.ground();
    draw_slice(g, beats, local, first_p0);
}

/// The beats alone, without the ground: the same loop `draw_from` runs after it lays the board down.
/// `draw_slice` is what the frame loop calls when the finished beats come from a cached board.
pub fn draw_slice(g: &mut Board, beats: &[Beat], local: f64, first_p0: f64) {
    for b in beats {
        if local < b.start { continue; }
        let _tb = std::time::Instant::now();
        let mut p = if local >= b.end { 1.0 } else { at(local, b.start, b.end) };
        if b.start == 0.0 && first_p0 > 0.0 { p = first_p0 + (1.0 - first_p0) * p; }
        match &b.scene {
            Scene::HoldPunchline { lines, cap, y, color, last, seed } => {
                let l: Vec<&str> = lines.iter().map(|s| s.as_str()).collect();
                hold_punchline(g, p, &l, *cap, *y, color, last, *seed)
            }
            Scene::Label { text, at, cap, align, color, seed } => label(g, p, text, *at, *cap, align, color, *seed),
            Scene::Subject { kind, b, value, range, unit, notes, seed } => subject(g, p, kind, *b, *value, *range, unit, notes, *seed),
            Scene::Counter { value, target, decimals, at, cap, label, note, unit, label_cap, note_cap } =>
                counter(g, p, *value, *target, *decimals, *at, *cap, label.as_deref(), note.as_deref(), unit, *label_cap, *note_cap),
            Scene::BeforeAfter { y, ltitle, lvalue, rtitle, rvalue, vs } =>
                before_after(g, p, *y, ltitle, lvalue, rtitle, rvalue, vs.as_deref()),
            Scene::DrawAnnotate { b, color, notes, seed } => draw_then_annotate(g, p, *b, color, notes, *seed),
            Scene::Wipe => wipe(g, p),
            Scene::Hand { b, seed } => g.chalk(0.2, |g, dust| hand(g, dust, *b, clamp01(p / 0.8), *seed)),
            Scene::Arrow { from, to, color, draw_s, beat_s, freeze, resume, label, label_at, label_cap, shaft_w, seed, head_len } =>
                arrow(g, p, *from, *to, color, *draw_s, *beat_s, *freeze, *resume, label.as_deref(), *label_at, *label_cap, *shaft_w, *seed, *head_len),
            Scene::Bars { bars: list, max, x, w, h, gap, y, cap, num_cap, unit, vs } =>
                bars(g, p, list, *max, *x, *w, *h, *gap, *y, *cap, *num_cap, unit, vs.as_deref()),
        }
        BEATS_DRAWN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        BEAT_NS.fetch_add(_tb.elapsed().as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);
    }
}

/// The engine's countProof plan: 24 fps, 108 frames, the SKIN counter that falls 33.0 to 31.0.
pub fn count_proof() -> Vec<Beat> {
    vec![
        Beat { start: 0.0, end: 36.0, scene: Scene::Counter { value: 33.0, target: 33.0, decimals: 1, at: [540.0, 960.0], cap: 130.0,
            label: Some("SKIN".into()), note: None, unit: String::new(), label_cap: 34.0, note_cap: 30.0 } },
        Beat { start: 36.0, end: 108.0, scene: Scene::Counter { value: 33.0, target: 31.0, decimals: 1, at: [540.0, 960.0], cap: 130.0,
            label: Some("SKIN".into()), note: Some("STEEL LOWERS IT".into()), unit: String::new(), label_cap: 34.0, note_cap: 30.0 } },
    ]
}

/// The engine's barsProof plan: 24 fps, 168 frames, two bar pairs on one board.
pub fn bars_proof() -> Vec<Beat> {
    let bar = |l: &str, v: f64| Bar { label: l.into(), value: v };
    vec![
        Beat { start: 0.0, end: 84.0, scene: Scene::Bars { bars: vec![bar("COPPER", 401.0), bar("AIR", 0.025)], max: 401.0,
            x: 110.0, w: 860.0, h: 90.0, gap: 60.0, y: 200.0, cap: 34.0, num_cap: 40.0, unit: String::new(), vs: Some("16,000 TIMES".into()) } },
        Beat { start: 84.0, end: 168.0, scene: Scene::Bars { bars: vec![bar("STEEL", 50.0), bar("WOOD", 0.12)], max: 50.0,
            x: 110.0, w: 860.0, h: 90.0, gap: 60.0, y: 800.0, cap: 34.0, num_cap: 40.0, unit: String::new(), vs: Some("400 TIMES".into()) } },
    ]
}

/// The engine's own probe plans for the three remaining scenes, from `bin/board_probe.rs`: one beat,
/// 60 frames each, so the port can render the same frames and be compared pixel for pixel.
pub fn probe_scene(which: &str) -> Vec<Beat> {
    match which {
        "blocks" => vec![
            Beat { start: 0.0, end: 45.0, scene: Scene::Subject { kind: "metalBlock".into(), b: [120.0, 600.0, 320.0, 300.0],
                value: f64::NAN, range: [0.0, 10.0], unit: String::new(),
                notes: vec![Note { text: "METAL".into(), at: [280.0, 985.0], cap: 48.0 }], seed: 101 } },
            Beat { start: 45.0, end: 90.0, scene: Scene::Subject { kind: "woodBlock".into(), b: [640.0, 600.0, 320.0, 300.0],
                value: f64::NAN, range: [0.0, 10.0], unit: String::new(),
                notes: vec![Note { text: "WOOD".into(), at: [800.0, 985.0], cap: 48.0 }], seed: 101 } } ],
        "beforeAfter" => vec![Beat { start: 0.0, end: 60.0, scene: Scene::BeforeAfter {
            y: H * 0.34, ltitle: "BEFORE".into(), lvalue: "COLD".into(), rtitle: "AFTER".into(), rvalue: "WARM".into(), vs: None } }],
        "drawThenAnnotate" => vec![Beat { start: 0.0, end: 60.0, scene: Scene::DrawAnnotate {
            b: [140.0, 700.0, 800.0, 420.0], color: CHALK.into(),
            notes: vec![Note { text: "NOTE".into(), at: [540.0, 1250.0], cap: 44.0 }], seed: 61 } }],
        // the reference's params: a thermometer drawn 0-30, then the erase 30-60, so the front has to
        // cut through a drawing. A wipe over an empty board proves nothing.
        "erase" => vec![
            Beat { start: 0.0, end: 30.0, scene: Scene::Subject { kind: "thermometer".into(), b: [140.0, 380.0, 300.0, 440.0],
                value: 4.0, range: [0.0, 10.0], unit: "\u{b0}C".into(), notes: Vec::new(), seed: 101 } },
            Beat { start: 30.0, end: 60.0, scene: Scene::Wipe } ],
        other => panic!("probe scene {other} is not ported"),
    }
}


/// The full feelsCold board plan, anchors and all, so the film's own board pass can be rendered here
/// frame for frame: 375 frames at 30 fps, the same plan the engine's verified board render used.
pub fn feels_cold_plan() -> Vec<Beat> {
    let hand_box = [340.4, 870.0, 300.0, 280.0];
    let metal_box = [140.0, 380.0, 300.0, 440.0];
    let air_box = [594.5, 380.0, 300.0, 440.0];
    let a_from = hand_anchor(hand_box, "fingertip:index").unwrap();
    let b_from = hand_anchor(hand_box, "fingertip:middle").unwrap();
    let tm = thermometer_parts(metal_box, 4.0, [0.0, 10.0], "\u{b0}C");
    let ta = thermometer_parts(air_box, 4.0, [0.0, 10.0], "\u{b0}C");
    let a_to = [tm.cx, tm.bulb[1] + tm.bulb_r];
    let b_to = [ta.cx, ta.bulb[1] + ta.bulb_r];
    let mut v = feels_cold_title();
    v.push(Beat { start: 192.0, end: 222.0, scene: Scene::Hand { b: hand_box, seed: 101 } });
    v.push(Beat { start: 222.0, end: 270.0, scene: Scene::Arrow {
        from: a_from, to: a_to, color: PINK.into(), draw_s: Some(0.8), beat_s: 1.6, freeze: None, resume: None,
        label: None, label_at: None, label_cap: 46.0, shaft_w: 3.4, seed: 21, head_len: 30.0 } });
    v.push(Beat { start: 222.0, end: 270.0, scene: Scene::Arrow {
        from: b_from, to: b_to, color: PINK.into(), draw_s: Some(1.6), beat_s: 1.6, freeze: Some(0.5), resume: Some(0.75),
        label: None, label_at: None, label_cap: 46.0, shaft_w: 3.4, seed: 21, head_len: 30.0 } });
    v.push(Beat { start: 270.0, end: 375.0, scene: Scene::HoldPunchline {
        lines: vec!["COLD IS A RATE,".into(), "NOT A NUMBER.".into()],
        cap: 48.0, y: 1295.0, color: CHALK.into(), last: YEL.into(), seed: 91 } });
    v
}

/// The feelsCold board plan's opening beat, exactly as the engine's plan JSON has it: the reference
/// for it is frames 0..48 of feelsCold.board.verified-2026-12-08.mp4.
pub fn feels_cold_title() -> Vec<Beat> {
    vec![
        Beat { start: 0.0, end: 48.0, scene: Scene::HoldPunchline {
            lines: vec!["TWO THERMOMETERS.".into(), "ONE NUMBER.".into()],
            cap: 44.0, y: 180.0, color: CHALK.into(), last: YEL.into(), seed: 91 } },
        Beat { start: 48.0, end: 102.0, scene: Scene::Subject {
            kind: "thermometer".into(), b: [140.0, 380.0, 300.0, 440.0], value: 4.0, range: [0.0, 10.0],
            unit: "°C".into(), notes: vec![Note { text: "METAL".into(), at: [290.0, 300.0], cap: 48.0 }], seed: 101 } },
        Beat { start: 102.0, end: 156.0, scene: Scene::Subject {
            kind: "thermometer".into(), b: [594.5, 380.0, 300.0, 440.0], value: 4.0, range: [0.0, 10.0],
            unit: "°C".into(), notes: vec![Note { text: "AIR".into(), at: [744.5, 300.0], cap: 48.0 }], seed: 101 } },
        Beat { start: 156.0, end: 192.0, scene: Scene::Label {
            text: "SAME NUMBER".into(), at: [540.0, 1195.0], cap: 46.0,
            align: "center".into(), color: YEL.into(), seed: 41 } },
    ]
}

// ---------------------------------------------------------------- the camera
// The board is a flat drawing, so a shot's camera move is applied as a FRAME transform: the board is
// drawn exactly as it always was, then every output pixel is traced back through the shot's camera
// onto the plane the board lies on and read out of the drawing. That is the same camera the 3d
// family uses (main.rs's film path: height above the look point, the lens pair lerped as FOV, the
// shot's own distance and roll, smoothstep over the shot), so a preset means the same thing in both
// families instead of a second vocabulary invented for the board.
//
// On a flat drawing a dolly and a zoom are the same operation - there is no depth to tell them
// apart - which is why one frame transform covers all five presets.

#[derive(Clone, Copy)]
pub struct Cam {
    pos: glam::Vec3,
    look: glam::Vec3,
    fov: f32,
    roll: f32,
}

fn fov_from_lens(mm: f32) -> f32 { 2.0 * (12.0f32 / mm).atan() * 180.0 / std::f32::consts::PI }
fn smooth(p: f32) -> f32 { p * p * (3.0 - 2.0 * p) }

/// The camera a shot has at progress `p`, built the way the 3d film path builds it.
/// How far the reference framing is pulled back. The board is laid out to its edges, so a camera that
/// starts at the drawn frame can only zoom OUT before it crops; pulling the opening framing back by
/// this factor gives every shot room to move inside the frame. It is the one place the camera changes
/// what a static frame looks like, and it does so deliberately: the drawing is untouched.
const CAM_PULLBACK: f32 = 1.0;
/// how much of the authored move the board can carry without cropping its own text
const CAM_GAIN: f32 = 0.45;

pub fn shot_cam(sh: &crate::FilmShot, p: f32) -> Cam {
    // The authored moves are sized for a 3d set with depth; on a flat board whose text sits at the
    // edges a full-amplitude push crops a line, and the clamp then walks the move back to almost
    // nothing - a camera that technically moves and visually does not. So the amplitude is scaled
    // once, here, to what a board can carry: every shot still moves, and the clamp rarely has to
    // bind. This is a camera change, not a layout change; the drawing is untouched.
    let q = smooth(p.clamp(0.0, 1.0)) * CAM_GAIN;
    let (h0, h1) = sh.height.unwrap_or((1.15, 0.85));
    let height = h0 + (h1 - h0) * q;
    let fov = fov_from_lens(sh.lens_a) + (fov_from_lens(sh.lens_b) - fov_from_lens(sh.lens_a)) * q;
    let dist = sh.dist + (sh.dist_b - sh.dist) * q;
    Cam { pos: glam::Vec3::new(0.0, sh.look_y + height, dist / CAM_PULLBACK), look: glam::Vec3::new(0.0, sh.look_y, 0.0), fov, roll: sh.roll }
}

/// world->camera rotation for a camera, the same basis `Mat4::look_at_rh` builds
fn cam_basis(c: &Cam) -> glam::Mat3 {
    let f = (c.look - c.pos).normalize();
    let s = f.cross(glam::Vec3::Y).normalize();
    let u = s.cross(f);
    // roll about the view axis: the 3d path multiplies the view by rot_z(-roll)
    let (sn, cs) = (-c.roll).sin_cos();
    let (s2, u2) = (s * cs + u * sn, u * cs - s * sn);
    glam::Mat3::from_cols(s2, u2, -f)
}

/// The content box the camera must keep inside the frame, in the board's logical coordinates. The
/// board is laid out for a static frame with content near the edges, so this is what stops a push-in
/// from cropping a line of text: the camera is walked back toward its opening framing until this box
/// fits, and only then is the frame drawn.
pub const CONTENT_BOX: [f64; 4] = [50.0, 40.0, 1030.0, 1420.0];

pub fn cam_lerp(a: &Cam, b: &Cam, t: f32) -> Cam {
    let l = |x: f32, y: f32| x + (y - x) * t;
    Cam { pos: a.pos + (b.pos - a.pos) * t, look: a.look + (b.look - a.look) * t, fov: l(a.fov, b.fov), roll: l(a.roll, b.roll) }
}

/// Where a camera sees a world point on the plane, in pixels.
fn project(c: &Cam, world: glam::Vec3, w: usize, h: usize) -> Option<(f32, f32)> {
    let aspect = w as f32 / h as f32;
    let tan = (c.fov.to_radians() * 0.5).tan();
    let v = cam_basis(c).transpose() * (world - c.pos);
    if v.z >= -1e-6 { return None; }
    let sx = (v.x / -v.z) / (tan * aspect) * 0.5 + 0.5;
    let sy = 0.5 - (v.y / -v.z) / tan * 0.5;
    Some((sx * w as f32, sy * h as f32))
}

/// The world point a camera's ray through a pixel hits on the plane z = 0.
fn unproject(c: &Cam, px: f32, py: f32, w: usize, h: usize) -> Option<glam::Vec3> {
    let aspect = w as f32 / h as f32;
    let tan = (c.fov.to_radians() * 0.5).tan();
    let ndc_x = 2.0 * px / w as f32 - 1.0;
    let ndc_y = 1.0 - 2.0 * py / h as f32;
    let dir = cam_basis(c) * glam::Vec3::new(ndc_x * tan * aspect, ndc_y * tan, -1.0);
    if dir.z.abs() < 1e-6 { return None; }
    let t = -c.pos.z / dir.z;
    if t <= 0.0 { return None; }
    Some(c.pos + dir * t)
}

/// Does the content box still sit inside the frame under this camera?
pub fn content_inside(c: &Cam, refc: &Cam, w: usize, h: usize, margin: f32) -> bool {
    let s = w as f32 / 1080.0;
    for (lx, ly) in [(CONTENT_BOX[0], CONTENT_BOX[1]), (CONTENT_BOX[2], CONTENT_BOX[1]),
                     (CONTENT_BOX[0], CONTENT_BOX[3]), (CONTENT_BOX[2], CONTENT_BOX[3])] {
        let Some(world) = unproject(refc, (lx as f32) * s, (ly as f32) * s, w, h) else { return false };
        let Some((px, py)) = project(c, world, w, h) else { return false };
        if px < margin || py < margin || px > w as f32 - margin || py > h as f32 - margin { return false; }
    }
    true
}

/// Resample `src` through the shot's camera: for each output pixel, trace the ray the current camera
/// would send through it, hit the plane z = 0, and read where the reference camera saw that point.
/// The reference is the same shot at p = 0, so a shot starts on exactly the picture the board pass
/// draws today and moves away from it.
pub fn camera_frame(src: &Canvas, sw: usize, sh: usize, w: usize, h: usize, cur: &Cam, refc: &Cam) -> Canvas {
    let mut dst = Canvas::new(w, h);
    let aspect = w as f32 / h as f32;
    let tan_cur = (cur.fov.to_radians() * 0.5).tan();
    let tan_ref = (refc.fov.to_radians() * 0.5).tan();
    let (rc, rr) = (cam_basis(cur), cam_basis(refc));
    let spx = src.pixels(); // the source is read-only here and `dst` is a different canvas: no copy needed
    let out = dst.pixels_mut();
    for y in 0..h {
        let ndc_y = 1.0 - 2.0 * (y as f32 + 0.5) / h as f32;
        for x in 0..w {
            let ndc_x = 2.0 * (x as f32 + 0.5) / w as f32 - 1.0;
            // the ray in the current camera's own frame, rotated into the world
            let dc = glam::Vec3::new(ndc_x * tan_cur * aspect, ndc_y * tan_cur, -1.0);
            let dir = rc * dc;
            if dir.z.abs() < 1e-6 { continue; }
            let t = -cur.pos.z / dir.z;
            if t <= 0.0 { continue; }
            let world = cur.pos + dir * t;
            // where the reference camera sees it
            let v = rr.transpose() * (world - refc.pos);
            if v.z >= -1e-6 { continue; }
            let sx = (v.x / -v.z) / (tan_ref * aspect) * 0.5 + 0.5;
            let sy = 0.5 - (v.y / -v.z) / tan_ref * 0.5;
            // the sample is CLAMPED to the drawing rather than dropped: a camera that reaches past
            // the edge of the board extends the ground instead of showing a white margin, which is
            // what a real board shot does when the lens is wider than the set
            let (fx, fy) = (
                (sx.clamp(0.0, 1.0)) * sw as f32 - 0.5,
                (sy.clamp(0.0, 1.0)) * sh as f32 - 0.5,
            );
            let (ix, iy) = (fx.floor(), fy.floor());
            let (tx, ty) = (fx - ix, fy - iy);
            let (ix, iy) = (ix.max(0.0) as usize, iy.max(0.0) as usize);
            let (x0, y0) = (ix.min(sw - 1), iy.min(sh - 1));
            let (x1, y1) = ((ix + 1).min(sw - 1), (iy + 1).min(sh - 1));
            let at = |px: usize, py: usize, c: usize| spx[(py * sw + px) * 4 + c];
            let o = (y * w + x) * 4;
            for c in 0..4 {
                let a = at(x0, y0, c) as f32 * (1.0 - tx) + at(x1, y0, c) as f32 * tx;
                let b = at(x0, y1, c) as f32 * (1.0 - tx) + at(x1, y1, c) as f32 * tx;
                out[o + c] = a * (1.0 - ty) + b * ty;
            }
        }
    }
    dst
}

/// The board's beat templates, by name. A film names one with a `plan <name>` line; the shots then
/// supply the timing and the caption text. A new film on an existing template needs no Rust at all.
pub fn plan_named(name: &str) -> Vec<Beat> {
    match name {
        "feelscold" | "" => feels_cold_plan(),
        other => panic!("no board plan {other:?} (have: feelscold)"),
    }
}

/// The `beats <name>` line of a film script, if it has one. (`plan` is already the loader's keyword
/// for a plan file, so the board template is named with `beats`.)
fn plan_name_of(args: &[String]) -> String {
    let Some(path) = args.iter().position(|a| a == "--script").and_then(|k| args.get(k + 1)) else { return String::new() };
    let Ok(text) = std::fs::read_to_string(path) else { return String::new() };
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("beats ") { return rest.trim().to_string(); }
    }
    String::new()
}

/// Apply a film's shots to a beat template: each shot sets its beat's timing, and its caption text
/// replaces the template's words. This is what stops the pass being welded to one film - the drawing
/// comes from the named template, the words and the timing come from the file.
pub fn beats_from_shots(mut beats: Vec<Beat>, shots: &[crate::FilmShot]) -> Vec<Beat> {
    // A shot pairs with a beat by nearest start, not by index: a template can carry more beats than
    // the film has shots (the two arrow beats share one), and index pairing silently shifts every
    // caption after the first gap. Only the TEXT beats take a caption; the drawing beats keep the
    // template's timing so the two arrows still run inside their own span.
    if shots.is_empty() { return beats; }
    for b in beats.iter_mut() {
        let is_text = matches!(b.scene, Scene::HoldPunchline { .. } | Scene::Label { .. });
        if !is_text { continue; }
        let sh = shots.iter().min_by_key(|s| (s.start as f64 - b.start).abs() as usize).unwrap();
        if sh.caption.is_empty() { continue; }
        b.start = sh.start as f64;
        b.end = sh.end as f64;
        // a caption with " | " in it is two lines, which is how a punchline beat carries a pair
        let lines: Vec<String> = sh.caption.split(" | ").map(|s| s.trim().to_string()).collect();
        match &mut b.scene {
            Scene::HoldPunchline { lines: bl, .. } => *bl = lines,
            Scene::Label { text, .. } => *text = lines.join(" "),
            _ => {}
        }
    }
    beats
}

/// Fit a portrait drawing into a frame of another shape: the drawing centred at its own aspect, the
/// rest filled with the frame's own ground - scaled to cover, blurred, gained down and desaturated, so
/// the sides read as a soft continuation rather than a black bar. Same recipe the hand-made horizontal
/// master used: boxblur 48, gain 0.48, saturation 0.85.
fn fit_to_frame(src: &Canvas, bw: usize, bh: usize, w: usize, h: usize) -> Canvas {
    let spx = src.pixels().to_vec();
    let mut out = Canvas::new(w, h);
    // background: cover-crop the drawing to the frame, then blur and gain it
    {
        let dst = out.pixels_mut();
        let scale = (w as f32 / bw as f32).max(h as f32 / bh as f32);
        let (sw, sh) = (bw as f32 * scale, bh as f32 * scale);
        let (ox, oy) = ((sw - w as f32) * 0.5, (sh - h as f32) * 0.5);
        for y in 0..h {
            for x in 0..w {
                let sx = ((x as f32 + ox) / scale).clamp(0.0, bw as f32 - 1.0) as usize;
                let sy = ((y as f32 + oy) / scale).clamp(0.0, bh as f32 - 1.0) as usize;
                let i = (sy * bw + sx) * 4;
                let o = (y * w + x) * 4;
                for ch in 0..4 { dst[o + ch] = spx[i + ch]; }
            }
        }
    }
    crate::texpass::soften(out.pixels_mut(), w, h, 48.0);
    for p in out.pixels_mut().chunks_mut(4) {
        let a = p[3];
        if a <= 0.0 { continue; }
        let l = 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
        for ch in 0..3 {
            let c = l + (p[ch] - l) * 0.85;          // saturation 0.85
            p[ch] = c * 0.30;                        // multiplicative gain, no clipping at the bottom
        }
        p[3] = a;
    }
    // the drawing itself, centred, untouched
    {
        let (ox, oy) = ((w - bw) / 2, (h - bh) / 2);
        let dst = out.pixels_mut();
        for y in 0..bh {
            for x in 0..bw {
                let i = (y * bw + x) * 4;
                let o = ((y + oy) * w + (x + ox)) * 4;
                for ch in 0..4 { dst[o + ch] = spx[i + ch]; }
            }
        }
    }
    out
}

/// Render a span of the feelsCold board plan: the film's board pass, one command, no env vars.
pub fn run_film(args: &[String], w0: usize, h0: usize, start: usize, end: usize, film: &[crate::FilmShot]) {
    // `--size WxH` makes the film's size a parameter. The board's layout is portrait, so a frame with
    // a different aspect fits the drawing to its height, centres it, and fills the sides with the
    // frame's own blurred, darkened ground - the fill recipe the hand-made composite used, done here
    // so a 1920x1080 render is a real render rather than a post-process.
    let (w, h) = args.iter().position(|a| a == "--size")
        .and_then(|k| args.get(k + 1))
        .and_then(|v| v.split_once('x'))
        .map(|(a, b)| (a.parse::<usize>().unwrap_or(w0), b.parse::<usize>().unwrap_or(h0)))
        .unwrap_or((w0, h0));
    let scale = (w as f64 / 1080.0).min(h as f64 / 1920.0);
    let (bw, bh) = (((1080.0 * scale).round() as usize).max(2), ((1920.0 * scale).round() as usize).max(2));
    let fitted = bw != w || bh != h;
    let out = args.first().cloned().unwrap_or_else(|| "board.png".to_string());
    // the drawing comes from the plan the file names; the words and timing come from its shots
    let beats = beats_from_shots(plan_named(&plan_name_of(args)), film);
    let stem = out.strip_suffix(".png").unwrap_or(&out).to_string();
    // --start / --frames let the pass be run in chunks: a full 375-frame board film takes about
    // seven minutes, and a single command that long does not fit in one shell call here
    let s0 = args.iter().position(|a| a == "--start").and_then(|k| args.get(k + 1)).and_then(|v| v.parse::<usize>().ok()).unwrap_or(start);
    let n = args.iter().position(|a| a == "--frames").and_then(|k| args.get(k + 1)).and_then(|v| v.parse::<usize>().ok()).unwrap_or(end.saturating_sub(s0));
    let start = s0.min(end);
    let end = (start + n).min(end);
    let mut rgb = vec![255u8; w * h * 3];
    let mut frames: Vec<String> = Vec::new();
    let mut gate = crate::frame_gate::Gate::new("board");
    let t0 = std::time::Instant::now();
    let (ow, oh) = (bw, bh);
    let report = std::env::var_os("CUTE3D_CAMREPORT").is_some();
    let nocam = std::env::var_os("CUTE3D_NOCAM").is_some(); // scratch diagnostic only
    let mut prev_lo = 1.0f32;
    let mut started = false;
    // scratch-only profiling counters: timers, no drawing change
    let (mut t_draw, mut t_search, mut t_res, mut t_png) = (0f64, 0f64, 0f64, 0f64);
    let mut n_done = 0usize;
    // one cached board per boil phase: the boil cycles through four, so a phase that comes back
    // sixteen frames later finds its own board still there
    let mut beat_cache: Vec<Option<(usize, Vec<f32>)>> = (0..4).map(|_| None).collect();
    let mut n_cache_hits = 0usize;
    for f in start..end {
        if report {
            // the clamp is solved without drawing anything, so the whole film's amplitude series can
            // be read in milliseconds: a shot clamped to a fraction of its authored move is a failed
            // shot even when every frame passes the edge check
            if let Some(sh) = film.iter().find(|x| f >= x.start && f < x.end) {
                let span = (sh.end - sh.start).max(1) as f32;
                let p = (f.saturating_sub(sh.start)) as f32 / span;
                let want = shot_cam(sh, p);
                let refc = shot_cam(sh, 0.0);
                let (mut lo, mut hi) = (0.0f32, 1.0f32);
                for _ in 0..14 {
                    let mid = 0.5 * (lo + hi);
                    if content_inside(&cam_lerp(&refc, &want, mid), &refc, w, h, 6.0) { lo = mid } else { hi = mid }
                }
                println!("CAM {f} {} {lo:.4}", sh.start);
            }
            continue;
        }
        let _t_draw = std::time::Instant::now();
        // A completed beat is final: its progress is 1.0 and its drawing no longer moves. The only
        // thing that does move is the hand's boil, `(frame / 4)` in pen(), so the drawing repeats
        // exactly for four frames at a time. Cache the finished board on (boil group, beats drawn)
        // and reuse it inside a group instead of re-rasterising every beat on every frame.
        let local = f as f64;
        let drawn = beats.iter().filter(|b| local >= b.start).count();
        let done = beats.iter().filter(|b| local >= b.end).count();
        let boil = (f / 4) % 4;
        let slot = (boil as usize) % 4;
        let mut c = match &beat_cache[slot] {
            Some((cd, px)) if *cd == done => {
                n_cache_hits += 1;
                let mut cv = Canvas::new(ow, oh);
                cv.pixels_mut().copy_from_slice(px);
                cv
            }
            _ => {
                // rebuild the finished part of the board: the ground, then every beat that has
                // finished, all at their final progress
                let mut cv = Canvas::new(ow, oh);
                {
                    let mut b = Board::new(&mut cv, f as u32);
                    b.ground();
                    draw_slice(&mut b, &beats[..done.min(beats.len())], local, 0.7);
                }
                beat_cache[slot] = Some((done, cv.pixels().to_vec()));
                cv
            }
        };
        // the beat still being drawn goes on top, exactly as it did before
        {
            let mut b = Board::new(&mut c, f as u32);
            draw_slice(&mut b, &beats[done.min(beats.len())..], local, 0.7);
        }
        t_draw += _t_draw.elapsed().as_secs_f64() * 1000.0;
        // the shot's camera, applied to the finished frame
        if let Some(sh) = film.iter().find(|x| f >= x.start && f < x.end) {
            let span = (sh.end - sh.start).max(1) as f32;
            let p = (f.saturating_sub(sh.start)) as f32 / span;
            let want = shot_cam(sh, p);
            let refc = shot_cam(sh, 0.0);
            // Walk the move back toward the shot's opening framing until the content box is inside
            // the frame with a margin. No text may touch or cross the edge at any frame of any shot,
            // and a push-in on a board laid out to the edges will crop one - so the amplitude gives
            // way, not the layout.
            let _t_search = std::time::Instant::now();
            let (mut lo, mut hi) = (0.0f32, 1.0f32);
            for _ in 0..14 {
                let mid = 0.5 * (lo + hi);
                if content_inside(&cam_lerp(&refc, &want, mid), &refc, bw, bh, 12.0) { lo = mid } else { hi = mid }
            }
            t_search += _t_search.elapsed().as_secs_f64() * 1000.0;
            // A per-frame solve can step the amplitude between frames and stutter the move, so the
            // amplitude is rate-limited across the shot: it may rise at once but only fall by a small
            // step, and the 12 px margin leaves room for that lag.
            // the rate limit carries across frames within a run, but it must START from the solved
            // value: seeding it at 1.0 let the first frame of every CHUNK run at nearly full
            // amplitude, which is how a chunked render put the title through the top edge
            // A run that starts mid-shot would otherwise seed the rate limit from its own first
            // frame and sit at a different amplitude from a run that reached the same frame through
            // the film - which is why a chunked render used to write different bytes at a chunk's
            // start. Replay the shot's ramp from its first frame (the solve is a few microseconds,
            // so a shot's worth of replay costs nothing) and seed prev_lo from where it lands.
            if !started {
                let mut pl = {
                    let w0 = shot_cam(sh, 0.0);
                    let (mut a, mut b2) = (0.0f32, 1.0f32);
                    for _ in 0..14 {
                        let mid = 0.5 * (a + b2);
                        if content_inside(&cam_lerp(&refc, &w0, mid), &refc, bw, bh, 12.0) { a = mid } else { b2 = mid }
                    }
                    a
                };
                for ff in (sh.start + 1)..f {
                    let pp = (ff - sh.start) as f32 / span;
                    let wf = shot_cam(sh, pp);
                    let mut l = 0.0f32;
                    let mut h = 1.0f32;
                    for _ in 0..14 {
                        let mid = 0.5 * (l + h);
                        if content_inside(&cam_lerp(&refc, &wf, mid), &refc, bw, bh, 12.0) { l = mid } else { h = mid }
                    }
                    pl = if l < pl { (pl - 0.03).max(l) } else { l };
                }
                prev_lo = pl;
                started = true;
            }
            if f == sh.start { prev_lo = lo; }
            let lo = if lo < prev_lo { (prev_lo - 0.03).max(lo) } else { lo };
            prev_lo = lo;
            if std::env::var_os("CUTE3D_LODBG").is_some() { eprintln!("LO {f} {lo:.9}"); }
            let cur = cam_lerp(&refc, &want, lo);
            let _t_res = std::time::Instant::now();
            if !nocam { c = camera_frame(&c, ow, oh, bw, bh, &cur, &refc); }
            t_res += _t_res.elapsed().as_secs_f64() * 1000.0;
        }
        if fitted { c = fit_to_frame(&c, bw, bh, w, h); }
        for v in rgb.iter_mut() { *v = 255; }
        c.compose_into(&mut rgb);
        // the frame rules live in one place now, so every pass is held to them: text may not touch
        // or cross the edge of the picture, and frame 0 must carry ink. On a letterboxed frame the
        // panel edge counts as the picture's edge.
        let panel = if fitted { Some(((w - bw) / 2, (h - bh) / 2, bw, bh)) } else { None };
        gate.check(&rgb, w, h, f, panel);
        let path = format!("{stem}_{f:04}.png");
        let _t_png = std::time::Instant::now();
        crate::write_png(&path, &rgb, w as u32, h as u32).expect("write board frame");
        t_png += _t_png.elapsed().as_secs_f64() * 1000.0;
        n_done += 1;
        frames.push(path);
    }
    // The engine produces the film, not a person with a command line: --mp4 <path> encodes the frames
    // it just wrote, at the size and fps the caller named, and fails loudly if ffmpeg is missing or
    // the encode fails. --fps defaults to the film's own `fps` line, 30 when there is none.
    if let Some(k) = args.iter().position(|a| a == "--mp4") {
        let Some(mp4) = args.get(k + 1) else { panic!("--mp4 needs a path") };
        let fps: u32 = args.iter().position(|a| a == "--fps")
            .and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or(30);
        // ffmpeg's image sequence needs a contiguous run starting at the chunk's first frame
        let first = start;
        let pattern = format!("{stem}_%04d.png");
        let n = frames.len();
        let status = std::process::Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-framerate", &fps.to_string(), "-start_number", &first.to_string(),
                   "-i", &pattern, "-frames:v", &n.to_string(),
                   "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "18", "-preset", "medium",
                   "-movflags", "+faststart", mp4])
            .status()
            .unwrap_or_else(|e| panic!("ffmpeg not runnable for --mp4: {e}"));
        if !status.success() { panic!("ffmpeg failed encoding {mp4} (exit {:?})", status.code()); }
        println!("MP4 {mp4} {n} frames at {fps} fps, {}x{}", w, h);
        // AUDIO: the film's `sound <frame> <path> [level]` cues, placed by frame. Silent when a film
        // has none, which is the honest default - no invented track. Each cue is delayed to its frame
        // and mixed flat (no normalisation, so a level of 1.0 means 1.0), then muxed with the picture.
        let mut cues: Vec<(usize, String, f32)> = Vec::new();
        for sh in film.iter() { for c in sh.sounds.iter() { cues.push((c.frame, c.path.clone(), c.level)); } }
        if !cues.is_empty() {
            let mut cmd = std::process::Command::new("ffmpeg");
            cmd.args(["-y", "-loglevel", "error", "-i", mp4]);
            for (_, path, _) in cues.iter() { cmd.arg("-i").arg(path); }
            let mut filt = String::new();
            for (i, (fr, _, lvl)) in cues.iter().enumerate() {
                let ms = (*fr as f64 * 1000.0 / fps as f64).round() as u64;
                filt.push_str(&format!("[{}:a]adelay={ms}|{ms},volume={lvl}[a{i}];", i + 1));
            }
            for i in 0..cues.len() { filt.push_str(&format!("[a{i}]")); }
            filt.push_str(&format!("amix=inputs={}:normalize=0[a]", cues.len()));
            let muxed = format!("{mp4}.mux.mp4");
            let out = cmd.args(["-filter_complex", &filt, "-map", "0:v", "-map", "[a]",
                               "-c:v", "copy", "-c:a", "aac", "-b:a", "192k", "-shortest", &muxed])
                .output().unwrap_or_else(|e| panic!("ffmpeg not runnable for audio: {e}"));
            if !out.status.success() {
                panic!("ffmpeg failed muxing audio into {mp4}: {}", String::from_utf8_lossy(&out.stderr));
            }
            std::fs::rename(&muxed, mp4).unwrap_or_else(|e| panic!("cannot replace {mp4}: {e}"));
            println!("MP4 {mp4} with {} audio cue(s)", cues.len());
        }
    }
    println!("BOARD {} frames {}..{} in {:.1} ms", end - start, start, end, t0.elapsed().as_secs_f64() * 1000.0);
    if n_done > 0 {
        let n = n_done as f64;
        eprintln!("SPLIT {} frames: draw {:.1} search {:.1} resample {:.1} png {:.1} ms/frame (unaccounted {:.1})",
            n_done, t_draw / n, t_search / n, t_res / n, t_png / n,
            t0.elapsed().as_secs_f64() * 1000.0 / n - (t_draw + t_search + t_res + t_png) / n);
        let bd = BEATS_DRAWN.load(std::sync::atomic::Ordering::Relaxed);
        let bn = BEAT_NS.load(std::sync::atomic::Ordering::Relaxed) as f64 / 1e6;
        {
            let g = |t: &std::sync::atomic::AtomicU64, n: &std::sync::atomic::AtomicU64| (
                t.load(std::sync::atomic::Ordering::Relaxed) as f64 / 1e6,
                n.load(std::sync::atomic::Ordering::Relaxed) as f64 / n_done as f64,
            );
            let (tp, np) = g(&T_PEN, &N_PEN);
            let (tf, nf) = g(&T_FILL, &N_FILL);
            let (tl, nl) = g(&T_LET, &N_LET);
            let (tpa, npa) = g(&T_PAPER, &N_PAPER);
            let (tr, nr) = g(&T_RAD, &N_RAD);
            let (tg, ng) = g(&T_GROUP, &N_GROUP);
            let (tbl, nbl) = g(&T_BLUR, &N_BLUR);
            let (tt, nt) = g(&T_TOOTH, &N_TOOTH);
            let tb = T_GRP_BODY.load(std::sync::atomic::Ordering::Relaxed) as f64 / 1e6 / n;
            eprintln!("SPLIT-GROUP group {:.1} ms/frame in {:.1} calls | of which body {:.1} | blur {:.1} in {:.1} | tooth {:.1} in {:.1}",
                tg / n, ng, tb, tbl / n, nbl, tt / n, nt);
            eprintln!("SPLIT-PRIM pen {:.1} ms/frame in {:.1} calls/frame | fill {:.1} ms in {:.1} | letter {:.1} ms in {:.1} | paper {:.1} ms in {:.2} | radial {:.1} ms in {:.2}",
                tp / n, np, tf / n, nf, tl / n, nl, tpa / n, npa, tr / n, nr);
        }
        eprintln!("SPLIT-CACHE {} of {} frames reused a cached board", n_cache_hits, n_done);
        eprintln!("SPLIT-BEATS {:.2} beats/frame, {:.1} ms per beat, {:.1} ms/frame in beats",
            bd as f64 / n, if bd > 0 { bn / bd as f64 } else { 0.0 }, bn / n);
    }
    // the gates: a pass that breaks either rule fails, and says which frame and what broke
    gate.finish();
}

// ---------------------------------------------------------------- proof entry
/// `--boardprove`: render the feelsCold opening beat at the engine's own 1080x1920 so the frames can
/// be compared with feelsCold.board.verified-2026-12-08.mp4 without a resolution excuse.
pub fn run(args: &[String], w: usize, h: usize) {
    let out = args.first().cloned().unwrap_or_else(|| "board.png".to_string());
    let frames: Vec<usize> = match args.iter().position(|a| a == "--frames") {
        Some(k) => args[k + 1].split(',').filter_map(|v| v.trim().parse().ok()).collect(),
        None => vec![0, 40, 60, 100, 130, 150, 170],
    };
    let which = args.iter().position(|a| a == "--plan").and_then(|k| args.get(k + 1)).cloned().unwrap_or_default();
    // The reference stills from f200 on are frames of the FULL plan (hand, both arrows, the punch),
    // so an unset or unknown `--plan` must mean the full plan. It used to mean the opening beat only,
    // which made f200/f220/f240/f265 incomparable with the references and cost a day chasing a
    // regression in a frame the port was not drawing at all. `title` stays for the opening on purpose.
    let beats = match which.as_str() { "count" => count_proof(), "bars" => bars_proof(),
        "beforeAfter" | "drawThenAnnotate" | "erase" | "blocks" => probe_scene(&which), "title" => feels_cold_title(),
        _ => feels_cold_plan() };
    let stem = out.strip_suffix(".png").unwrap_or(&out).to_string();
    let mut rgb = vec![255u8; w * h * 3];
    for f in frames {
        let mut c = Canvas::new(w, h);
        {
            let mut b = Board::new(&mut c, f as u32);
            draw(&mut b, &beats, f as f64);
        }
        for v in rgb.iter_mut() { *v = 255; }
        c.compose_into(&mut rgb);
        let path = format!("{stem}_{f:04}.png");
        crate::write_png(&path, &rgb, w as u32, h as u32).expect("write board frame");
        println!("BOARD {path}");
    }
}

// ---- the style contract: wants(ctx) / is_pass(shots) / run_ctx(ctx) --------
pub fn wants(ctx: &crate::StyleCtx) -> bool {
    ctx.args.iter().any(|a| a == "--boardprove")
}
/// board owns the pass of a film whose shots name `scene board`.
pub fn is_pass(film: &[crate::FilmShot]) -> bool { film.iter().any(|s| s.scene == "board") }
pub fn run_ctx(ctx: &crate::StyleCtx) -> i32 {
    if ctx.shots.is_empty() {
        run(ctx.args, ctx.w, ctx.h)
    } else {
        let start = ctx.shots.iter().map(|s| s.start).min().unwrap_or(0);
        let end = ctx.shots.iter().map(|s| s.end).max().unwrap_or(0);
        run_film(ctx.args, ctx.w, ctx.h, start, end, ctx.shots)
    }
    0
}
