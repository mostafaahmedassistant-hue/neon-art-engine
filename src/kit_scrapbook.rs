// SCRAPBOOK KIT. What the archival-ephemera plate needs and core.ts does not have, ported from the
// engine's `scrapbookKit.ts` (171 lines, 0.18.0):
//   paper   torn and scissor-cut edges, fibres and uneven dye, lifted with a soft shadow.
//   type    a stroke glyph table (capitals, figures, a few signs) set as PRINTED type: slab serifs,
//           weight, slant and width are properties of a face, and a face is stroked with the canvas
//           pen (never fillText). The typewriter face.
//   burin   the copperplate line: a centreline whose width swells with tone and tapers to a point at
//           each end, breaking into the paper where the tone falls below a threshold.
//
// The glyph table below is generated from the TypeScript (harness/glyphs2rs.py) rather than retyped,
// so every stroke is the engine's own numbers.
//
// Not ported: `staged` (the rolling-base process runner) and `handWrite` (which needs Gfx's variable
// width pen). A still plate has no frame to run, and the plate does not call them. Named in STATE.
// Divergences: the canvas strokes with round caps and joins only, so a glyph face's `cap`/`join`
// (TYPEWRITER is butt/round) is not honoured; `shadowOf` blurs each shape's own silhouette instead
// of the union of the group.
use crate::canvas::{Canvas, Paint, Path};
use crate::gallery::{self, P};
use crate::texpass::Rng;

pub const KIT: &str = "scrapbook";

pub fn clamp01(v: f64) -> f64 { if v <= 0.0 { 0.0 } else if v >= 1.0 { 1.0 } else { v } }
pub fn ease(t: f64) -> f64 { let x = clamp01(t); if x >= 1.0 { 1.0 } else { x * x * (3.0 - 2.0 * x) } }
pub fn ease_out(t: f64) -> f64 { let x = clamp01(t); if x >= 1.0 { 1.0 } else { 1.0 - (1.0 - x) * (1.0 - x) * (1.0 - x) } }

fn fractal(seed: i64, x: f64, y: f64, fx: f64, fy: f64, oct: u32) -> f64 {
    let mut n = crate::texpass::Noise::new();
    n.fractal(seed, x, y, fx, fy, oct, 0.0)
}

// ---------------------------------------------------------------- paper
fn nrm_c(s: &[P]) -> Vec<P> {
    let n = s.len();
    (0..n).map(|i| {
        let a = s[(i + n - 1) % n];
        let b = s[(i + 1) % n];
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx.hypot(dy);
        let l = if l == 0.0 { 1.0 } else { l };
        [dy / l, -dx / l]
    }).collect()
}

fn ring(s: &[P]) -> f64 {
    let n = s.len();
    let mut a = 0.0;
    for i in 0..n {
        let q = s[(i + 1) % n];
        a += (q[0] - s[i][0]).hypot(q[1] - s[i][1]);
    }
    a
}

/// a torn edge: the outline resampled finely and bitten by high-frequency noise; `grow` pushes it
/// out so the white core of the sheet shows past the dyed face
pub fn tear(shape: &[P], amp: f64, seed: u32, grow: f64) -> Vec<P> {
    let mut closed = shape.to_vec();
    closed.push(shape[0]);
    let n = ((ring(shape) / 2.4).round() as usize).max(24);
    let mut s = gallery::resample(&closed, n);
    s.truncate(s.len().saturating_sub(1));
    let nr = nrm_c(&s);
    let mut r = Rng::new(seed);
    s.iter().enumerate().map(|(i, q)| {
        let d = (fractal(seed as i64, q[0], q[1], 0.08, 0.08, 3) - 0.5) * amp * 2.2 + (r.next() - 0.5) * amp * 0.7 + grow;
        [q[0] + nr[i][0] * d, q[1] + nr[i][1] * d]
    }).collect()
}

pub fn scissor(shape: &[P], seed: u32, amt: f64) -> Vec<P> {
    let mut closed = shape.to_vec();
    closed.push(shape[0]);
    let n = ((ring(shape) / 5.0).round() as usize).max(16);
    let mut s = gallery::resample(&closed, n);
    s.truncate(s.len().saturating_sub(1));
    let mut r = Rng::new(seed);
    s.iter().map(|q| [q[0] + (r.next() - 0.5) * amt, q[1] + (r.next() - 0.5) * amt]).collect()
}

/// a rectangle as four corners, centred on (cx, cy)
pub fn rect(w: f64, h: f64, cx: f64, cy: f64) -> Vec<P> {
    vec![[cx - w / 2.0, cy - h / 2.0], [cx + w / 2.0, cy - h / 2.0], [cx + w / 2.0, cy + h / 2.0], [cx - w / 2.0, cy + h / 2.0]]
}

/// uneven dye, a few fibres and the odd inclusion, clipped to the sheet
pub fn fibres(c: &mut Canvas, shape: &[P], color: &str, seed: u32, density: f64, blotch: f64) {
    let b = gallery::bounds(shape);
    let mut r = Rng::new(seed);
    let area = (b[2] - b[0]) * (b[3] - b[1]);
    c.save();
    c.clip_path(&gallery::trace(shape, true));
    for _ in 0..6 {
        let x = b[0] + r.next() * (b[2] - b[0]);
        let y = b[1] + r.next() * (b[3] - b[1]);
        let rx = 30.0 + r.next() * 110.0;
        let col = if r.next() < 0.5 { gallery::mix(color, "#ffffff", 0.25) } else { gallery::mix(color, "#6b4a22", 0.14) };
        let g = Paint::radial((x as f32, y as f32), 0.0, rx as f32, vec![gallery::rgba(&col, blotch), gallery::rgba(&col, 0.0)]);
        c.fill(&Path::rect((x - rx) as f32, (y - rx) as f32, (rx * 2.0) as f32, (rx * 2.0) as f32), &g);
    }
    let n = ((area / 1100.0) * density).round() as usize;
    for _ in 0..n {
        let x = b[0] + r.next() * (b[2] - b[0]);
        let y = b[1] + r.next() * (b[3] - b[1]);
        let a = r.next() * std::f64::consts::PI;
        let l = 2.0 + r.next() * 7.0;
        let col = if r.next() < 0.6 { gallery::mix(color, "#fffdf4", 0.5) } else { gallery::mix(color, "#3a2410", 0.28) };
        let al = 0.18 + r.next() * 0.25;
        let lw = 0.4 + r.next() * 0.5;
        let mut p = Path::new();
        p.move_to(x as f32, y as f32);
        p.quad_to(
            (x + a.cos() * l * 0.5 + (r.next() - 0.5) * 2.0) as f32,
            (y + a.sin() * l * 0.5 + (r.next() - 0.5) * 2.0) as f32,
            (x + a.cos() * l) as f32, (y + a.sin() * l) as f32,
        );
        c.stroke(&p, lw as f32, &Paint::solid(gallery::rgba(&col, al)));
    }
    c.pop_mask();
    c.restore();
}

/// a soft shadow of the shapes on whatever is under them
pub fn shadow_of(c: &mut Canvas, shapes: &[Vec<P>], off: P, blur: f32, alpha: f64) {
    for s in shapes {
        let moved: Vec<P> = s.iter().map(|q| [q[0] + off[0], q[1] + off[1]]).collect();
        c.shadow_of(&gallery::trace(&moved, true), 0.0, 0.0, blur, gallery::rgba("#3b2a14", alpha));
    }
}

// ---------------------------------------------------------------- type
#[derive(Clone, Copy)]
pub struct Glyph { pub l: &'static [&'static [P]], pub c: &'static [&'static [P]], pub w: Option<f64> }

fn glyph_lookup(ch: &str) -> Option<Glyph> {
    Some(match ch {
        "0" => Glyph { l: &[], c: &[&[[1.3, 0.1], [0.4, 1.2], [0.4, 4.8], [1.3, 5.9], [2.5, 5.9], [3.4, 4.8], [3.4, 1.2], [2.5, 0.1], [1.3, 0.1]]], w: Some(3.6) },
        "1" => Glyph { l: &[&[[0.6, 1.2], [1.8, 0.0], [1.8, 6.0]]], c: &[], w: Some(2.6) },
        "2" => Glyph { l: &[&[[0.3, 6.0], [3.7, 6.0]]], c: &[&[[0.3, 1.3], [1.1, 0.2], [2.7, 0.2], [3.5, 1.1], [3.5, 2.2], [0.3, 6.0]]], w: Some(3.7) },
        "3" => Glyph { l: &[], c: &[&[[0.4, 0.9], [1.3, 0.1], [2.8, 0.1], [3.5, 1.0], [3.5, 2.1], [2.6, 3.0], [1.7, 3.0]], &[[2.6, 3.0], [3.7, 3.8], [3.7, 5.1], [2.8, 5.9], [1.2, 5.9], [0.3, 5.1]]], w: Some(3.7) },
        "4" => Glyph { l: &[&[[2.8, 6.0], [2.8, 0.0], [0.1, 4.3], [3.9, 4.3]]], c: &[], w: Some(3.9) },
        "5" => Glyph { l: &[&[[3.5, 0.0], [0.7, 0.0], [0.4, 2.8]]], c: &[&[[0.4, 2.8], [2.5, 2.5], [3.6, 3.6], [3.6, 5.0], [2.7, 5.9], [1.0, 5.9], [0.2, 5.1]]], w: Some(3.7) },
        "6" => Glyph { l: &[], c: &[&[[3.2, 0.4], [1.5, 0.2], [0.4, 1.4], [0.3, 4.7], [1.2, 5.9], [2.6, 5.9], [3.5, 5.0], [3.5, 3.8], [2.6, 2.9], [1.2, 2.9], [0.3, 3.8]]], w: Some(3.7) },
        "7" => Glyph { l: &[&[[0.3, 0.0], [3.6, 0.0], [1.5, 6.0]]], c: &[], w: Some(3.6) },
        "8" => Glyph { l: &[], c: &[&[[1.9, 0.1], [3.0, 0.4], [3.5, 1.3], [3.3, 2.2], [1.9, 3.0], [0.5, 2.2], [0.3, 1.3], [0.8, 0.4], [1.9, 0.1]], &[[1.9, 3.0], [3.4, 3.7], [3.7, 4.6], [3.3, 5.5], [1.9, 5.9], [0.5, 5.5], [0.1, 4.6], [0.4, 3.7], [1.9, 3.0]]], w: Some(3.8) },
        "9" => Glyph { l: &[], c: &[&[[3.5, 2.5], [2.6, 3.2], [1.2, 3.2], [0.3, 2.3], [0.3, 1.1], [1.2, 0.1], [2.6, 0.1], [3.5, 1.1], [3.5, 4.6], [2.5, 5.8], [0.7, 5.8]]], w: Some(3.7) },
        "A" => Glyph { l: &[&[[0.0, 6.0], [2.0, 0.0], [4.0, 6.0]], &[[0.8, 3.9], [3.2, 3.9]]], c: &[], w: None },
        "B" => Glyph { l: &[&[[0.0, 0.0], [0.0, 6.0]]], c: &[&[[0.0, 0.0], [2.6, 0.0], [3.5, 0.8], [3.5, 2.2], [2.6, 3.0], [0.0, 3.0]], &[[2.6, 3.0], [3.8, 3.8], [3.8, 5.1], [2.8, 6.0], [0.0, 6.0]]], w: None },
        "C" => Glyph { l: &[], c: &[&[[3.8, 1.2], [2.8, 0.1], [1.3, 0.1], [0.2, 1.3], [0.2, 4.7], [1.3, 5.9], [2.8, 5.9], [3.8, 4.8]]], w: None },
        "D" => Glyph { l: &[&[[0.0, 0.0], [0.0, 6.0]]], c: &[&[[0.0, 0.0], [2.3, 0.0], [3.8, 1.5], [3.8, 4.5], [2.3, 6.0], [0.0, 6.0]]], w: None },
        "E" => Glyph { l: &[&[[3.6, 0.0], [0.0, 0.0], [0.0, 6.0], [3.7, 6.0]], &[[0.0, 3.0], [2.8, 3.0]]], c: &[], w: None },
        "F" => Glyph { l: &[&[[3.6, 0.0], [0.0, 0.0], [0.0, 6.0]], &[[0.0, 3.0], [2.8, 3.0]]], c: &[], w: None },
        "G" => Glyph { l: &[&[[3.8, 4.9], [3.8, 3.2], [2.2, 3.2]]], c: &[&[[3.8, 1.2], [2.8, 0.1], [1.3, 0.1], [0.2, 1.3], [0.2, 4.7], [1.3, 5.9], [2.8, 5.9], [3.8, 4.8]]], w: None },
        "H" => Glyph { l: &[&[[0.0, 0.0], [0.0, 6.0]], &[[4.0, 0.0], [4.0, 6.0]], &[[0.0, 3.0], [4.0, 3.0]]], c: &[], w: None },
        "I" => Glyph { l: &[&[[1.0, 0.0], [1.0, 6.0]]], c: &[], w: Some(2.0) },
        "J" => Glyph { l: &[], c: &[&[[3.4, 0.0], [3.4, 4.8], [2.4, 5.9], [1.2, 5.9], [0.2, 4.8]]], w: None },
        "K" => Glyph { l: &[&[[0.0, 0.0], [0.0, 6.0]], &[[3.8, 0.0], [0.0, 3.7]], &[[1.4, 2.5], [3.9, 6.0]]], c: &[], w: None },
        "L" => Glyph { l: &[&[[0.0, 0.0], [0.0, 6.0], [3.6, 6.0]]], c: &[], w: None },
        "M" => Glyph { l: &[&[[0.0, 6.0], [0.0, 0.0], [2.3, 3.8], [4.6, 0.0], [4.6, 6.0]]], c: &[], w: Some(4.6) },
        "N" => Glyph { l: &[&[[0.0, 6.0], [0.0, 0.0], [4.0, 6.0], [4.0, 0.0]]], c: &[], w: None },
        "O" => Glyph { l: &[], c: &[&[[1.3, 0.1], [0.2, 1.3], [0.2, 4.7], [1.3, 5.9], [2.7, 5.9], [3.8, 4.7], [3.8, 1.3], [2.7, 0.1], [1.3, 0.1]]], w: None },
        "P" => Glyph { l: &[&[[0.0, 0.0], [0.0, 6.0]]], c: &[&[[0.0, 0.0], [2.7, 0.0], [3.7, 0.9], [3.7, 2.4], [2.7, 3.3], [0.0, 3.3]]], w: None },
        "Q" => Glyph { l: &[&[[2.4, 4.2], [4.1, 6.3]]], c: &[&[[1.3, 0.1], [0.2, 1.3], [0.2, 4.7], [1.3, 5.9], [2.7, 5.9], [3.8, 4.7], [3.8, 1.3], [2.7, 0.1], [1.3, 0.1]]], w: None },
        "R" => Glyph { l: &[&[[0.0, 0.0], [0.0, 6.0]], &[[2.0, 3.3], [3.9, 6.0]]], c: &[&[[0.0, 0.0], [2.7, 0.0], [3.7, 0.9], [3.7, 2.4], [2.7, 3.3], [0.0, 3.3]]], w: None },
        "S" => Glyph { l: &[], c: &[&[[3.7, 1.0], [2.7, 0.1], [1.2, 0.1], [0.3, 1.0], [0.3, 2.1], [1.2, 2.9], [2.8, 3.2], [3.7, 4.0], [3.7, 5.0], [2.8, 5.9], [1.2, 5.9], [0.2, 5.0]]], w: None },
        "T" => Glyph { l: &[&[[0.0, 0.0], [4.0, 0.0]], &[[2.0, 0.0], [2.0, 6.0]]], c: &[], w: None },
        "U" => Glyph { l: &[], c: &[&[[0.0, 0.0], [0.0, 4.7], [1.2, 5.9], [2.8, 5.9], [4.0, 4.7], [4.0, 0.0]]], w: None },
        "V" => Glyph { l: &[&[[0.0, 0.0], [2.0, 6.0], [4.0, 0.0]]], c: &[], w: None },
        "W" => Glyph { l: &[&[[0.0, 0.0], [1.2, 6.0], [2.5, 2.0], [3.8, 6.0], [5.0, 0.0]]], c: &[], w: Some(5.0) },
        "X" => Glyph { l: &[&[[0.0, 0.0], [4.0, 6.0]], &[[4.0, 0.0], [0.0, 6.0]]], c: &[], w: None },
        "Y" => Glyph { l: &[&[[0.0, 0.0], [2.0, 3.1], [4.0, 0.0]], &[[2.0, 3.1], [2.0, 6.0]]], c: &[], w: None },
        "Z" => Glyph { l: &[&[[0.0, 0.0], [4.0, 0.0], [0.0, 6.0], [4.0, 6.0]]], c: &[], w: None },
        "-" => Glyph { l: &[&[[0.6, 3.2], [3.0, 3.2]]], c: &[], w: Some(3.4) },
        "." => Glyph { l: &[&[[0.7, 5.5], [0.9, 5.9]]], c: &[], w: Some(1.8) },
        "," => Glyph { l: &[&[[0.9, 5.4], [0.5, 6.8]]], c: &[], w: Some(1.8) },
        ":" => Glyph { l: &[&[[0.7, 2.0], [0.9, 2.4]], &[[0.7, 5.4], [0.9, 5.8]]], c: &[], w: Some(1.8) },
        "/" => Glyph { l: &[&[[0.2, 6.4], [3.2, -0.2]]], c: &[], w: Some(3.4) },
        "=" => Glyph { l: &[&[[0.4, 2.3], [3.4, 2.3]], &[[0.4, 4.1], [3.4, 4.1]]], c: &[], w: Some(3.8) },
        "~" => Glyph { l: &[], c: &[&[[0.2, 3.6], [0.9, 2.7], [1.7, 3.1], [2.4, 3.6], [3.1, 3.4], [3.7, 2.6]]], w: Some(3.9) },
        "°" => Glyph { l: &[], c: &[&[[1.0, -0.1], [0.3, 0.5], [0.4, 1.4], [1.1, 1.8], [1.8, 1.3], [1.8, 0.4], [1.0, -0.1]]], w: Some(2.4) },
        "·" => Glyph { l: &[&[[0.7, 3.0], [0.9, 3.35]]], c: &[], w: Some(1.8) },
        "§" => Glyph { l: &[], c: &[&[[3.1, 0.7], [2.4, 0.05], [1.3, 0.1], [0.6, 0.8], [0.9, 1.7], [2.5, 2.4], [3.3, 3.3], [3.0, 4.2], [2.1, 4.5]], &[[1.8, 1.55], [0.8, 2.1], [0.6, 3.0], [1.4, 3.7], [2.9, 4.4], [3.3, 5.2], [2.7, 5.9], [1.5, 5.95], [0.8, 5.3]]], w: Some(3.8) },
        "(" => Glyph { l: &[], c: &[&[[2.0, -0.4], [0.8, 1.6], [0.8, 4.6], [2.0, 6.6]]], w: Some(2.4) },
        ")" => Glyph { l: &[], c: &[&[[0.4, -0.4], [1.6, 1.6], [1.6, 4.6], [0.4, 6.6]]], w: Some(2.4) },
        "'" => Glyph { l: &[&[[0.9, -0.2], [0.7, 1.6]]], c: &[], w: Some(1.8) },
        "+" => Glyph { l: &[&[[0.4, 3.2], [3.4, 3.2]], &[[1.9, 1.7], [1.9, 4.7]]], c: &[], w: Some(3.8) },
        " " => Glyph { l: &[], c: &[], w: Some(2.6) },
        _ => return None,
    })
}

fn glyph_of(ch: &str) -> Glyph {
    glyph_lookup(ch)
        .or_else(|| glyph_lookup(&ch.to_uppercase()))
        .unwrap_or_else(|| glyph_lookup("-").expect("the table has a dash"))
}

#[derive(Clone)]
pub struct Face { pub weight: f64, pub slant: f64, pub wide: f64, pub serif: f64, pub mono: Option<f64>, pub track: f64, pub outline: Option<String> }

pub const TYPEWRITER: Face = Face { weight: 0.1, slant: 0.0, wide: 1.0, serif: 0.55, mono: Some(4.2), track: 0.9, outline: None };

pub fn advance(ch: &str, face: &Face) -> f64 {
    let g = glyph_of(ch);
    (face.mono.unwrap_or(g.w.unwrap_or(4.0)) * face.wide) + face.track
}

pub fn measure(text: &str, cap: f64, face: &Face) -> f64 {
    let mut a = 0.0;
    for ch in text.chars() { a += advance(&ch.to_string(), face); }
    a * (cap / 6.0) - face.track * (cap / 6.0)
}

/// the pen paths of one glyph in cell units, serifs included, as stroke lists
fn glyph_strokes(ch: &str, face: &Face) -> Vec<Vec<P>> {
    let g = glyph_of(ch);
    let mut out: Vec<Vec<P>> = Vec::new();
    let sf = face.serif;
    for st in g.l {
        out.push(st.to_vec());
        if sf != 0.0 {
            for e in [0usize, st.len() - 1] {
                let p = st[e];
                let q = st[if e == 0 { 1 } else { st.len() - 2 }];
                if (p[1] <= 0.05 || p[1] >= 5.95) && (q[0] - p[0]).abs() < (q[1] - p[1]).abs() * 0.8 {
                    out.push(vec![[p[0] - sf, p[1]], [p[0] + sf, p[1]]]);
                }
            }
        }
    }
    for st in g.c { out.push(gallery::sample(st, false, 6)); }
    out
}

/// set one glyph at (x, y) = top-left of the cap height
pub fn glyph(c: &mut Canvas, ch: &str, x: f64, y: f64, cap: f64, face: &Face, color: &str, alpha: f64) {
    let s = cap / 6.0;
    let sl = face.slant;
    let wd = face.wide;
    let g = glyph_of(ch);
    let cx = match face.mono { Some(m) => (m - g.w.unwrap_or(4.0)) / 2.0, None => 0.0 };
    let t = |p: P| -> P { [x + ((p[0] + cx) * wd + (6.0 - p[1]) * sl) * s, y + p[1] * s] };
    let strokes = glyph_strokes(ch, face);
    let mut run = |w: f64, col: &str, c: &mut Canvas| {
        for st in &strokes {
            let mut path = Path::new();
            for (i, q) in st.iter().enumerate() {
                let p = t(*q);
                if i == 0 { path.move_to(p[0] as f32, p[1] as f32); } else { path.line_to(p[0] as f32, p[1] as f32); }
            }
            c.stroke(&path, w as f32, &Paint::solid(gallery::rgba(col, alpha)));
        }
    };
    if let Some(o) = &face.outline {
        run(face.weight * cap + cap * 0.14, color, c);
        run(face.weight * cap, o, c);
    } else {
        run(face.weight * cap, color, c);
    }
}

/// typed: each strike its own density and a hair off the line, the ribbon printing double faintly
pub fn typed(c: &mut Canvas, text: &str, x: f64, y: f64, cap: f64, color: &str, seed: u32, n: usize) {
    let mut r = Rng::new(seed);
    let s = cap / 6.0;
    let mut cx = x;
    for (i, ch) in text.chars().enumerate() {
        let dens = 0.72 + r.next() * 0.28;
        let dy = (r.next() - 0.5) * cap * 0.06;
        let dx = (r.next() - 0.5) * cap * 0.03;
        if i < n && ch != ' ' {
            let cs = ch.to_string();
            glyph(c, &cs, cx + dx + 0.35, y + dy + 0.25, cap, &TYPEWRITER, color, dens * 0.3);
            glyph(c, &cs, cx + dx, y + dy, cap, &TYPEWRITER, color, dens);
        }
        cx += advance(&ch.to_string(), &TYPEWRITER) * s;
    }
}

// ---------------------------------------------------------------- the burin
pub struct Cut { pub pts: Vec<P>, pub w: Vec<f64> }

/// fill one tapering ribbon; the ends come to a point over `tip` samples, as a graver lifts
fn ribbon_fill(c: &mut Canvas, s: &[P], w: &[f64], tip: f64, color: &str) {
    let n = s.len();
    let (mut l, mut r) = (Vec::with_capacity(n), Vec::with_capacity(n));
    for i in 0..n {
        let a = s[i.saturating_sub(1)];
        let b = s[(i + 1).min(n - 1)];
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l0 = dx.hypot(dy);
        let l0 = if l0 == 0.0 { 1.0 } else { l0 };
        let e = (1.0f64).min((i as f64 + 0.6) / tip).min((n as f64 - i as f64 - 0.4) / tip);
        let h = (w[i] * e) / 2.0;
        l.push([s[i][0] - (dy / l0) * h, s[i][1] + (dx / l0) * h]);
        r.push([s[i][0] + (dy / l0) * h, s[i][1] - (dx / l0) * h]);
    }
    let mut poly = l;
    r.reverse();
    poly.extend(r);
    c.fill(&gallery::trace(&poly, true), &Paint::solid(gallery::rgba(color, 1.0)));
}

/// cut one line: runs where the width is above `min`, each tapering to a point
pub fn burin(c: &mut Canvas, cut: &Cut, color: &str, min: f64, upto: f64) {
    let m = if upto >= 1.0 { cut.pts.len() } else { ((cut.pts.len() as f64 * upto) as usize).max(0) };
    let mut run: Vec<usize> = Vec::new();
    let mut flush = |run: &mut Vec<usize>, c: &mut Canvas| {
        if run.len() >= 2 {
            let pts: Vec<P> = run.iter().map(|i| cut.pts[*i]).collect();
            let ws: Vec<f64> = run.iter().map(|i| cut.w[*i]).collect();
            ribbon_fill(c, &pts, &ws, 3.0, color);
        }
        run.clear();
    };
    for i in 0..m {
        if cut.w[i] > min { run.push(i); } else { flush(&mut run, c); }
    }
    flush(&mut run, c);
}

/// draw cuts[0 .. p * cuts.len()): whole lines, and the one in progress partly
pub fn engrave(c: &mut Canvas, cuts: &[Cut], p: f64, color: &str, min: f64) {
    let n = if p >= 1.0 { cuts.len() as f64 } else { p * cuts.len() as f64 };
    let whole = n.floor() as usize;
    for i in 0..whole { burin(c, &cuts[i], color, min, 1.0); }
    if whole < cuts.len() && n > whole as f64 { burin(c, &cuts[whole], color, min, n - whole as f64); }
}

/// a polyline resampled to about `step` spacing: burin widths need evenly spaced samples
pub fn dense(pts: &[P], step: f64) -> Vec<P> {
    let mut l = 0.0;
    for i in 1..pts.len() { l += (pts[i][0] - pts[i - 1][0]).hypot(pts[i][1] - pts[i - 1][1]); }
    gallery::resample(pts, ((l / step).round() as usize + 1).max(2))
}

/// a cut from a centreline and a width function
pub fn cut_line(pts: &[P], width: impl Fn(f64, f64, usize, usize) -> f64, step: f64) -> Cut {
    let d = dense(pts, step);
    let n = d.len();
    let w = d.iter().enumerate().map(|(i, q)| width(q[0], q[1], i, n)).collect();
    Cut { pts: d, w }
}

// ---------------------------------------------------------------- the plate
fn draw(c: &mut Canvas) {
    c.clear(gallery::rgba("#d8d0be", 1.0));
    // the torn scrap
    let scrap = gallery::turn(&rect(540.0, 560.0, 700.0, 720.0), 540.0, 560.0, -4.0);
    let torn = tear(&scrap, 5.5, 71, 0.0);
    shadow_of(c, &[torn.clone()], [10.0, 14.0], 14.0, 0.35);
    c.fill(&gallery::trace(&torn, true), &Paint::solid(gallery::rgba("#efe4c9", 1.0)));
    fibres(c, &torn, "#efe4c9", 72, 1.0, 0.22);
    // the scissor-cut label
    let lab = gallery::turn(&rect(340.0, 150.0, 430.0, 210.0), 430.0, 210.0, 3.0);
    let cut = scissor(&lab, 73, 0.7);
    shadow_of(c, &[cut.clone()], [7.0, 10.0], 10.0, 0.3);
    c.fill(&gallery::trace(&cut, true), &Paint::solid(gallery::rgba("#e9d9b4", 1.0)));
    fibres(c, &cut, "#e9d9b4", 74, 0.6, 0.16);
    typed(c, "ANNO 1897", 300.0, 190.0, 34.0, "#3a2a18", 5, usize::MAX);
    // the burin engraving on the scrap
    let stem = dense(&[[540.0, 960.0], [556.0, 880.0], [536.0, 800.0], [560.0, 720.0], [548.0, 640.0]], 2.0);
    let mut cuts: Vec<Cut> = vec![cut_line(&stem, |_x, _y, i, n| 2.6 * (std::f64::consts::PI * (i as f64 / (n - 1) as f64)).sin().powf(0.6), 2.0)];
    for k in 0..6 {
        let t = 0.18 + k as f64 * 0.13;
        let y = 960.0 - t * 320.0;
        let side = if k % 2 == 1 { 1.0 } else { -1.0 };
        let leaf = dense(&[[548.0, y], [548.0 + side * 40.0, y - 22.0], [548.0 + side * 74.0, y - 52.0]], 2.0);
        cuts.push(cut_line(&leaf, |_x, _y, i, n| 2.0 * (std::f64::consts::PI * (i as f64 / (n - 1) as f64 * 1.15).min(1.0)).sin().powf(0.7), 2.0));
    }
    engrave(c, &cuts, 1.0, "#3b2a16", 0.16);
    // a ruled burin border round the scrap
    let border: Vec<P> = vec![[430.0, 470.0], [860.0, 470.0], [860.0, 960.0], [430.0, 960.0], [430.0, 470.0]];
    let bcuts = vec![cut_line(&border, |x, _y, _i, _n| 0.9 + 0.5 * (x * 0.05).sin(), 2.0)];
    engrave(c, &bcuts, 1.0, "#5a4426", 0.16);
}

pub fn plates() -> usize { 1 }

pub fn manifest() -> &'static [(&'static str, &'static str)] {
    &[("scrapbook", "archival ephemera: a torn scrap with fibres and a soft shadow, a scissor-cut label with struck typewriter type, and a burin engraving with its ruled border")]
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
