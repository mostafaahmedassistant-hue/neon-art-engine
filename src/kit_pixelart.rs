// PIXEL ART KIT, ported from art-engine 0.18.0 src/canvas-core/pixelArtKit.ts (105 lines).
// A palette-indexed grid that RECORDS every pixel an artist lays, in order, so the finished picture
// and the process that made it come from the same list. A draft is a list of ops (cell index,
// palette index) grouped into strokes; a stroke belongs to a pass. `replay(n)` gives the grid after
// the first n ops. `blit` paints a grid as whole cells: integer cell size, integer offsets, one
// fillRect per horizontal run, so every device pixel is exactly one palette colour.
//
// No divergence: the TypeScript binds to a bare Ctx and this is plain integer geometry.
use crate::canvas::{Canvas, Paint, Path, Rgba};
use crate::gallery::hex;

pub const KIT: &str = "pixelart";
pub fn plates() -> usize { 1 }
pub fn manifest() -> &'static [(&'static str, &'static str)] {
    &[("PixelDraft", "the recording grid: px/rect/line, strokes, passes"),
      ("cover", "cells whose centre is inside a polygon"), ("bayer/dith", "2x2 ordered dither"),
      ("limb", "thick polyline -> closed polygon"), ("cleanMask", "remove nubs, fill notches"),
      ("celPlan", "cels per stroke by kind and size"), ("blit", "whole cells, one fillRect per run")]
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind { Fill, Pencil, Cluster }

#[derive(Clone, Copy)]
pub struct Stroke { pub pass: usize, pub kind: Kind, pub a: usize, pub b: usize }

pub struct PixelDraft {
    pub g: usize,
    pub h: usize,
    pub buf: Vec<u8>,
    pub ops: Vec<u32>,
    pub strokes: Vec<Stroke>,
    pass: usize,
    open: Option<Stroke>,
}

impl PixelDraft {
    pub fn new(g: usize, h: usize, ground: u8) -> Self {
        PixelDraft { g, h, buf: vec![ground; g * h], ops: Vec::new(), strokes: Vec::new(), pass: 0, open: None }
    }
    pub fn set_pass(&mut self, p: usize) { self.end(); self.pass = p; }
    pub fn begin(&mut self, kind: Kind) { self.end(); self.open = Some(Stroke { pass: self.pass, kind, a: self.ops.len(), b: self.ops.len() }); }
    pub fn end(&mut self) {
        if let Some(mut s) = self.open.take() {
            s.b = self.ops.len();
            if s.b > s.a { self.strokes.push(s); }
        }
    }
    pub fn get(&self, x: i64, y: i64) -> i32 {
        if x < 0 || y < 0 || x >= self.g as i64 || y >= self.h as i64 { -1 } else { self.buf[y as usize * self.g + x as usize] as i32 }
    }
    pub fn px(&mut self, x: f64, y: f64, c: u8) {
        let (x, y) = (x.round(), y.round());
        if x < 0.0 || y < 0.0 || x >= self.g as f64 || y >= self.h as f64 { return; }
        let i = y as usize * self.g + x as usize;
        if self.buf[i] == c { return; } // an invisible op is not a mark
        self.buf[i] = c;
        self.ops.push(i as u32 * 16 + c as u32);
    }
    pub fn rect(&mut self, x0: f64, y0: f64, w: f64, h: f64, c: u8) {
        let mut y = y0;
        while y < y0 + h { let mut x = x0; while x < x0 + w { self.px(x, y, c); x += 1.0; } y += 1.0; }
    }
    /// Bresenham: one pixel per step on the major axis, never a double
    pub fn line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, c: u8) {
        let (mut x0, mut y0, x1, y1) = (x0.round() as i64, y0.round() as i64, x1.round() as i64, y1.round() as i64);
        let dx = (x1 - x0).abs();
        let dy = -(y1 - y0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut e = dx + dy;
        loop {
            self.px(x0 as f64, y0 as f64, c);
            if x0 == x1 && y0 == y1 { break; }
            let e2 = 2 * e;
            if e2 >= dy { e += dy; x0 += sx; }
            if e2 <= dx { e += dx; y0 += sy; }
        }
    }
    /// cells whose centre is inside the polygon (even-odd), row by row
    pub fn cover(pts: &[[f64; 2]], g: usize, h: usize) -> Vec<usize> {
        let mut out = Vec::new();
        for y in 0..h {
            let yc = y as f64 + 0.5;
            let mut xs: Vec<f64> = Vec::new();
            for i in 0..pts.len() {
                let (x0, y0) = (pts[i][0], pts[i][1]);
                let (x1, y1) = (pts[(i + 1) % pts.len()][0], pts[(i + 1) % pts.len()][1]);
                if (y0 <= yc) != (y1 <= yc) { xs.push(x0 + ((yc - y0) / (y1 - y0)) * (x1 - x0)); }
            }
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let mut k = 0;
            while k + 1 < xs.len() {
                let a = ((xs[k] - 0.5).ceil().max(0.0)) as usize;
                let b = ((xs[k + 1] - 0.5).floor().min(g as f64 - 1.0)) as i64;
                let mut x = a;
                while (x as i64) <= b { out.push(y * g + x); x += 1; }
                k += 2;
            }
        }
        out
    }
    pub const BAYER: [[u8; 2]; 2] = [[0, 2], [3, 1]];
    pub fn dith(x: usize, y: usize, level: u8) -> bool { PixelDraft::BAYER[y & 1][x & 1] < level }
}

/// thick polyline -> closed polygon (a limb, a stem, a tail), radius tapering r0 -> r1
pub fn limb(pts: &[[f64; 2]], r0: f64, r1: f64) -> Vec<[f64; 2]> {
    let mut l: Vec<[f64; 2]> = Vec::new();
    let mut r: Vec<[f64; 2]> = Vec::new();
    for i in 0..pts.len() {
        let p = pts[i];
        let a = pts[i.saturating_sub(1)];
        let b = pts[(i + 1).min(pts.len() - 1)];
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = dx.hypot(dy);
        let len = if len == 0.0 { 1.0 } else { len };
        let rr = r0 + ((r1 - r0) * i as f64) / (pts.len() - 1).max(1) as f64;
        l.push([p[0] - (dy / len) * rr, p[1] + (dx / len) * rr]);
        r.push([p[0] + (dy / len) * rr, p[1] - (dx / len) * rr]);
    }
    r.reverse();
    l.extend(r);
    l
}

/// remove one-cell nubs and fill one-cell notches, repeated to rest
pub fn clean_mask(m: &[u8], g: usize, h: usize) -> Vec<u8> {
    let mut o = m.to_vec();
    let at = |o: &Vec<u8>, x: i64, y: i64| -> u8 {
        if x < 0 || y < 0 || x >= g as i64 || y >= h as i64 { 0 } else { o[y as usize * g + x as usize] }
    };
    let mut changed = true;
    let mut pass = 0;
    while changed && pass < 6 {
        changed = false;
        for y in 0..h {
            for x in 0..g {
                let n = at(&o, x as i64 - 1, y as i64) + at(&o, x as i64 + 1, y as i64)
                    + at(&o, x as i64, y as i64 - 1) + at(&o, x as i64, y as i64 + 1);
                let i = y * g + x;
                if o[i] != 0 && n <= 1 { o[i] = 0; changed = true; }
                else if o[i] == 0 && n >= 3 { o[i] = 1; changed = true; }
            }
        }
        pass += 1;
    }
    o
}

/// every stroke gets a number of cels by its kind and size, passes get their budget, a beat of rest
/// sits between passes. Returns ops-applied per cel (monotone, ends at ops.len()).
pub fn cel_plan(d: &PixelDraft, budgets: &[usize], rest: usize) -> Vec<usize> {
    let mut plan = vec![0usize];
    for (p, budget) in budgets.iter().enumerate() {
        let ss: Vec<&Stroke> = d.strokes.iter().filter(|s| s.pass == p).collect();
        if ss.is_empty() { continue; }
        let w: Vec<f64> = ss.iter().map(|s| match s.kind {
            Kind::Fill => 1.0,
            Kind::Cluster => 1.0 + ((s.b - s.a) as f64).sqrt() * 0.35,
            Kind::Pencil => 1.0 + ((s.b - s.a) as f64).sqrt() * 0.8,
        }).collect();
        let sw: f64 = w.iter().sum();
        for (k, s) in ss.iter().enumerate() {
            let cels = (((*budget as f64 * w[k]) / sw).round() as usize).max(1);
            for c in 1..=cels {
                plan.push(s.a + (((s.b - s.a) * c) as f64 / cels as f64).round() as usize);
            }
        }
        for _ in 0..rest { let last = *plan.last().unwrap(); plan.push(last); }
    }
    plan
}

fn rgba(c: &str) -> Rgba { let v = hex(c); [v[0] as f32 / 255.0, v[1] as f32 / 255.0, v[2] as f32 / 255.0, 1.0] }

/// Paint an indexed grid as whole cells, one fillRect per horizontal run. cell = integer device px.
pub fn blit(c: &mut Canvas, buf: &[u8], g: usize, h: usize, palette: &[&str], dev_w: usize, dev_h: usize, letterbox: &str) {
    let cell = ((dev_w as f64 / g as f64).min(dev_h as f64 / h as f64)).floor().max(1.0);
    let ox = ((dev_w as f64 - cell * g as f64) / 2.0).floor();
    let oy = ((dev_h as f64 - cell * h as f64) / 2.0).floor();
    let bg = Path::rect(0.0, 0.0, dev_w as f32, dev_h as f32);
    c.fill(&bg, &Paint::solid(rgba(letterbox)));
    for y in 0..h {
        let mut x = 0;
        while x < g {
            let col = buf[y * g + x];
            let mut e = x + 1;
            while e < g && buf[y * g + e] == col { e += 1; }
            let r = Path::rect((ox + x as f64 * cell) as f32, (oy + y as f64 * cell) as f32, ((e - x) as f64 * cell) as f32, cell as f32);
            c.fill(&r, &Paint::solid(rgba(palette[col as usize])));
            x = e;
        }
    }
}

/// THE DRIVER PLATE: what harness/pixelart/plate.ts draws. 720x1280, a 36x64 grid.
pub fn plate(w: usize, h: usize, t: f32, probe: bool) -> Vec<u8> {
    const G: usize = 36;
    const HH: usize = 64;
    let palette = ["#12161d", "#2b3a4a", "#4a6d8c", "#8fb8d4", "#e8e2d0", "#d94f3d", "#f2b134", "#3f8f5a"];
    let mut d = PixelDraft::new(G, HH, 0);
    // pass 0: block the silhouette with a limb and a rect
    d.set_pass(0);
    d.begin(Kind::Fill);
    d.rect(0.0, 0.0, G as f64, HH as f64, 1); // the ground band: the whole grid is painted
    let limb_pts = [[10.0, 46.0], [12.0, 34.0], [15.0, 24.0], [18.0, 16.0]];
    for i in PixelDraft::cover(&limb(&limb_pts, 4.0, 1.5), G, HH) { d.px((i % G) as f64, (i / G) as f64, 2); }
    d.rect(16.0, 10.0, 10.0, 10.0, 4);
    d.end();
    // pass 1: cleanup + shading
    d.set_pass(1);
    d.begin(Kind::Pencil);
    d.line(18.0, 12.0, 24.0, 18.0, 3);
    d.line(18.0, 16.0, 24.0, 12.0, 1);
    d.end();
    d.begin(Kind::Cluster);
    for y in 40..56 { for x in 6..14 { if PixelDraft::dith(x, y, 2) { d.px(x as f64, y as f64, 1); } } }
    d.end();
    // pass 2: highlights
    d.set_pass(2);
    d.begin(Kind::Pencil);
    d.line(17.0, 11.0, 21.0, 11.0, 6);
    d.line(8.0, 44.0, 10.0, 40.0, 7);
    d.end();
    d.end();
    let plan = cel_plan(&d, &[6, 5, 4], 2);
    // replay the plan to the last cel: the finished picture, through the same list
    let mut buf = vec![0u8; G * HH];
    for op in d.ops.iter().take(*plan.last().unwrap()) {
        let i = (op / 16) as usize;
        let c = (op % 16) as u8;
        buf[i] = c;
    }
    let s = w as f64 / 720.0;
    let mut c = Canvas::new(w, h);
    c.scale(s as f32, s as f32);
    blit(&mut c, &buf, G, HH, &palette, 720, 1280, "#0b0e12");
    let _ = (t, probe);
    let mut rgb = vec![255u8; w * h * 3];
    c.compose_into(&mut rgb);
    rgb
}
