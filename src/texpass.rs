//! The five procedural texture passes the board style needs, copied from `board.rs` in the Dec 10
//! port rather than invented: `tile` (the tile generator), `noise` (the fractal field), `tooth`
//! (alpha multiplied by a tile's mask), `paper` (colour multiplied by a tile's luminance sheet) and
//! `soften` (the halve-and-double blur the engine uses).
//!
//! They work on the 2D layer's own buffer (`Canvas::pixels_mut`), premultiplied RGBA, so a style can
//! call them between drawing calls. Everything here is deterministic: the same seed gives the same
//! tile, which is what makes a board frame reproducible.
//!
//!     let mut c = Canvas::new(720, 1280);
//!     ... draw ...
//!     texpass::tooth(c.pixels_mut(), 720, 1280, "pencilTooth", 1.0);
//!     texpass::paper(c.pixels_mut(), 720, 1280, "coldpress", 0.6);
//!     texpass::soften(c.pixels_mut(), 720, 1280, 2.0);

use std::collections::HashMap;
use std::rc::Rc;

pub const TILE: f64 = 512.0;
const SCALE: f64 = 1.0;

pub fn clamp01(v: f64) -> f64 { v.max(0.0).min(1.0) }

/// The engine's own rng (core.ts), the same sequence the kits use.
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

pub struct Noise { cache: HashMap<i64, Rc<Table>> }
impl Noise {
    pub fn new() -> Noise { Noise { cache: HashMap::new() } }
    pub fn table(&mut self, seed: i64) -> Rc<Table> {
        if let Some(t) = self.cache.get(&seed) { return t.clone(); }
        let s = ((seed as f64 * 7919.0 + 13.0).trunc() as i64) as u32;
        let mut r = Rng::new(s);
        let mut p: [u8; 256] = [0; 256];
        for i in 0..256 { p[i] = i as u8; }
        for i in (1..256).rev() {
            let j = (r.next() * (i as f64 + 1.0)).floor() as usize;
            p.swap(i, j);
        }
        let mut perm = [0u16; 512];
        for i in 0..512 { perm[i] = p[i & 255] as u16; }
        let mut gx = [0f32; 256];
        let mut gy = [0f32; 256];
        for i in 0..256 {
            let a = r.next() * std::f64::consts::PI * 2.0;
            gx[i] = a.cos() as f32;
            gy[i] = a.sin() as f32;
        }
        let t = Rc::new(Table { perm, gx, gy });
        self.cache.insert(seed, t.clone());
        t
    }
    fn wrap(v: i64, p: i64) -> i64 { (if p > 0 { ((v % p) + p) % p } else { v }) & 255 }
    pub fn noise2(&mut self, seed: i64, x: f64, y: f64, px: i64, py: i64) -> f64 {
        let t = self.table(seed);
        let x0 = x.floor();
        let y0 = y.floor();
        let fx = x - x0;
        let fy = y - y0;
        let g = |t: &Table, ix: i64, iy: i64, dx: f64, dy: f64| -> f64 {
            let h = t.perm[(t.perm[Self::wrap(ix, px) as usize] as i64 + Self::wrap(iy, py)) as usize] as usize;
            t.gx[h] as f64 * dx + t.gy[h] as f64 * dy
        };
        let sx = fx * fx * (3.0 - 2.0 * fx);
        let sy = fy * fy * (3.0 - 2.0 * fy);
        let a = g(&t, x0 as i64, y0 as i64, fx, fy);
        let b = g(&t, x0 as i64 + 1, y0 as i64, fx - 1.0, fy);
        let c = g(&t, x0 as i64, y0 as i64 + 1, fx, fy - 1.0);
        let d = g(&t, x0 as i64 + 1, y0 as i64 + 1, fx - 1.0, fy - 1.0);
        a + sx * (b - a) + sy * (c + sx * (d - c) - (a + sx * (b - a)))
    }
    pub fn fractal(&mut self, seed: i64, x: f64, y: f64, fx: f64, fy: f64, oct: u32, tile: f64) -> f64 {
        let mut sum = 0.0;
        let mut amp = 1.0;
        let mut px = if tile > 0.0 { (fx * tile).round().max(1.0) as i64 } else { 0 };
        let mut py = if tile > 0.0 { (fy * tile).round().max(1.0) as i64 } else { 0 };
        let mut kx = if tile > 0.0 { px as f64 / tile } else { fx };
        let mut ky = if tile > 0.0 { py as f64 / tile } else { fy };
        for o in 0..oct {
            sum += self.noise2(seed + o as i64 * 101, x * kx, y * ky, px, py) * amp;
            amp *= 0.5;
            kx *= 2.0;
            ky *= 2.0;
            px *= 2;
            py *= 2;
        }
        (sum + 1.0) / 2.0
    }
}

#[derive(Clone, Copy)]
pub struct TileSpec { pub fx: f64, pub fy: Option<f64>, pub oct: u32, pub seed: i64, pub k: Option<f64>, pub o: Option<f64>, pub gray: bool }

/// The board style's eight tiles plus charcoalErasureKit's five `ce_*` ones, with the engine's own
/// numbers copied from registerTiles().
pub fn tile_spec(kind: &str) -> Option<TileSpec> {
    Some(match kind {
        "pencilTooth" => TileSpec { fx: 1.3, fy: None, oct: 1, seed: 8, k: Some(-2.0), o: Some(2.05), gray: false },
        "washGran" => TileSpec { fx: 0.09, fy: None, oct: 2, seed: 11, k: Some(-0.45), o: Some(1.2), gray: false },
        "risoSpeck" => TileSpec { fx: 1.15, fy: None, oct: 2, seed: 18, k: Some(-3.0), o: Some(2.35), gray: false },
        "risoMottle" => TileSpec { fx: 0.012, fy: Some(0.05), oct: 3, seed: 22, k: Some(-0.9), o: Some(1.38), gray: false },
        "paper" => TileSpec { fx: 0.75, fy: None, oct: 3, seed: 21, k: None, o: None, gray: true },
        "coldpress" => TileSpec { fx: 0.16, fy: None, oct: 4, seed: 23, k: None, o: None, gray: true },
        "draftTooth" => TileSpec { fx: 0.95, fy: None, oct: 2, seed: 33, k: Some(-1.7), o: Some(1.95), gray: false },
        "blueMottle" => TileSpec { fx: 0.0065, fy: None, oct: 4, seed: 37, k: None, o: None, gray: true },
        // charcoalErasureKit's registerTiles(): the tooth of the paper under charcoal, a stump and an eraser
        "ce_vine" => TileSpec { fx: 0.62, fy: None, oct: 2, seed: 61, k: Some(-3.1), o: Some(2.3), gray: false },
        "ce_comp" => TileSpec { fx: 0.85, fy: None, oct: 2, seed: 62, k: Some(-2.1), o: Some(2.0), gray: false },
        "ce_blend" => TileSpec { fx: 0.4, fy: None, oct: 3, seed: 63, k: Some(-1.3), o: Some(1.55), gray: false },
        "ce_streak" => TileSpec { fx: 0.03, fy: Some(0.36), oct: 3, seed: 64, k: Some(-1.25), o: Some(1.5), gray: false },
        "ce_sheet" => TileSpec { fx: 0.34, fy: None, oct: 3, seed: 65, k: None, o: None, gray: true },
        _ => return None,
    })
}

/// The tile as the engine builds it: a mask (black RGB, coverage in alpha) or, for the gray sheets,
/// a luminance ramp in RGB at full alpha. Stored straight, not premultiplied.
pub fn tile(kind: &str) -> Option<Vec<u8>> {
    let sp = tile_spec(kind)?;
    let n = TILE as usize;
    let mut noise = Noise::new();
    let mut out = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let (lx, ly) = (x as f64, y as f64);
            let v = noise.fractal(sp.seed, lx, ly, sp.fx, sp.fy.unwrap_or(sp.fx), sp.oct, TILE);
            let i = (y * n + x) * 4;
            if sp.gray {
                let lin = clamp01((v + noise.fractal(sp.seed + 7, lx, ly, sp.fx, sp.fy.unwrap_or(sp.fx), sp.oct, TILE)) / 2.0);
                let g = 255.0 * if lin <= 0.0031308 { lin * 12.92 } else { 1.055 * lin.powf(1.0 / 2.4) - 0.055 };
                out[i] = g.round() as u8; out[i + 1] = out[i]; out[i + 2] = out[i]; out[i + 3] = 255;
            } else {
                out[i + 3] = (255.0 * clamp01(sp.k.unwrap() * v + sp.o.unwrap())).round() as u8;
            }
        }
    }
    Some(out)
}

/// The fractal noise field itself, for a style that wants grain rather than a tile.
pub fn noise(seed: i64, fx: f64, oct: u32, w: usize, h: usize) -> Vec<f32> {
    let mut n = Noise::new();
    let mut out = vec![0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            out[y * w + x] = n.fractal(seed, x as f64, y as f64, fx, fx, oct, TILE) as f32;
        }
    }
    out
}

/// Alpha multiplied by a tile's mask: the pencil/crayon tooth. Works on premultiplied RGBA, so all
/// four channels scale together.
pub fn tooth(px: &mut [f32], w: usize, h: usize, kind: &str, tex_k: f64) {
    tooth_rect(px, w, h, kind, tex_k, 0, 0, w, h)
}

/// The same pass, over one box of the image. The tile is indexed by absolute x and y, so a box is
/// pixel-for-pixel what the full pass does inside it; the caller is responsible for the box holding
/// every pixel the pass could change.
pub fn tooth_rect(px: &mut [f32], w: usize, h: usize, kind: &str, tex_k: f64, x0: usize, y0: usize, x1: usize, y1: usize) {
    let Some(t) = tile(kind) else { return };
    let n = TILE as i64;
    for y in y0..y1.min(h) {
        for x in x0..x1.min(w) {
            let lx = (((x as f64 / tex_k).floor() as i64) % n + n) % n;
            let ly = (((y as f64 / tex_k).floor() as i64) % n + n) % n;
            let a = t[((ly * n + lx) * 4 + 3) as usize] as f32 / 255.0;
            if a >= 1.0 { continue; }
            let i = (y * w + x) * 4;
            for c in 0..4 { px[i + c] *= a; }
        }
    }
}

/// Colour multiplied by a tile's luminance sheet: the paper the frame is printed on. Alpha is left
/// alone, because an opaque sheet cannot make the frame translucent.
pub fn paper(px: &mut [f32], w: usize, h: usize, kind: &str, opacity: f64) {
    let Some(t) = tile(kind) else { return };
    let n = TILE as i64;
    for y in 0..h {
        for x in 0..w {
            let lx = (x as i64) % n;
            let ly = (y as i64) % n;
            let g = t[((ly * n + lx) * 4) as usize] as f32 / 255.0;
            let i = (y * w + x) * 4;
            let a = px[i + 3];
            if a <= 0.0 { continue; }
            for c in 0..3 {
                let straight = px[i + c] / a;
                let lit = straight + (straight * g - straight) * opacity as f32;
                px[i + c] = lit * a;
            }
        }
    }
}

/// The engine's soften: halve the region `steps` times, double it back, write it in place. `steps`
/// comes from the radius the way the engine derives it.
pub fn soften(px: &mut [f32], w: usize, h: usize, radius: f64) {
    if radius <= 0.0 { return; }
    let steps = (2.0f64.max(radius * SCALE * 1.6).log2().round().max(1.0)) as usize;
    let mut cur: Vec<f32> = px.to_vec();
    let mut cw = w;
    let mut ch = h;
    let mut sizes = vec![(cw, ch)];
    for _ in 0..steps {
        let nw = ((cw + 1) / 2).max(1);
        let nh = ((ch + 1) / 2).max(1);
        cur = down2(&cur, cw, ch, nw, nh);
        sizes.push((nw, nh));
        cw = nw;
        ch = nh;
    }
    for i in (1..sizes.len()).rev() {
        let (dw, dh) = sizes[i - 1];
        cur = up(&cur, cw, ch, dw, dh);
        cw = dw;
        ch = dh;
    }
    px.copy_from_slice(&cur);
}

/// The engine's `down2` is `up`: a 2:1 box and the quantised bilinear agree on integers.
fn down2(src: &[f32], w: usize, h: usize, nw: usize, nh: usize) -> Vec<f32> { up(src, w, h, nw, nh) }

/// Chrome's bilinear quantises the second tap's weight to k/16 and floors the sum; the engine's soften
/// is that bilinear, so this is what the picture is, not a tolerance. (board.rs `up`, NOTES 2026-12-09.)
fn up(src: &[f32], w: usize, h: usize, nw: usize, nh: usize) -> Vec<f32> {
    let mut out = vec![0f32; nw * nh * 4];
    let sx = w as f32 / nw as f32;
    let sy = h as f32 / nh as f32;
    for y in 0..nh {
        let fy = ((y as f32 + 0.5) * sy - 0.5).max(0.0);
        let y0 = fy.floor() as usize;
        let y1 = (y0 + 1).min(h - 1);
        let wy = fy - y0 as f32;
        for x in 0..nw {
            let fx = ((x as f32 + 0.5) * sx - 0.5).max(0.0);
            let x0 = fx.floor() as usize;
            let x1 = (x0 + 1).min(w - 1);
            let wx = fx - x0 as f32;
            let kx = (wx * 16.0) as u32;
            let ky = (wy * 16.0) as u32;
            let (ix, iy) = (16 - kx, 16 - ky);
            let o = (y * nw + x) * 4;
            for c in 0..4 {
                let p00 = (src[(y0 * w + x0) * 4 + c] * 255.0).round() as u32;
                let p10 = (src[(y0 * w + x1) * 4 + c] * 255.0).round() as u32;
                let p01 = (src[(y1 * w + x0) * 4 + c] * 255.0).round() as u32;
                let p11 = (src[(y1 * w + x1) * 4 + c] * 255.0).round() as u32;
                let acc = p00 * ix * iy + p10 * kx * iy + p01 * ix * ky + p11 * kx * ky;
                out[o + c] = ((acc >> 8).min(255) as f32) / 255.0;
            }
        }
    }
    out
}

/// A proof sheet: each pass alone, then all of them together, so a regression shows as a picture.
pub fn prove(w: usize, h: usize) -> Vec<u8> {
    use crate::canvas::{Canvas, Face, Paint, Path};
    let mut c = Canvas::new(w, h);
    c.clear([0.98, 0.97, 0.95, 1.0]);
    let cols = 3usize;
    let cell_w = w / cols;
    let cell_h = (h - 90) / 2;
    let labels = ["tile tooth", "paper", "noise", "soften", "tooth + paper", "all five"];
    for (i, label) in labels.iter().enumerate() {
        let (cx, cy) = (i % cols, i / cols);
        let (ox, oy) = (cx * cell_w + 12, cy * cell_h + 70);
        let (pw, ph) = (cell_w - 24, cell_h - 24);
        // draw the panel on its own canvas so a pass can work on that buffer alone
        let mut p = Canvas::new(pw, ph);
        p.clear([0.12, 0.12, 0.14, 1.0]);
        p.fill(&Path::circle(pw as f32 * 0.5, ph as f32 * 0.55, (pw.min(ph) as f32) * 0.32),
               &Paint::linear((0.0, 0.0), (0.0, ph as f32), vec![[0.95, 0.72, 0.2, 1.0], [0.9, 0.35, 0.25, 1.0]]));
        p.fill(&Path::rect(10.0, ph as f32 - 40.0, pw as f32 - 20.0, 30.0), &Paint::solid([0.3, 0.55, 0.85, 1.0]));
        match *label {
            "tile tooth" => tooth(p.pixels_mut(), pw, ph, "pencilTooth", 1.0),
            "paper" => paper(p.pixels_mut(), pw, ph, "coldpress", 0.75),
            "noise" => {
                let n = noise(21, 0.75, 3, pw, ph);
                let px = p.pixels_mut();
                for i in 0..pw * ph {
                    let g = 0.55 + (n[i] - 0.5) * 0.9;
                    for ch in 0..3 { px[i * 4 + ch] *= g.clamp(0.0, 2.0); }
                }
            }
            "soften" => soften(p.pixels_mut(), pw, ph, 6.0),
            "tooth + paper" => { tooth(p.pixels_mut(), pw, ph, "draftTooth", 1.0); paper(p.pixels_mut(), pw, ph, "paper", 0.7); }
            _ => {
                tooth(p.pixels_mut(), pw, ph, "pencilTooth", 1.0);
                paper(p.pixels_mut(), pw, ph, "coldpress", 0.6);
                soften(p.pixels_mut(), pw, ph, 1.5);
                let n = noise(37, 0.0065, 4, pw, ph);
                let px = p.pixels_mut();
                for i in 0..pw * ph {
                    let g = 0.75 + (n[i] - 0.5) * 0.5;
                    for ch in 0..3 { px[i * 4 + ch] *= g.clamp(0.0, 2.0); }
                }
            }
        }
        p.compose_at(&mut c, ox as f32, oy as f32);
        c.text(Face::SansBold, 20.0, ox as f32 + 8.0, oy as f32 - 12.0, label, &Paint::solid([0.18, 0.2, 0.24, 1.0]));
    }
    let mut rgb = vec![0u8; w * h * 3];
    c.compose_into(&mut rgb);
    rgb
}
