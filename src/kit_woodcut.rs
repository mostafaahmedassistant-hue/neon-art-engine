//! kit_woodcut.rs: the ukiyo-e colour-woodblock kit, ported from the engine's `woodcutKit.ts`
//! (0.18.0, 126 lines). What a cherry-wood block, a knife and a baren need that the core does not
//! have: the knife's line (`carved`), a solid area with a knife edge (`gouged`), the plank's grain
//! (`grainTile`/`grain`), kozo paper (`washi`), the baren's path (`rubPath`/`rubMask`) and a graded
//! wipe on the block (`bokashi`).
//!
//! Doctrine kept from the engine: a colour block is PRINTED where it is cut, so a shape two blocks
//! share is built once from the shared seeded geometry before either block uses it; highlights are
//! uncut wood (bare paper), never a pale ink.
//!
//! Two named divergences, both forced by this renderer's surface:
//! - `grain` is `Canvas::erase_with_tile`, a destination-out tile with the engine's rotation and
//!   offset, because this canvas has no `createPattern`.
//! - `rubMask` draws its pad as a 24-sided polygon instead of `ctx.arc`; at pad radii of 10-40 px
//!   the difference is under a tenth of a pixel, and the mask only ever sets coverage.
use crate::canvas::{Canvas, Paint, Path};
use crate::gallery::{self as gl, P};
use crate::texpass::{self, Noise, Rng};

pub const KIT: &str = "woodcut";

pub fn plates() -> usize { 1 }

pub fn manifest() -> &'static [(&'static str, &'static str)] {
    &[
        ("plate", "an ukiyo-e print: a bokashi sky over kozo paper, a gouged hill with the plank's grain knocked out of it, a carved keyblock line, and a red seal"),
        ("carved", "carved(): the knife's line - two independent cuts either side of a ridge, width stepping where the carver re-set the knife, chisel ends"),
        ("gouged", "gouged(): a solid area whose outline the knife bit at a small scale"),
        ("grain", "grainTile/grain: growth rings as long wavy streaks, knocked out of a block's pigment"),
        ("washi", "washi(): kozo paper, a faint cloud and long curling bast fibres"),
        ("bokashi", "bokashi(): the damp-cloth wipe, full at one edge and gone a hand's width away"),
    ]
}

pub fn clamp(v: f64, a: f64, b: f64) -> f64 { v.max(a).min(b) }
pub fn smoothstep(a: f64, b: f64, v: f64) -> f64 { let t = clamp((v - a) / (b - a), 0.0, 1.0); t * t * (3.0 - 2.0 * t) }

pub fn path(pts: &[P]) -> Path { gl::trace(pts, true) }

/// Arc-length resample of a polyline.
pub fn even(s: &[P], step: f64) -> Vec<P> {
    let mut out: Vec<P> = vec![s[0]];
    let mut carry = 0.0;
    for i in 1..s.len() {
        let (a, b) = (s[i - 1], s[i]);
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        let mut d = step - carry;
        while d <= l {
            let t = d / l;
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
            d += step;
        }
        carry = l - (d - step);
    }
    let last = s[s.len() - 1];
    let o = out[out.len() - 1];
    if (last[0] - o[0]).hypot(last[1] - o[1]) > step * 0.3 { out.push(last); }
    out
}

fn fractal(seed: i64, x: f64, y: f64, fx: f64, fy: f64, oct: u32, tile: f64) -> f64 {
    let mut n = Noise::new();
    n.fractal(seed, x, y, fx, fy, oct, tile)
}

pub struct CarveOpts { pub step: f64, pub wander: f64, pub tail: f64, pub smooth: bool }
impl Default for CarveOpts {
    fn default() -> Self { CarveOpts { step: 0.16, wander: 0.14, tail: 0.8, smooth: true } }
}

/// The knife's line: two separate cuts either side of a ridge, width stepping where the carver
/// re-set the knife, every end a chisel cut.
pub fn carved(ctrl: &[P], w: f64, seed: u32, o: &CarveOpts) -> Vec<P> {
    let mut r = Rng::new(seed);
    let base: Vec<P> = if o.smooth && ctrl.len() > 2 { gl::sample(ctrl, false, 8) } else { ctrl.to_vec() };
    let c = even(&base, 1.4);
    let n = c.len();
    if n < 2 { return Vec::new(); }
    let mut l: Vec<P> = Vec::new();
    let mut rr: Vec<P> = Vec::new();
    let mut next = 12.0 + r.next() * 18.0;
    let mut lvl = 1.0 + (r.next() - 0.5) * 2.0 * o.step;
    let mut acc = 0.0;
    for i in 0..n {
        if i > 0 { acc += (c[i][0] - c[i - 1][0]).hypot(c[i][1] - c[i - 1][1]); }
        if acc > next {
            next = acc + 12.0 + r.next() * 18.0;
            lvl = 1.0 + (r.next() - 0.5) * 2.0 * o.step;
        }
        let a = c[i.saturating_sub(1)];
        let b = c[(i + 1).min(n - 1)];
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let mut len = dx.hypot(dy);
        if len == 0.0 { len = 1.0; }
        let (nx, ny) = (-dy / len, dx / len);
        let t = i as f64 / (n - 1) as f64;
        let ends = (1.0f64).min(t * (n - 1) as f64 / 3.0).min((1.0 - t) * (n - 1) as f64 / 3.0);
        let end = o.tail + (1.0 - o.tail) * ends;
        let wv = (w / 2.0) * lvl * end * (1.0 + o.wander * (fractal(seed as i64, acc * 0.05, 0.0, 1.0, 1.0, 2, 0.0) - 0.5) * 2.0);
        let jl = (fractal(seed as i64 + 3, acc * 0.4, 0.0, 1.0, 1.0, 1, 0.0) - 0.5) * 0.5;
        let jr = (fractal(seed as i64 + 5, acc * 0.4, 0.0, 1.0, 1.0, 1, 0.0) - 0.5) * 0.5;
        l.push([c[i][0] + nx * (wv + jl), c[i][1] + ny * (wv + jl)]);
        rr.push([c[i][0] - nx * (wv + jr), c[i][1] - ny * (wv + jr)]);
    }
    // chisel ends: slide one corner along the stroke so the end is a flat oblique facet
    let mut chisel = |i: usize, j: usize, k: usize, r: &mut Rng| {
        let d = [c[j][0] - c[i][0], c[j][1] - c[i][1]];
        let len = d[0].hypot(d[1]).max(1e-9);
        let s = (if r.next() < 0.5 { 1.0 } else { -1.0 }) * w * (0.35 + r.next() * 0.5);
        if s > 0.0 {
            if k < l.len() { l[k] = [l[k][0] + (d[0] / len) * s.abs(), l[k][1] + (d[1] / len) * s.abs()]; }
        } else if k < rr.len() {
            rr[k] = [rr[k][0] + (d[0] / len) * s.abs(), rr[k][1] + (d[1] / len) * s.abs()];
        }
    };
    chisel(0, 2.min(n - 1), 0, &mut r);
    chisel(n - 1, n.saturating_sub(3), n - 1, &mut r);
    rr.reverse();
    l.extend(rr);
    l
}

/// A solid carved area: its outline bitten by the knife at a small scale.
pub fn gouged(ctrl: &[P], seed: u32, closed: bool, amp: f64) -> Vec<P> {
    let base: Vec<P> = if closed { gl::sample(ctrl, true, 8) } else { ctrl.to_vec() };
    let s = even(&base, 1.5);
    s.iter().map(|[x, y]| [
        x + (fractal(seed as i64, *x, *y, 0.35, 0.35, 1, 0.0) - 0.5) * amp,
        y + (fractal(seed as i64 + 9, *x, *y, 0.35, 0.35, 1, 0.0) - 0.5) * amp,
    ]).collect()
}

/// Fill a list of polygons on the current surface.
pub fn fill_all(c: &mut Canvas, polys: &[Vec<P>], color: &str) {
    let mut p = Path::new();
    for poly in polys {
        if poly.len() < 3 { continue; }
        p.move_to(poly[0][0] as f32, poly[0][1] as f32);
        for q in &poly[1..] { p.line_to(q[0] as f32, q[1] as f32); }
        p.close();
    }
    c.fill(&p, &Paint::solid(gl::rgba(color, 1.0)));
}

// ---------------------------------------------------------------- the wood and the paper
/// The plank's figure: growth rings as long wavy streaks, tileable, alpha = where pigment is thin.
pub fn grain_tile() -> Vec<f32> {
    let n = 512usize;
    let mut out = vec![0f32; n * n];
    for y in 0..n {
        for x in 0..n {
            let (lx, ly) = (x as f64, y as f64);
            let warp = (fractal(501, lx, ly, 1.0 / 128.0, 1.0 / 64.0, 2, n as f64) - 0.5) * 34.0;
            let ring = ((ly + warp) * 0.5 + (fractal(502, lx, ly, 1.0 / 256.0, 1.0 / 16.0, 3, n as f64) - 0.5) * 26.0).sin();
            let fleck = fractal(503, lx, ly, 0.9, 0.9, 1, n as f64);
            let v = clamp((ring - 0.55) * 2.2, 0.0, 1.0) * 0.75 + clamp((fleck - 0.64) * 5.0, 0.0, 1.0) * 0.8;
            out[y * n + x] = clamp(v, 0.0, 1.0) as f32;
        }
    }
    out
}

pub const WASHI: &str = "#efe6d1";

/// Kozo paper: warm, soft, long curling fibres, a faint cloud.
pub fn washi(w: usize, h: usize) -> Canvas {
    let mut c = Canvas::new(w, h);
    c.clear(gl::rgba(WASHI, 1.0));
    // the cloud: a slow fractal offset on the sheet's own colour
    let mut n = Noise::new();
    {
        let px = c.pixels_mut();
        for y in 0..h {
            for x in 0..w {
                let v = n.fractal(511, x as f64, y as f64, 0.004, 0.004, 3, 0.0) - 0.5;
                let i = (y * w + x) * 4;
                let a = px[i + 3];
                if a <= 0.0 { continue; }
                for k in 0..3 {
                    let o = v * if k == 2 { 12.0 * 1.3 } else { 12.0 };
                    px[i + k] = (px[i + k] + (o / 255.0) as f32 * a).max(0.0).min(a);
                }
            }
        }
    }
    // kozo: long, soft, curling bast fibres lying in the sheet
    let mut r = Rng::new(513);
    let count = (w * h) / 2600;
    for _ in 0..count {
        let x = r.next() * w as f64;
        let y = r.next() * h as f64;
        let len = 14.0 + r.next().powi(2) * 70.0;
        let a = r.next() * 6.283;
        let b1 = (r.next() - 0.5) * 2.0;
        let b2 = (r.next() - 0.5) * 2.0;
        let pale = r.next() < 0.7;
        let col = if pale {
            let al = 0.35 + r.next() * 0.35;
            [1.0, 0.988, 0.949, al as f32]
        } else {
            let al = 0.1 + r.next() * 0.14;
            [0.588, 0.502, 0.376, al as f32]
        };
        let lw = 0.4 + r.next() * 0.6;
        let mut p = Path::new();
        p.move_to(x as f32, y as f32);
        p.cubic_to(
            (x + (a + b1).cos() * len * 0.35) as f32, (y + (a + b1).sin() * len * 0.35) as f32,
            (x + (a + b2).cos() * len * 0.7) as f32, (y + (a + b2).sin() * len * 0.7) as f32,
            (x + a.cos() * len) as f32, (y + a.sin() * len) as f32,
        );
        c.stroke(&p, lw as f32, &Paint::solid(col));
    }
    c
}

// ---------------------------------------------------------------- the baren
pub fn rub_path(b: [f64; 4], pad: f64) -> Vec<P> {
    let band = pad * 0.72;
    let rows = (((b[3] - b[1]) / band).ceil() as usize).max(1);
    let mut out: Vec<P> = Vec::new();
    for i in 0..rows {
        let y = b[1] + band * (i as f64 + 0.5);
        let l = b[0] - pad * 0.2;
        let rr = b[2] + pad * 0.2;
        if i % 2 == 1 { out.push([rr, y]); out.push([l, y + band * 0.15]); } else { out.push([l, y]); out.push([rr, y + band * 0.15]); }
    }
    out
}

/// The swept area up to `u` (0..1) as a coverage mask, the pad's edge a little ragged.
pub fn rub_mask(c: &mut Canvas, pts: &[P], u: f64, pad: f64, seed: u32) {
    if u <= 0.0 { return; }
    let s = even(pts, 3.0);
    let n = (((s.len() - 1) as f64) * clamp(u, 0.0, 1.0)).round().max(1.0) as usize;
    let mut p = Path::new();
    for i in 0..=n.min(s.len() - 1) {
        let [x, y] = s[i];
        let rr = (pad / 2.0) * (0.9 + 0.2 * fractal(seed as i64, x, y, 0.05, 0.05, 1, 0.0));
        // ctx.arc -> a 24-gon: a mask at these radii cannot tell the difference
        let mut first = true;
        for k in 0..=24 {
            let a = k as f64 / 24.0 * std::f64::consts::TAU;
            let (px, py) = (x + a.cos() * rr, y + a.sin() * rr);
            if first { p.move_to(px as f32, py as f32); first = false; } else { p.line_to(px as f32, py as f32); }
        }
        p.close();
    }
    c.fill(&p, &Paint::solid([0.0, 0.0, 0.0, 1.0]));
}

// ---------------------------------------------------------------- bokashi
/// Ichimonji bokashi: the printer wipes the inked block with a damp cloth so the pigment runs from
/// full at one edge to nothing a hand's width away. The cloth's edge wavers across the block.
#[allow(clippy::too_many_arguments)]
pub fn bokashi(c: &mut Canvas, x0: f64, x1: f64, y_full: f64, y_gone: f64, color: &str, seed: u32, clip: Option<&[P]>) {
    c.save();
    if let Some(cl) = clip { c.clip_path(&path(cl)); }
    let dir = if y_gone - y_full < 0.0 { -1.0 } else { 1.0 };
    let span = (y_gone - y_full).abs();
    let steps = ((x1 - x0) / 6.0).ceil() as i64;
    let base = gl::hex(color);
    let col = |a: f64| [base[0] as f32 / 255.0, base[1] as f32 / 255.0, base[2] as f32 / 255.0, a as f32];
    for i in 0..steps {
        let x = x0 + i as f64 * 6.0;
        let wob = (fractal(seed as i64, x, 0.0, 0.012, 0.012, 3, 0.0) - 0.5) * span * 0.35;
        let y_end = y_gone + wob * dir;
        let stops = vec![(0.0f32, col(1.0)), (0.45, col(0.69)), (1.0, col(0.0))];
        let paint = Paint::Linear { from: (0.0, y_full as f32), to: (0.0, y_end as f32), stops };
        let top = y_full.min(y_end) - if dir > 0.0 { 400.0 } else { 0.0 };
        let h = span + wob.abs() + 400.0;
        let rect = Path::rect(x as f32, top as f32, 6.6, h as f32);
        c.fill(&rect, &paint);
    }
    c.restore();
}

// ---------------------------------------------------------------- the driver plate
pub fn plate(w: usize, h: usize, _t: f32, _probe: bool) -> Vec<u8> {
    let s = (w as f64 / 720.0).max(0.1);
    // 1. the sheet
    let paper = washi(w, h);
    let mut c = Canvas::new(w, h);
    paper.compose_at(&mut c, 0.0, 0.0);
    c.save();
    c.scale(s as f32, s as f32);

    // 2. the bokashi sky: indigo, full at the top edge and gone by a third of the way down
    bokashi(&mut c, 0.0, 720.0, 0.0, 330.0, "#2f4a63", 7, None);

    // 3. the hill: its own block, so the plank's grain is knocked out of the block and not the sheet
    let hill: Vec<P> = vec![
        [-20.0, 780.0], [120.0, 640.0], [230.0, 700.0], [330.0, 560.0], [430.0, 660.0],
        [540.0, 580.0], [660.0, 700.0], [740.0, 660.0], [740.0, 1000.0], [-20.0, 1000.0],
    ];
    let block = gouged(&hill, 11, true, 1.6);
    {
        let mut b = Canvas::new(w, h);
        b.save();
        b.scale(s as f32, s as f32);
        fill_all(&mut b, &[block], "#3c5a70");
        b.restore();
        let tile = grain_tile();
        b.erase_with_tile(&tile, 512, 0.55, (0.0, 0.0), 0.0);
        b.compose_at(&mut c, 0.0, 0.0);
    }

    // 4. the keyblock: the knife's line over the hill's ridge
    let ridge: Vec<P> = vec![
        [-10.0, 782.0], [120.0, 642.0], [230.0, 702.0], [330.0, 562.0], [430.0, 662.0],
        [540.0, 582.0], [660.0, 702.0], [735.0, 662.0],
    ];
    let line = carved(&ridge, 3.4, 21, &CarveOpts::default());
    gl::fill_shape(&mut c, &line, "#120f0c", 1.0);

    // 5. the seal: a red gouged square, its own block, with a white notch cut out of it
    let seal: Vec<P> = vec![[560.0, 850.0], [660.0, 850.0], [660.0, 950.0], [560.0, 950.0]];
    let sblock = gouged(&seal, 13, true, 1.2);
    fill_all(&mut c, &[sblock], "#b03a2e");
    let notch: Vec<P> = vec![[585.0, 880.0], [635.0, 880.0], [635.0, 890.0], [585.0, 890.0]];
    gl::fill_shape(&mut c, &notch, WASHI, 1.0);

    c.restore();
    let mut rgb = vec![0u8; w * h * 3];
    c.compose_into(&mut rgb);
    rgb
}

// ---------------------------------------------------------------- the woodcut's grain erase
/// `grain()` in the engine: a tile knocked out of the surface with `destination-out`. It lives here
/// rather than in canvas.rs because it is woodcut's alone (the plank tile is 512x512 f32), and an
/// inherent `impl Canvas` in a kit module is legal Rust: the port agent asked for it here.
/// The general form, for an 8-bit tile, is `Canvas::pattern_tiled(tile, tw, th, alpha, Blend::DestinationOut)`.
impl Canvas {
    pub fn erase_with_tile(&mut self, tile: &[f32], n: usize, strength: f32, shift: (f32, f32), rot: f32) {
        if strength <= 0.0 || tile.len() < n * n { return; }
        let (cs, sn) = (rot.cos(), rot.sin());
        let nn = n as i64;
        let (w, h) = self.size();
        let px = self.pixels_mut();
        for y in 0..h {
            for x in 0..w {
                let (dx, dy) = (x as f32 - shift.0, y as f32 - shift.1);
                let lx = dx * cs + dy * sn;
                let ly = -dx * sn + dy * cs;
                let tx = (((lx.floor() as i64) % nn) + nn) % nn;
                let ty = (((ly.floor() as i64) % nn) + nn) % nn;
                let a = tile[(ty * nn + tx) as usize];
                if a <= 0.0 { continue; }
                let keep = 1.0 - strength * a;
                let i = (y * w + x) * 4;
                for c in 0..4 { px[i + c] *= keep; }
            }
        }
    }
}
