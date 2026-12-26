//! A 2D drawing layer for the style files.
//!
//! The 3D stages draw through the wgpu scene graph. The four 2D styles (cutaway's HUD, sticker,
//! productui, board) draw like a canvas: paths, fills, gradients, strokes, text, images, transforms
//! and clipping. This module is that canvas, and it is the only thing a style file needs to know:
//! it never touches the renderer, the pipelines or the frame buffer.
//!
//! The API is deliberately the set the four styles actually call, taken from the Dec 10 port
//! (`board.rs`, `sticker.rs`, `productui.rs`, `cutaway.rs`), not a general 2D library.
//!
//!     let mut c = Canvas::new(720, 1280);
//!     c.clear(SKY);
//!     c.save(); c.translate(40.0, 90.0); c.scale(1.2, 1.2);
//!     let mut p = Path::new();
//!     p.move_to(0.0, 0.0); p.line_to(100.0, 0.0); p.quad_to(120.0, 0.0, 120.0, 20.0); p.close();
//!     c.fill(&p, &Paint::linear((0.0, 0.0), (0.0, 120.0), [WHITE, INK]));
//!     c.stroke(&p, 3.0, &Paint::solid(INK));
//!     c.text(Face::SansBold, 48.0, 40.0, 300.0, "hello", &Paint::solid(INK));
//!     c.restore();
//!     c.set_dash(&[16.0, 10.0], 0.0);    // dash the following strokes
//!     c.push_group(0.4); ... c.pop_group();   // a <g opacity> group
//!     c.draw_image("art.png", 40.0, 900.0, 220.0, 130.0, true);
//!     c.compose_into(&mut rgb);          // blend the canvas over the frame
//!
//! Coordinates are pixels with the origin top-left, y down, like the engine's canvas.
//! Colours are sRGB 0..1 with straight alpha; the canvas stores premultiplied internally.

use std::sync::OnceLock;

pub type Rgba = [f32; 4];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat {
    /// a b c d e f, the same six numbers a canvas context takes: x' = a*x + c*y + e
    m: [f32; 6],
}

impl Mat {
    pub const IDENTITY: Mat = Mat { m: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] };
    pub fn translate(x: f32, y: f32) -> Mat { Mat { m: [1.0, 0.0, 0.0, 1.0, x, y] } }
    /// A 2x3 affine from its six numbers, in the order a canvas `setTransform(a,b,c,d,e,f)` takes
    /// them. The craft agent's brand kit builds its part matrices this way; this is the one copy.
    pub fn affine(a: f32, b: f32, c: f32, d: f32, e: f32, f: f32) -> Mat { Mat { m: [a, b, c, d, e, f] } }
    pub fn scale(x: f32, y: f32) -> Mat { Mat { m: [x, 0.0, 0.0, y, 0.0, 0.0] } }
    pub fn rotate(rad: f32) -> Mat {
        let (s, c) = rad.sin_cos();
        Mat { m: [c, s, -s, c, 0.0, 0.0] }
    }
    /// self * other: other is applied first, which is what a canvas `transform` does.
    pub fn mul(self, o: Mat) -> Mat {
        let a = self.m;
        let b = o.m;
        Mat { m: [
            a[0] * b[0] + a[2] * b[1],
            a[1] * b[0] + a[3] * b[1],
            a[0] * b[2] + a[2] * b[3],
            a[1] * b[2] + a[3] * b[3],
            a[0] * b[4] + a[2] * b[5] + a[4],
            a[1] * b[4] + a[3] * b[5] + a[5],
        ] }
    }
    pub fn apply(self, x: f32, y: f32) -> (f32, f32) {
        (self.m[0] * x + self.m[2] * y + self.m[4], self.m[1] * x + self.m[3] * y + self.m[5])
    }
    /// The inverse of a 2x3 affine, or IDENTITY when the determinant is near zero (a collapsed
    /// transform, which a canvas draws nothing through anyway).
    pub fn inverse(self) -> Mat {
        let m = self.m;
        let det = m[0] * m[3] - m[1] * m[2];
        if det.abs() < 1e-12 { return Mat::IDENTITY; }
        let id = 1.0 / det;
        Mat { m: [
            m[3] * id,
            -m[1] * id,
            -m[2] * id,
            m[0] * id,
            (m[2] * m[5] - m[3] * m[4]) * id,
            (m[1] * m[4] - m[0] * m[5]) * id,
        ] }
    }
    /// How much the transform scales a length, for a stroke width or a flattening tolerance.
    fn scale_hint(self) -> f32 {
        let sx = (self.m[0] * self.m[0] + self.m[1] * self.m[1]).sqrt();
        let sy = (self.m[2] * self.m[2] + self.m[3] * self.m[3]).sqrt();
        (sx + sy) * 0.5
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum FillRule { NonZero, EvenOdd }

#[derive(Clone)]
pub enum Paint {
    Solid(Rgba),
    /// Two-point linear gradient, colours interpolated in sRGB like a canvas does.
    Linear { from: (f32, f32), to: (f32, f32), stops: Vec<(f32, Rgba)> },
    Radial { at: (f32, f32), r0: f32, r1: f32, stops: Vec<(f32, Rgba)> },
    /// Two circles, the engine's `createRadialGradient(x0,y0,r0,x1,y1,r1)`: the colour at a point is
    /// the t where the circle C(t) = C0 + t(C1 - C0), radius R(t) = r0 + t(r1 - r0), passes through it.
    Radial2 { c0: (f32, f32), r0: f32, c1: (f32, f32), r1: f32, stops: Vec<(f32, Rgba)> },
}

impl Paint {
    pub fn solid(c: Rgba) -> Paint { Paint::Solid(c) }
    pub fn linear(from: (f32, f32), to: (f32, f32), stops: Vec<Rgba>) -> Paint {
        let n = stops.len().max(2) - 1;
        Paint::Linear { from, to, stops: stops.into_iter().enumerate().map(|(i, c)| (i as f32 / n as f32, c)).collect() }
    }
    pub fn radial(at: (f32, f32), r0: f32, r1: f32, stops: Vec<Rgba>) -> Paint {
        let n = stops.len().max(2) - 1;
        Paint::Radial { at, r0, r1, stops: stops.into_iter().enumerate().map(|(i, c)| (i as f32 / n as f32, c)).collect() }
    }
    /// The colour at a point in the fill's USER space (the space the path was written in), used by
    /// the rasteriser, which maps each canvas pixel back through the inverse CTM first.
    fn at(&self, x: f32, y: f32) -> Rgba {
        match self {
            Paint::Solid(c) => *c,
            Paint::Linear { from, to, stops } => {
                let (dx, dy) = (to.0 - from.0, to.1 - from.1);
                let len2 = (dx * dx + dy * dy).max(1e-6);
                let t = (((x - from.0) * dx + (y - from.1) * dy) / len2).clamp(0.0, 1.0);
                ramp(stops, t)
            }
            Paint::Radial { at, r0, r1, stops } => {
                let d = ((x - at.0).powi(2) + (y - at.1).powi(2)).sqrt();
                let t = ((d - r0) / (r1 - r0).max(1e-6)).clamp(0.0, 1.0);
                ramp(stops, t)
            }
            Paint::Radial2 { c0, r0, c1, r1, stops } => {
                // |P - C(t)| = R(t), squared: t^2(A - dr^2) - 2t(d.D + r0 dr) + (d.d - r0^2) = 0
                let (dx, dy) = (c1.0 - c0.0, c1.1 - c0.1);
                let (px, py) = (x - c0.0, y - c0.1);
                let dr = r1 - r0;
                let a = dx * dx + dy * dy - dr * dr;
                let b = -2.0 * (px * dx + py * dy + r0 * dr);
                let c = px * px + py * py - r0 * r0;
                let t = if a.abs() < 1e-6 {
                    if b.abs() < 1e-9 { 0.0 } else { -c / b }
                } else {
                    let disc = b * b - 4.0 * a * c;
                    if disc < 0.0 { 0.0 } else {
                        let sq = disc.sqrt();
                        let (t1, t2) = ((-b - sq) / (2.0 * a), (-b + sq) / (2.0 * a));
                        let lo = t1.min(t2);
                        if lo >= 0.0 { lo } else { t1.max(t2) }
                    }
                };
                ramp(stops, t.clamp(0.0, 1.0))
            }
        }
    }
}

fn overlay(src: f32, dst: f32) -> f32 {
    if dst <= 0.5 { 2.0 * src * dst } else { 1.0 - 2.0 * (1.0 - src) * (1.0 - dst) }
}

fn ramp(stops: &[(f32, Rgba)], t: f32) -> Rgba {
    if stops.is_empty() { return [0.0, 0.0, 0.0, 1.0]; }
    if t <= stops[0].0 { return stops[0].1; }
    for w in stops.windows(2) {
        let (t0, c0) = w[0];
        let (t1, c1) = w[1];
        if t <= t1 {
            let k = ((t - t0) / (t1 - t0).max(1e-6)).clamp(0.0, 1.0);
            // STRAIGHT sRGB interpolation, not premultiplied. This used to interpolate premultiplied
            // on the strength of the CSS gradient wording, which is wrong for a canvas: measured
            // against Chrome's own 2D canvas (harness/radial, the three-stop cases E/F/G/H), the
            // premultiplied ramp is 15/255 too dark in the middle of a segment and the straight one
            // lands within 1/255. Two opaque stops cannot tell the two apart, which is why this hid
            // behind a two-stop test.
            let a = c0[3] + (c1[3] - c0[3]) * k;
            if a <= 1e-6 { return [0.0, 0.0, 0.0, 0.0]; }
            let mix = |i: usize| c0[i] + (c1[i] - c0[i]) * k;
            return [mix(0), mix(1), mix(2), a];
        }
    }
    stops[stops.len() - 1].1
}

/// A path in canvas space, flattened as it is built: the styles draw curves and glyph outlines, and
/// every fill below is a polygon, so the curve is resolved once at build time.
#[derive(Clone, Default)]
pub struct Path {
    /// one entry per subpath: the points, already flattened
    pub subpaths: Vec<Vec<(f32, f32)>>,
}

impl Path {
    pub fn new() -> Path { Path { subpaths: Vec::new() } }
    pub fn is_empty(&self) -> bool { self.subpaths.iter().all(|s| s.len() < 3) }

    pub fn move_to(&mut self, x: f32, y: f32) {
        self.subpaths.push(vec![(x, y)]);
    }
    pub fn line_to(&mut self, x: f32, y: f32) {
        match self.subpaths.last_mut() {
            Some(s) => s.push((x, y)),
            None => self.subpaths.push(vec![(x, y)]),
        }
    }
    pub fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (x0, y0) = match self.subpaths.last().and_then(|s| s.last().copied()) {
            Some(p) => p,
            None => { self.move_to(cx, cy); (cx, cy) }
        };
        for i in 1..=12 {
            let t = i as f32 / 12.0;
            let u = 1.0 - t;
            self.line_to(u * u * x0 + 2.0 * u * t * cx + t * t * x, u * u * y0 + 2.0 * u * t * cy + t * t * y);
        }
    }
    pub fn cubic_to(&mut self, c1x: f32, c1y: f32, c2x: f32, c2y: f32, x: f32, y: f32) {
        let (x0, y0) = match self.subpaths.last().and_then(|s| s.last().copied()) {
            Some(p) => p,
            None => { self.move_to(c1x, c1y); (c1x, c1y) }
        };
        for i in 1..=16 {
            let t = i as f32 / 16.0;
            let u = 1.0 - t;
            let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            self.line_to(a * x0 + b * c1x + c * c2x + d * x, a * y0 + b * c1y + c * c2y + d * y);
        }
    }
    pub fn close(&mut self) {
        if let Some(s) = self.subpaths.last_mut() {
            if s.len() > 1 {
                let first = s[0];
                s.push(first);
            }
        }
    }
    pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Path {
        let mut p = Path::new();
        p.move_to(x, y); p.line_to(x + w, y); p.line_to(x + w, y + h); p.line_to(x, y + h); p.close();
        p
    }
    pub fn rrect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Path {
        // the radius clamp every style uses: never more than half the shorter side
        let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
        let mut p = Path::new();
        p.move_to(x + r, y);
        p.line_to(x + w - r, y);
        p.quad_to(x + w, y, x + w, y + r);
        p.line_to(x + w, y + h - r);
        p.quad_to(x + w, y + h, x + w - r, y + h);
        p.line_to(x + r, y + h);
        p.quad_to(x, y + h, x, y + h - r);
        p.line_to(x, y + r);
        p.quad_to(x, y, x + r, y);
        p.close();
        p
    }
    pub fn circle(cx: f32, cy: f32, r: f32) -> Path {
        let mut p = Path::new();
        for i in 0..=48 {
            let a = i as f32 / 48.0 * std::f32::consts::TAU;
            let (x, y) = (cx + r * a.cos(), cy + r * a.sin());
            if i == 0 { p.move_to(x, y) } else { p.line_to(x, y) }
        }
        p.close();
        p
    }
    /// Apply a transform to every point, used when a path is built in local space.
    /// Every point through `f`, long edges split first so that a bend can curve them.
    pub fn warped(&self, step: f32, f: impl Fn(f32, f32) -> (f32, f32)) -> Path {
        Path { subpaths: self.subpaths.iter().map(|s| {
            let mut out = Vec::new();
            for (i, p) in s.iter().enumerate() {
                if i > 0 {
                    let q = s[i - 1];
                    let n = (((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).sqrt() / step).ceil().max(1.0) as usize;
                    for k in 1..n { let u = k as f32 / n as f32; out.push(f(q.0 + (p.0 - q.0) * u, q.1 + (p.1 - q.1) * u)); }
                }
                out.push(f(p.0, p.1));
            }
            out
        }).collect() }
    }
    pub fn transformed(&self, m: Mat) -> Path {
        Path { subpaths: self.subpaths.iter().map(|s| s.iter().map(|(x, y)| m.apply(*x, *y)).collect()).collect() }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Face { SansBold, SansRegular, MonoMedium, SerifBoldItalic }

impl Face {
    fn file(self) -> &'static str {
        match self {
            Face::SansBold => "plex-sans-bold.glyphs",
            Face::SansRegular => "dejavu-sans.glyphs",
            Face::MonoMedium => "plex-mono-medium.glyphs",
            Face::SerifBoldItalic => "plex-serif-bold-italic.glyphs",
        }
    }
}

/// One glyph: its advance in font units and its outline as subpaths.
struct Glyph { adv: f32, paths: Vec<Vec<(f32, f32)>> }
struct Font { upem: f32, glyphs: std::collections::HashMap<char, Glyph> }

fn fonts() -> &'static std::collections::HashMap<&'static str, Font> {
    static F: OnceLock<std::collections::HashMap<&'static str, Font>> = OnceLock::new();
    F.get_or_init(|| {
        let mut m = std::collections::HashMap::new();
        for f in [Face::SansBold, Face::SansRegular, Face::MonoMedium, Face::SerifBoldItalic] {
            // a missing face is a HARD ERROR: a zero advance draws an empty run and the picture looks
            // finished with empty pills and an empty caption bar, which is the worst failure mode there is
            match load_font(f.file()) {
                Some(font) => { m.insert(f.file(), font); }
                None => panic!("font {:?} is missing from {} (looked for {})", f.file(), assets_dir(), f.file()),
            }
        }
        m
    })
}

/// Where the `.glyphs` faces live. `CUTE3D_FONTS` overrides it; the default is resolved from the
/// RUNNING BINARY, not from a build path, so one binary carries its own type: the exe sits in
/// `<crate>/target/<profile>/`, so the faces are at `<exe>/../../assets/fonts` and, failing that,
/// `assets/fonts` under the working directory. A hardcoded absolute build path meant that without
/// the environment variable every glyph run drew nothing, silently, and two agents measured plates
/// with empty text before anyone noticed.
fn assets_dir() -> String {
    if let Ok(d) = std::env::var("CUTE3D_FONTS") { return d; }
    let mut tried: Vec<String> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for up in ["../../assets/fonts", "../../../assets/fonts", "../assets/fonts"] {
                let p = dir.join(up);
                if p.join("plex-sans-bold.glyphs").exists() { return p.to_string_lossy().to_string(); }
                tried.push(p.to_string_lossy().to_string());
            }
        }
    }
    for cand in ["assets/fonts", "./assets/fonts"] {
        if std::path::Path::new(cand).join("plex-sans-bold.glyphs").exists() { return cand.to_string(); }
        tried.push(cand.to_string());
    }
    panic!("no font directory: looked in {:?} (set CUTE3D_FONTS to the directory holding the .glyphs faces)", tried);
}

fn load_font(name: &str) -> Option<Font> {
    let path = format!("{}/{}", assets_dir(), name);
    let text = std::fs::read_to_string(&path).ok()?;
    let mut upem = 1000.0f32;
    let mut glyphs = std::collections::HashMap::new();
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("upem ") {
            upem = v.trim().parse().unwrap_or(1000.0);
        } else if let Some(rest) = line.strip_prefix("g ") {
            // g <codepoint> <advance> M x y L x y ... Z
            let mut it = rest.split_whitespace();
            let cp: u32 = it.next()?.parse().ok()?;
            let adv: f32 = it.next()?.parse().ok()?;
            let mut paths: Vec<Vec<(f32, f32)>> = Vec::new();
            let mut cur: Vec<(f32, f32)> = Vec::new();
            let mut start = (0.0f32, 0.0f32);
            while let Some(t) = it.next() {
                match t {
                    "M" => { if cur.len() > 1 { paths.push(std::mem::take(&mut cur)); } let x: f32 = it.next()?.parse().ok()?; let y: f32 = it.next()?.parse().ok()?; cur = vec![(x, y)]; start = (x, y); }
                    "L" => { let x: f32 = it.next()?.parse().ok()?; let y: f32 = it.next()?.parse().ok()?; cur.push((x, y)); }
                    "Q" => {
                        let cx: f32 = it.next()?.parse().ok()?; let cy: f32 = it.next()?.parse().ok()?;
                        let x: f32 = it.next()?.parse().ok()?; let y: f32 = it.next()?.parse().ok()?;
                        let (x0, y0) = *cur.last().unwrap_or(&(cx, cy));
                        for i in 1..=10 {
                            let t = i as f32 / 10.0;
                            let u = 1.0 - t;
                            cur.push((u * u * x0 + 2.0 * u * t * cx + t * t * x, u * u * y0 + 2.0 * u * t * cy + t * t * y));
                        }
                    }
                    "C" => {
                        let c1x: f32 = it.next()?.parse().ok()?; let c1y: f32 = it.next()?.parse().ok()?;
                        let c2x: f32 = it.next()?.parse().ok()?; let c2y: f32 = it.next()?.parse().ok()?;
                        let x: f32 = it.next()?.parse().ok()?; let y: f32 = it.next()?.parse().ok()?;
                        let (x0, y0) = *cur.last().unwrap_or(&(c1x, c1y));
                        for i in 1..=14 {
                            let t = i as f32 / 14.0;
                            let u = 1.0 - t;
                            let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
                            cur.push((a * x0 + b * c1x + c * c2x + d * x, a * y0 + b * c1y + c * c2y + d * y));
                        }
                    }
                    "Z" => { if cur.len() > 1 { paths.push(std::mem::take(&mut cur)); } cur = vec![start]; }
                    _ => {}
                }
            }
            if cur.len() > 1 { paths.push(cur); }
            if let Some(ch) = char::from_u32(cp) { glyphs.insert(ch, Glyph { adv, paths }); }
        }
    }
    Some(Font { upem, glyphs })
}

/// The advance width of a string at a size, without drawing it.
pub fn text_width(face: Face, size: f32, s: &str) -> f32 {
    let f = match fonts().get(face.file()) { Some(f) => f, None => return 0.0 };
    s.chars().map(|c| f.glyphs.get(&c).map(|g| g.adv).unwrap_or(f.upem * 0.5)).sum::<f32>() * size / f.upem
}

/// A round join/cap disc for `stroke`, wound the same way as the segment quads.
///
/// The widened quads run `(x0+n, x1+n, x1-n, x0-n)`, which is negative-signed, while `Path::circle`
/// runs the other way: added to the same path and filled NonZero, the disc *subtracted* where it
/// overlapped the quads, so every corner and every curved run of a stroke was notched (the proof
/// frame's zigzag showed it at each vertex). Same direction, same winding, and the join adds.
fn join_disc(cx: f32, cy: f32, r: f32, out: &mut Path) {
    const N: usize = 48;
    let mut pts: Vec<(f32, f32)> = Vec::with_capacity(N + 1);
    for i in 0..=N {
        let a = -(i as f32 / N as f32) * std::f32::consts::TAU;
        pts.push((cx + r * a.cos(), cy + r * a.sin()));
    }
    out.subpaths.push(pts);
}

/// Cut a polyline into the on-runs of a dash pattern, walking it by arc length.
fn dash_runs(pts: &[(f32, f32)], pattern: &[f32], offset: f32) -> Vec<Vec<(f32, f32)>> {
    let total: f32 = pattern.iter().sum();
    if total <= 0.0 { return vec![pts.to_vec()]; }
    let mut runs: Vec<Vec<(f32, f32)>> = Vec::new();
    let mut idx = 0usize;
    let mut left = pattern[0];
    let mut on = true;
    // start the pattern `offset` into the cycle
    let mut skip = offset.rem_euclid(total);
    while skip > 0.0 {
        if skip >= left { skip -= left; idx = (idx + 1) % pattern.len(); left = pattern[idx]; on = !on; }
        else { left -= skip; skip = 0.0; }
    }
    let mut cur: Vec<(f32, f32)> = Vec::new();
    for w2 in pts.windows(2) {
        let (x0, y0) = w2[0];
        let (x1, y1) = w2[1];
        let seg = ((x1 - x0).powi(2) + (y1 - y0).powi(2)).sqrt();
        let mut t = 0.0f32;
        while t < seg {
            let step = left.min(seg - t);
            let (ax, ay) = (x0 + (x1 - x0) * (t / seg), y0 + (y1 - y0) * (t / seg));
            let nt = t + step;
            let (bx, by) = (x0 + (x1 - x0) * (nt / seg), y0 + (y1 - y0) * (nt / seg));
            if on {
                if cur.is_empty() { cur.push((ax, ay)); }
                cur.push((bx, by));
            }
            t = nt;
            left -= step;
            if left <= 1e-6 {
                if on && cur.len() > 1 { runs.push(std::mem::take(&mut cur)); } else { cur.clear(); }
                idx = (idx + 1) % pattern.len();
                left = pattern[idx];
                on = !on;
            }
        }
    }
    if on && cur.len() > 1 { runs.push(cur); }
    runs
}

/// One path edge, with its position in the path's own edge list: the rasteriser sorts equal-x
/// crossings by it, so the winding walk sees them in the order a stable sort leaves them.
#[derive(Clone, Copy)]
struct Edge { x0: f32, y0: f32, x1: f32, y1: f32, idx: u32 }

pub struct Canvas {
    w: usize,
    h: usize,
    /// premultiplied RGBA, row-major
    px: Vec<f32>,
    xf: Mat,
    stack: Vec<(Mat, Option<(f32, f32, f32, f32)>, Vec<f32>, f32, usize, Blend)>,
    clip: Option<(f32, f32, f32, f32)>,
    /// the dash pattern in force, in canvas space; empty means a solid line
    dash: Vec<f32>,
    dash_offset: f32,
    /// group opacity: each entry is the buffer being drawn into and the alpha to composite it with
    groups: Vec<(Vec<f32>, f32)>,
    /// One mark per clip push of EITHER kind: (mask depth, rect clip) as they were before it. The two
    /// clip mechanisms have to unwind together - `clip_rect` used to set a single rect field that only
    /// `restore` could clear, so a caller doing `clip_rect` then `pop_mask` left the rect in force and
    /// every later fill in the plate was confined to it. That stranded window is what put a 40x21
    /// fragment at the canvas origin on the eleventh fill of a scene.
    marks: Vec<(usize, Option<(f32, f32, f32, f32)>)>,
    /// how deep `marks` was at each `save`, so a `restore` drops the clips pushed inside its scope
    mark_base: Vec<usize>,
    /// path clips in force, as coverage masks
    masks: Vec<Vec<f32>>,
    blend: Blend,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blend { Normal, Multiply, Screen, Overlay, Add, DestinationOut }

/// The complete drawing state `save`/`restore` carry, readable through `Canvas::state()`.
#[derive(Clone, Debug, PartialEq)]
pub struct GState {
    pub xf: Mat,
    pub blend: Blend,
    pub clip: Option<(f32, f32, f32, f32)>,
    pub mask_depth: usize,
    pub group_depth: usize,
    pub dash: Vec<f32>,
    pub dash_offset: f32,
}

impl Canvas {
    pub fn new(w: usize, h: usize) -> Canvas {
        Canvas { w, h, px: vec![0.0; w * h * 4], xf: Mat::IDENTITY, stack: Vec::new(), clip: None, dash: Vec::new(), dash_offset: 0.0, groups: Vec::new(), masks: Vec::new(), marks: Vec::new(), mark_base: Vec::new(), blend: Blend::Normal }
    }
    pub fn size(&self) -> (usize, usize) { (self.w, self.h) }

    pub fn clear(&mut self, c: Rgba) {
        for p in self.px.chunks_mut(4) {
            p[0] = c[0] * c[3]; p[1] = c[1] * c[3]; p[2] = c[2] * c[3]; p[3] = c[3];
        }
    }
    /// `save` also records how many path-clip masks were in force, so `restore` can drop the ones
    /// pushed inside the scope. A clip that outlives its `restore` silently clips the rest of the
    /// plate - it cost one agent a plate measuring 6.90 instead of 0.337.
    /// `save` snapshots THE WHOLE DRAWING STATE and `restore` puts all of it back: transform, clip,
    /// dash, the depth of the path-clip mask stack, and the blend mode. Every field a draw can change
    /// belongs here - a field left out leaks into everything drawn after the restore, which has now
    /// cost two separate bugs (a clip that outlived its scope, and a multiply blend that leaked into
    /// every later stage of a style). When this struct gains a field a draw can change, add it here.
    pub fn save(&mut self) {
        self.stack.push((self.xf, self.clip, self.dash.clone(), self.dash_offset, self.masks.len(), self.blend));
        self.mark_base.push(self.marks.len());
    }
    /// The drawing state this canvas is in, for READING. A harness can assert that a plate left the
    /// canvas exactly as it found it - same blend, same clip, same mask depth - which is the check
    /// that would have caught the three state leaks (clip masks, blend mode) automatically instead of
    /// one agent finding each. The set of fields here is the set `save` snapshots.
    pub fn state(&self) -> GState {
        GState {
            xf: self.xf,
            blend: self.blend,
            clip: self.clip,
            mask_depth: self.masks.len(),
            group_depth: self.groups.len(),
            dash: self.dash.clone(),
            dash_offset: self.dash_offset,
        }
    }

    pub fn restore(&mut self) {
        if let Some((m, c, d, o, n, b)) = self.stack.pop() {
            self.xf = m; self.clip = c; self.dash = d; self.dash_offset = o;
            self.masks.truncate(n);
            // a clip pushed inside the scope must not outlive it, whichever mechanism pushed it
            if let Some(base) = self.mark_base.pop() { self.marks.truncate(base); }
            self.blend = b;
        }
    }

    /// Dash the following strokes: `pattern` alternates on/off lengths, `offset` shifts the phase.
    /// An empty pattern (or `clear_dash`) returns to a solid line.
    pub fn set_dash(&mut self, pattern: &[f32], offset: f32) {
        self.dash = pattern.iter().copied().filter(|v| *v > 0.0).collect();
        self.dash_offset = offset;
    }
    pub fn clear_dash(&mut self) { self.dash.clear(); self.dash_offset = 0.0; }

    /// How following draws combine with what is under them.
    pub fn set_blend(&mut self, b: Blend) { self.blend = b; }

    /// Blur the whole canvas: three box passes, which is a Gaussian to within a few percent and is
    /// what a canvas `filter: blur()` looks like at these radii.
    pub fn blur(&mut self, radius: f32) {
        let r = radius.max(0.0);
        if r < 0.5 { return; }
        let k = (r * 0.5).round().max(1.0) as usize;
        for _ in 0..3 { self.box_blur(k); }
    }

    fn box_blur(&mut self, k: usize) {
        let (w, h) = (self.w, self.h);
        let mut tmp = vec![0f32; w * h * 4];
        for y in 0..h {
            for c in 0..4 {
                let mut acc = 0.0;
                for x in 0..(k.min(w)) { acc += self.px[(y * w + x) * 4 + c]; }
                for x in 0..w {
                    let lo = x.saturating_sub(k);
                    let hi = (x + k).min(w - 1);
                    if x > 0 { acc += self.px[(y * w + hi) * 4 + c]; }
                    if x > k { acc -= self.px[(y * w + (lo - 1)) * 4 + c]; }
                    let n = (hi - lo + 1) as f32;
                    tmp[(y * w + x) * 4 + c] = acc / n;
                }
            }
        }
        for x in 0..w {
            for c in 0..4 {
                let mut acc = 0.0;
                for y in 0..(k.min(h)) { acc += tmp[(y * w + x) * 4 + c]; }
                for y in 0..h {
                    let lo = y.saturating_sub(k);
                    let hi = (y + k).min(h - 1);
                    if y > 0 { acc += tmp[(hi * w + x) * 4 + c]; }
                    if y > k { acc -= tmp[((lo - 1) * w + x) * 4 + c]; }
                    let n = (hi - lo + 1) as f32;
                    self.px[(y * w + x) * 4 + c] = acc / n;
                }
            }
        }
    }

    /// The same blur, restricted to the rows and columns a box covers. It is exact rather than
    /// approximate: a row outside the box is all zeros, so the horizontal pass on it writes zeros, and
    /// a column outside the box is all zeros for the same reason. The accumulator inside the passes is
    /// still started at the canvas origin, exactly as the full pass starts it, so the clamping and the
    /// running-sum behaviour are unchanged.
    pub fn blur_rect(&mut self, radius: f32, x0: usize, y0: usize, x1: usize, y1: usize) {
        let r = radius.max(0.0);
        if r < 0.5 { return; }
        let k = (r * 0.5).round().max(1.0) as usize;
        for _ in 0..3 { self.box_blur_rect(k, x0, y0, x1, y1); }
    }

    fn box_blur_rect(&mut self, k: usize, x0: usize, y0: usize, x1: usize, y1: usize) {
        let (w, h) = (self.w, self.h);
        let (x0, y0) = (x0.min(w), y0.min(h));
        let (x1, y1) = (x1.min(w), y1.min(h));
        if x1 <= x0 || y1 <= y0 { return; }
        let mut tmp = vec![0f32; w * h * 4];
        // horizontal: only the box's rows; every column of them, with the accumulator started at 0
        for y in y0..y1 {
            for c in 0..4 {
                let mut acc = 0.0;
                for x in 0..(k.min(w)) { acc += self.px[(y * w + x) * 4 + c]; }
                for x in 0..w {
                    let lo = x.saturating_sub(k);
                    let hi = (x + k).min(w - 1);
                    if x > 0 { acc += self.px[(y * w + hi) * 4 + c]; }
                    if x > k { acc -= self.px[(y * w + (lo - 1)) * 4 + c]; }
                    let n = (hi - lo + 1) as f32;
                    tmp[(y * w + x) * 4 + c] = acc / n;
                }
            }
        }
        // vertical: only the box's columns; every row of them, accumulator started at 0
        for x in x0..x1 {
            for c in 0..4 {
                let mut acc = 0.0;
                for y in 0..(k.min(h)) { acc += tmp[(y * w + x) * 4 + c]; }
                for y in 0..h {
                    let lo = y.saturating_sub(k);
                    let hi = (y + k).min(h - 1);
                    if y > 0 { acc += tmp[(hi * w + x) * 4 + c]; }
                    if y > k { acc -= tmp[((lo - 1) * w + x) * 4 + c]; }
                    let n = (hi - lo + 1) as f32;
                    self.px[(y * w + x) * 4 + c] = acc / n;
                }
            }
        }
    }

    /// The blurred silhouette of a path, offset and tinted: the shadow pass a style draws before the
    /// shape itself. Nothing is composited under it later, so the caller draws the shape on top.
    pub fn shadow_of(&mut self, path: &Path, dx: f32, dy: f32, blur: f32, colour: Rgba) {
        let saved = std::mem::replace(&mut self.px, vec![0f32; self.w * self.h * 4]);
        let saved_blend = std::mem::replace(&mut self.blend, Blend::Normal);
        let mut moved = Path { subpaths: path.transformed(self.xf).subpaths };
        for sub in moved.subpaths.iter_mut() { for p in sub.iter_mut() { p.0 += dx; p.1 += dy; } }
        self.raster(&moved, &Paint::Solid([colour[0], colour[1], colour[2], colour[3]]), FillRule::NonZero);
        self.blur(blur);
        let sil = std::mem::replace(&mut self.px, saved);
        self.blend = saved_blend;
        for i in 0..self.w * self.h {
            let a = sil[i * 4 + 3];
            if a <= 0.0 { continue; }
            for c in 0..3 { self.px[i * 4 + c] = sil[i * 4 + c] + self.px[i * 4 + c] * (1.0 - a); }
            self.px[i * 4 + 3] = a + self.px[i * 4 + 3] * (1.0 - a);
        }
    }

    /// Restrict following draws to a path's coverage, the way a canvas clip(path) does. The mask is
    /// kept as coverage and multiplied into every pixel written until `pop_mask`.
    /// Restrict following draws to a path's coverage. The pop belongs to `restore()`: it drops every
    /// mask pushed since the matching `save`, so `save(); clip_path(..); ...; restore();` is a scope.
    /// `pop_mask()` is only for a caller that clips without a `save`, and a second pop on top of
    /// `restore` would drop a clip that is still wanted.
    pub fn clip_path(&mut self, path: &Path) {
        self.marks.push((self.masks.len(), self.clip));
        let saved = std::mem::replace(&mut self.px, vec![0f32; self.w * self.h * 4]);
        // the mask is rasterised with the blend forced to Normal: under DestinationOut the fresh
        // zeroed buffer was knocked out instead of drawn into, so the mask came out EMPTY and
        // everything drawn afterwards vanished with no error at all
        let blend = std::mem::replace(&mut self.blend, Blend::Normal);
        self.raster(&path.transformed(self.xf), &Paint::Solid([1.0, 1.0, 1.0, 1.0]), FillRule::NonZero);
        self.blend = blend;
        let mask = std::mem::replace(&mut self.px, saved);
        self.masks.push(mask);
    }
    /// Pop the innermost clip, of either kind: the mask stack and the rect clip unwind together, so
    /// `clip_path`/`pop_mask` and `clip_rect`/`pop_mask` are both balanced and both idempotent.
    pub fn pop_mask(&mut self) {
        if let Some((md, rc)) = self.marks.pop() {
            self.masks.truncate(md);
            self.clip = rc;
        }
    }

    /// The raw premultiplied RGBA buffer, for the styles that work on pixels (board's noise, tooth
    /// and paper passes). `pixels_mut` is the same buffer the drawing writes into.
    pub fn pixels(&self) -> &[f32] { &self.px }
    pub fn pixels_mut(&mut self) -> &mut [f32] { &mut self.px }

    /// Draw everything between `push_group` and `pop_group` into its own buffer and composite it at
    /// `alpha`, which is what a canvas `<g opacity>` does: shapes inside do not double up where they
    /// overlap. Nests.
    /// The box of the current layer's non-empty pixels, by alpha. Premultiplied colour cannot be
    /// non-zero where alpha is zero, so a pass that only multiplies by a factor can skip outside it.
    pub fn content_box(&self) -> Option<(usize, usize, usize, usize)> {
        let (w, h) = (self.w, self.h);
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0usize, 0usize);
        for y in 0..h {
            let row = y * w;
            for x in 0..w {
                let i = (row + x) * 4;
                if self.px[i] != 0.0 || self.px[i + 1] != 0.0 || self.px[i + 2] != 0.0 || self.px[i + 3] != 0.0 {
                    if x < x0 { x0 = x }
                    if y < y0 { y0 = y }
                    if x + 1 > x1 { x1 = x + 1 }
                    if y + 1 > y1 { y1 = y + 1 }
                }
            }
        }
        if x1 > x0 && y1 > y0 { Some((x0, y0, x1, y1)) } else { None }
    }

    pub fn push_group(&mut self, alpha: f32) {
        let buf = vec![0.0f32; self.w * self.h * 4];
        self.groups.push((std::mem::replace(&mut self.px, buf), alpha));
    }
    pub fn pop_group(&mut self) {
        if let Some((under, alpha)) = self.groups.pop() {
            let over = std::mem::replace(&mut self.px, under);
            let a0 = alpha.clamp(0.0, 1.0);
            let blend = self.blend;
            for i in 0..self.w * self.h {
                let oa = over[i * 4 + 3];
                let a = oa * a0;
                if a <= 0.0 { continue; }
                if matches!(blend, Blend::DestinationOut) {
                    let k = 1.0 - a;
                    self.px[i * 4] *= k; self.px[i * 4 + 1] *= k;
                    self.px[i * 4 + 2] *= k; self.px[i * 4 + 3] *= k;
                    continue;
                }
                let da = self.px[i * 4 + 3];
                // A blend mode composites in UNPREMULTIPLIED colour: the group's colour is divided by
                // its own alpha before it meets the backdrop, and multiplied back after. Multiplying
                // the premultiplied colour darkens every translucent group - the same domain trap as
                // the gradient ramp, one level up. This is what made a Multiply group composite as if
                // it were Normal (sumiE's bleed, 3.026 against 0.129 on the kit's own tree).
                let sc = [over[i * 4] / oa, over[i * 4 + 1] / oa, over[i * 4 + 2] / oa];
                let dc = if da > 0.0 {
                    [self.px[i * 4] / da, self.px[i * 4 + 1] / da, self.px[i * 4 + 2] / da]
                } else { [0.0, 0.0, 0.0] };
                let b = match blend {
                    Blend::Normal => sc,
                    Blend::Multiply => [sc[0] * dc[0], sc[1] * dc[1], sc[2] * dc[2]],
                    Blend::Screen => [
                        sc[0] + dc[0] - sc[0] * dc[0],
                        sc[1] + dc[1] - sc[1] * dc[1],
                        sc[2] + dc[2] - sc[2] * dc[2],
                    ],
                    Blend::Overlay => [overlay(sc[0], dc[0]), overlay(sc[1], dc[1]), overlay(sc[2], dc[2])],
                    Blend::Add => [sc[0] + dc[0], sc[1] + dc[1], sc[2] + dc[2]],
                    Blend::DestinationOut => unreachable!(),
                };
                // source-over of the blended colour: (1-as)*ab*Cb + as*ab*B(Cb,Cs) + (1-ab)*as*Cs
                let inv = 1.0 - a;
                for c in 0..3 {
                    self.px[i * 4 + c] = b[c] * a * da + dc[c] * da * inv + sc[c] * a * (1.0 - da);
                }
                self.px[i * 4 + 3] = a + da * inv;
            }
        }
    }

    /// Draw an image file into a rectangle. Nearest or bilinear sampling, the two the styles use.
    pub fn draw_image(&mut self, path: &str, x: f32, y: f32, w: f32, h: f32, smooth: bool) -> bool {
        let img = match image::open(path) { Ok(i) => i.to_rgba8(), Err(_) => return false };
        let (iw, ih) = img.dimensions();
        if iw == 0 || ih == 0 { return false; }
        let (x0, y0) = self.xf.apply(x, y);
        let (x1, y1) = self.xf.apply(x + w, y + h);
        let (rx0, rx1) = (x0.min(x1), x0.max(x1));
        let (ry0, ry1) = (y0.min(y1), y0.max(y1));
        let (cx0, cy0, cx1, cy1) = match self.clip { Some(c) => c, None => (0.0, 0.0, self.w as f32, self.h as f32) };
        let (px0, px1) = (rx0.max(cx0).floor().max(0.0) as usize, rx1.min(cx1).ceil().min(self.w as f32) as usize);
        let (py0, py1) = (ry0.max(cy0).floor().max(0.0) as usize, ry1.min(cy1).ceil().min(self.h as f32) as usize);
        for py in py0..py1 {
            for px in px0..px1 {
                let (u, v) = ((px as f32 + 0.5 - rx0) / (rx1 - rx0).max(1e-6), (py as f32 + 0.5 - ry0) / (ry1 - ry0).max(1e-6));
                if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) { continue; }
                let sample = |sx: u32, sy: u32| -> [f32; 4] {
                    let p = img.get_pixel(sx.min(iw - 1), sy.min(ih - 1)).0;
                    [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0, p[3] as f32 / 255.0]
                };
                let c = if smooth {
                    let (fx, fy) = (u * iw as f32 - 0.5, v * ih as f32 - 0.5);
                    let (ix, iy) = (fx.floor(), fy.floor());
                    let (tx, ty) = (fx - ix, fy - iy);
                    let (ix, iy) = (ix.max(0.0) as u32, iy.max(0.0) as u32);
                    let mut out = [0.0f32; 4];
                    for (dx, dy, wgt) in [(0u32, 0u32, (1.0 - tx) * (1.0 - ty)), (1, 0, tx * (1.0 - ty)), (0, 1, (1.0 - tx) * ty), (1, 1, tx * ty)] {
                        let s = sample(ix + dx, iy + dy);
                        for c in 0..4 { out[c] += s[c] * wgt; }
                    }
                    out
                } else {
                    sample((u * iw as f32) as u32, (v * ih as f32) as u32)
                };
                let a = c[3];
                if a <= 0.0 { continue; }
                let o = (py * self.w + px) * 4;
                for ch in 0..3 { self.px[o + ch] = c[ch] * a + self.px[o + ch] * (1.0 - a); }
                self.px[o + 3] = a + self.px[o + 3] * (1.0 - a);
            }
        }
        true
    }
    /// The transform in force. Read it before drawing a screen-space layer into a canvas another
    /// layer has already moved, then put it back with `set_xf`: `translate` and `scale` compose,
    /// they never reset.
    pub fn xf(&self) -> Mat { self.xf }
    pub fn set_xf(&mut self, m: Mat) { self.xf = m; }
    pub fn translate(&mut self, x: f32, y: f32) { self.xf = self.xf.mul(Mat::translate(x, y)); }
    pub fn scale(&mut self, x: f32, y: f32) { self.xf = self.xf.mul(Mat::scale(x, y)); }
    pub fn rotate(&mut self, rad: f32) { self.xf = self.xf.mul(Mat::rotate(rad)); }
    pub fn transform(&mut self, m: Mat) { self.xf = self.xf.mul(m); }
    /// Clip to a rectangle in the current space. Intersects with the clip already in force.
    pub fn clip_rect(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.marks.push((self.masks.len(), self.clip));
        let (x0, y0) = self.xf.apply(x, y);
        let (x1, y1) = self.xf.apply(x + w, y + h);
        // a negative width or height is the same rectangle the other way round, not an empty one
        let r = (x0.min(x1), y0.min(y1), x0.max(x1), y0.max(y1));
        // a degenerate rect is an empty clip, and it is loud in a debug build rather than silently
        // narrowing every later fill to a window nothing draws into
        debug_assert!(r.2 > r.0 && r.3 > r.1, "clip_rect with a degenerate rect: {r:?}");
        self.clip = Some(match self.clip {
            Some(c) => (c.0.max(r.0), c.1.max(r.1), c.2.min(r.2), c.3.min(r.3)),
            None => r,
        });
    }

    /// A gradient between TWO circles, the engine's `createRadialGradient`. `Paint::Radial` has one
    /// centre, which moves the highlight on every shaded sphere and flattens the terminator.
    pub fn fill_radial2(&mut self, shape: &Path, clip: Option<&Path>, c0: (f64, f64), r0: f64, c1: (f64, f64), r1: f64, stops: &[(f64, Rgba)]) {
        let paint = Paint::Radial2 {
            c0: (c0.0 as f32, c0.1 as f32), r0: r0 as f32,
            c1: (c1.0 as f32, c1.1 as f32), r1: r1 as f32,
            stops: stops.iter().map(|(t, c)| (*t as f32, *c)).collect(),
        };
        match clip {
            Some(c) => { self.save(); self.clip_path(c); self.fill(shape, &paint); self.restore(); }
            None => self.fill(shape, &paint),
        }
    }

    /// The engine's `g.group(kind, fn, { textures, blur, blend, alpha })`: draw into a group, run the
    /// texture passes and the soften over it, then composite it at `alpha` with `blend`.
    pub fn pop_group_with(&mut self, alpha: f32, textures: &[&str], blur: f32, blend: Blend) {
        if blur > 0.0 {
            let (w, h) = (self.w, self.h);
            let px = self.pixels_mut();
            crate::texpass::soften(px, w, h, blur as f64);
        }
        for t in textures {
            let (w, h) = (self.w, self.h);
            crate::texpass::tooth(self.pixels_mut(), w, h, t, 1.0);
        }
        // the alpha argument was never consumed: pop_group composites at the alpha push_group stored,
        // so every caller passing a real alpha below 1 got a full-strength group (sumiE's hairs group
        // asks for 0.6-0.9 and was composited at 1.0 - opaque ink multiplied into the paper where the
        // engine lays it down diluted; 3.196 -> 0.129 with this one line). Folded, not replaced, so a
        // caller that pushes 0.5 and pops 0.5 gets 0.25.
        if let Some(g) = self.groups.last_mut() { g.1 *= alpha.clamp(0.0, 1.0); }
        let saved = self.blend;
        self.blend = blend;
        self.pop_group();
        self.blend = saved;
    }

    /// A tiled pattern fill with a blend mode: the tile is repeated across the surface (or the clip)
    /// and multiplied into it. The engine does this with a canvas pattern and globalCompositeOperation;
    /// a kit that wants canvas weave or paper needs it, and 900 draw_image calls are not the same thing.
    pub fn pattern_tiled(&mut self, tile: &[u8], tw: usize, th: usize, alpha: f32, blend: Blend) {
        if tw == 0 || th == 0 { return; }
        let (w, h) = (self.w, self.h);
        let (cx0, cy0, cx1, cy1) = match self.clip {
            Some(c) => (c.0.floor().max(0.0) as usize, c.1.floor().max(0.0) as usize, (c.2.ceil().max(0.0) as usize).min(w), (c.3.ceil().max(0.0) as usize).min(h)),
            None => (0, 0, w, h),
        };
        let saved = std::mem::replace(&mut self.blend, blend);
        for y in cy0..cy1 {
            for x in cx0..cx1 {
                let t = ((y % th) * tw + (x % tw)) * 4;
                let i = (y * w + x) * 4;
                let ta = tile[t + 3] as f32 / 255.0 * alpha;
                if ta <= 0.0 { continue; }
                let a = self.px[i + 3];
                if a <= 0.0 { continue; }
                let src = [tile[t] as f32 / 255.0, tile[t + 1] as f32 / 255.0, tile[t + 2] as f32 / 255.0];
                let dst = [self.px[i] / a, self.px[i + 1] / a, self.px[i + 2] / a];
                let mixed = match blend {
                    Blend::Multiply => [src[0] * dst[0], src[1] * dst[1], src[2] * dst[2]],
                    Blend::Normal => src,
                    _ => [src[0] * dst[0], src[1] * dst[1], src[2] * dst[2]],
                };
                for c in 0..3 {
                    let out = dst[c] + (mixed[c] - dst[c]) * ta;
                    self.px[i + c] = out * a;
                }
            }
        }
        self.blend = saved;
    }

    pub fn fill(&mut self, path: &Path, paint: &Paint) { self.fill_rule(path, paint, FillRule::NonZero); }

    pub fn fill_rule(&mut self, path: &Path, paint: &Paint, rule: FillRule) {
        let p = path.transformed(self.xf);
        self.raster(&p, paint, rule);
    }

    /// Stroke a path: the flattened polyline is widened into a polygon and filled.
    pub fn stroke(&mut self, path: &Path, width: f32, paint: &Paint) {
        let w = (width * self.xf.scale_hint()).max(0.35);
        let mut out = Path::new();
        for sub in &path.transformed(self.xf).subpaths {
            if sub.len() < 2 { continue; }
            // a dashed stroke is the same polyline cut into on-runs first
            let runs: Vec<Vec<(f32, f32)>> = if self.dash.is_empty() { vec![sub.clone()] } else { dash_runs(sub, &self.dash, self.dash_offset) };
            for run in &runs {
                if run.len() < 2 { continue; }
                for w2 in run.windows(2) {
                    let (x0, y0) = w2[0];
                    let (x1, y1) = w2[1];
                    let (dx, dy) = (x1 - x0, y1 - y0);
                    let len = (dx * dx + dy * dy).sqrt().max(1e-6);
                    let (nx, ny) = (-dy / len * w * 0.5, dx / len * w * 0.5);
                    out.move_to(x0 + nx, y0 + ny);
                    out.line_to(x1 + nx, y1 + ny);
                    out.line_to(x1 - nx, y1 - ny);
                    out.line_to(x0 - nx, y0 - ny);
                    out.close();
                }
                for (x, y) in run {
                    join_disc(*x, *y, w * 0.5, &mut out);
                }
            }
            continue;
            #[allow(unreachable_code)]
            for w2 in sub.windows(2) {
                let (x0, y0) = w2[0];
                let (x1, y1) = w2[1];
                let (dx, dy) = (x1 - x0, y1 - y0);
                let len = (dx * dx + dy * dy).sqrt().max(1e-6);
                let (nx, ny) = (-dy / len * w * 0.5, dx / len * w * 0.5);
                out.move_to(x0 + nx, y0 + ny);
                out.line_to(x1 + nx, y1 + ny);
                out.line_to(x1 - nx, y1 - ny);
                out.line_to(x0 - nx, y0 - ny);
                out.close();
            }
            // round caps and joins: a disc at every vertex
            for (x, y) in sub {
                join_disc(*x, *y, w * 0.5, &mut out);
            }
        }
        self.raster(&out, paint, FillRule::NonZero);
    }

    /// Draw text with the baked metrics; returns the advance so a caller can lay out runs.
    pub fn text(&mut self, face: Face, size: f32, x: f32, y: f32, s: &str, paint: &Paint) -> f32 {
        let f = match fonts().get(face.file()) { Some(f) => f, None => return 0.0 };
        let k = size / f.upem;
        let mut pen = 0.0f32;
        let mut out = Path::new();
        for ch in s.chars() {
            if let Some(g) = f.glyphs.get(&ch) {
                for sub in &g.paths {
                    if sub.len() < 3 { continue; }
                    let mut sp: Vec<(f32, f32)> = sub.iter().map(|(gx, gy)| {
                        // font space is y-up, the canvas is y-down
                        let (px, py) = (x + (pen + gx) * k, y - gy * k);
                        self.xf.apply(px, py)
                    }).collect();
                    sp.push(sp[0]);
                    out.subpaths.push(sp);
                }
                pen += g.adv;
            } else {
                // A character this face has no glyph for used to advance half an em and draw nothing,
                // so a label that says "X FLAKES OFF" came out "FLAKES OFF" with a hole in it while
                // Chrome resolved the symbol from another face. Walk a FIXED fallback list - fixed,
                // not whatever is installed, so a build on another machine draws the same picture -
                // and draw from the first face that has the glyph. When none does, the half-em gap
                // stays and nothing is drawn: a wrong shape is worse than a gap.
                let mut drawn = false;
                for alt in [Face::SansRegular, Face::MonoMedium, Face::SerifBoldItalic, Face::SansBold] {
                    if alt.file() == face.file() { continue; }
                    let Some(fb) = fonts().get(alt.file()) else { continue };
                    let Some(g) = fb.glyphs.get(&ch) else { continue };
                    let kk = size / fb.upem;
                    for sub in &g.paths {
                        if sub.len() < 3 { continue; }
                        let mut sp: Vec<(f32, f32)> = sub.iter().map(|(gx, gy)| {
                            let (px, py) = (x + (pen + gx) * kk, y - gy * kk);
                            self.xf.apply(px, py)
                        }).collect();
                        sp.push(sp[0]);
                        out.subpaths.push(sp);
                    }
                    drawn = true;
                    break;
                }
                if !drawn { pen += f.upem * 0.5; }
            }
        }
        self.raster(&out, paint, FillRule::NonZero);
        pen * k
    }

    /// An image is not rasterised here yet; the styles that need it draw through their own pass.
    pub fn image_available(&self) -> bool { true }

    /// Scanline fill with 4x vertical supersampling and 4 sub-samples across each pixel.
    ///
    /// The work is bounded by the shape, not by the clip box: the scanline range and the pixel
    /// range come from the path's own bounds intersected with the clip, edges are bucketed by the
    /// scanline they start on and kept in an active list, and a span marks only the sub-samples it
    /// covers. The coverage arithmetic is unchanged: per pixel the 4 sub-sample bits are OR-ed over
    /// the 4 sub-scanlines and the coverage is that count over SUB_X, so the picture is the same
    /// pixel for pixel.
    fn raster(&mut self, path: &Path, paint: &Paint, rule: FillRule) {
        if path.subpaths.is_empty() { return; }
        let (w, h) = (self.w as f32, self.h as f32);
        let (cx0, cy0, cx1, cy1) = match self.clip { Some(c) => c, None => (0.0, 0.0, w, h) };
        let y_lo = cy0.max(0.0).floor() as i32;
        let y_hi = cy1.min(h).ceil() as i32;
        let x_lo = cx0.max(0.0).floor() as i32;
        let x_hi = cx1.min(w).ceil() as i32;
        if y_hi <= y_lo || x_hi <= x_lo { return; }

        // the path's own bounds: nothing outside them can be covered, and the clip box is usually
        // far larger than the shape, so this is what decides how much work a fill costs
        let (mut bx0, mut by0, mut bx1, mut by1) = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
        for sub in &path.subpaths {
            for &(px, py) in sub.iter() {
                // A NaN or infinite coordinate poisons the bounds: the casts below turn it into a
                // tiny window at the canvas origin and the fill paints a fragment there, far from
                // where the shape is. Nothing legitimate draws there, so a non-finite path draws
                // nothing at all - a path built from a divide by zero should be visible as a missing
                // shape, not as stray ink in the corner.
                if !px.is_finite() || !py.is_finite() { return; }
                if px < bx0 { bx0 = px }
                if px > bx1 { bx1 = px }
                if py < by0 { by0 = py }
                if py > by1 { by1 = py }
            }
        }
        if !(by0 <= by1) { return; }
        // CUTE3D_RASTER_DEBUG=1 prints the window the rasteriser is about to work in, and the bbox of
        // the coverage path it was handed, for the first 200 fills. It is the print that settles
        // whether a fill is being rasterised where the caller thinks it is.
        if std::env::var_os("CUTE3D_RASTER_DEBUG").is_some() {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static N: AtomicUsize = AtomicUsize::new(0);
            let n = N.fetch_add(1, Ordering::Relaxed);
            if n < 200 {
                let (cx0, cy0, cx1, cy1) = match self.clip { Some(c) => c, None => (0.0, 0.0, w, h) };
                eprintln!("RASTER fill {n}: coverage bbox ({bx0:.2},{by0:.2})..({bx1:.2},{by1:.2}) clip ({cx0:.2},{cy0:.2})..({cx1:.2},{cy1:.2}) masks {} blend {:?}",
                          self.masks.len(), self.blend);
            }
        }
        // a pixel of slack on each side, so no sub-sample the bounds only just reach is lost
        let y_lo = y_lo.max(by0.floor() as i32 - 1);
        let y_hi = y_hi.min(by1.ceil() as i32 + 1);
        let x_lo = x_lo.max(bx0.floor() as i32 - 1);
        let x_hi = x_hi.min(bx1.floor() as i32 + 2);
        if y_hi <= y_lo || x_hi <= x_lo { return; }

        let mut edges: Vec<Edge> = Vec::new();
        for sub in &path.subpaths {
            for i in 0..sub.len() {
                let (x0, y0) = sub[i];
                let (x1, y1) = sub[(i + 1) % sub.len()];
                if (y0 - y1).abs() > 1e-6 { edges.push(Edge { x0, y0, x1, y1, idx: edges.len() as u32 }); }
            }
        }
        if edges.is_empty() { return; }

        const SUB_Y: usize = 4;
        const SUB_X: usize = 4;

        // edges bucketed by the scanline they start on, so a scanline only looks at the edges that
        // can reach it
        let rows = (y_hi - y_lo) as usize;
        let mut buckets: Vec<Vec<Edge>> = vec![Vec::new(); rows];
        for e in &edges {
            let ymin = e.y0.min(e.y1);
            let r = if ymin < y_lo as f32 { 0 } else { ymin.floor() as i32 - y_lo };
            if r >= 0 && (r as usize) < rows { buckets[r as usize].push(*e); }
        }
        let mut active: Vec<Edge> = Vec::new();
        let mut hits: Vec<(f32, i32, u32)> = Vec::new();
        // coverage as a COUNT of the SUB_X * SUB_Y sub-samples inside the path, accumulated over the
        // whole pixel. It used to be a 4-bit mask OR-ed across the y sub-rows, which smeared a
        // slanted edge by up to a pixel and made a 45-degree quad deposit 3.00 px of ink per row
        // where its geometry is 2.12 - 33% more ink than the shape has area.
        let mut acc = vec![0u8; (x_hi - x_lo) as usize];
        // the sub-sample bits marked in the previous row, so only those are cleared
        let (mut used_a, mut used_b) = (usize::MAX, 0usize);
        let mut lo = [0i32; SUB_X];
        let mut hi = [-1i32; SUB_X];
        let solid = match paint { Paint::Solid(c) => Some(*c), _ => None };
        // A canvas gradient lives in the USER space of the fill and is transformed with it, so a
        // gradient drawn under a translate, scale or rotate has to be sampled at the user-space
        // point, not at the canvas pixel. Sampling here used canvas pixels, which put every gradient
        // inside a transform in the wrong place while solid fills stayed right.
        let inv = self.xf.inverse();

        for py in y_lo..y_hi {
            if used_a <= used_b { for v in acc[used_a..=used_b].iter_mut() { *v = 0; } }
            used_a = usize::MAX;
            used_b = 0;
            let pyf = py as f32;
            let r = (py - y_lo) as usize;
            if !buckets[r].is_empty() { active.extend_from_slice(&buckets[r]); }
            active.retain(|e| e.y0.max(e.y1) > pyf);
            let mut row_min = i32::MAX;
            let mut row_max = i32::MIN;
            for sy in 0..SUB_Y {
                let yy = pyf + (sy as f32 + 0.5) / SUB_Y as f32;
                hits.clear();
                for e in active.iter() {
                    let (x0, y0, x1, y1) = (e.x0, e.y0, e.x1, e.y1);
                    let (ya, yb) = (y0.min(y1), y0.max(y1));
                    if yy < ya || yy >= yb { continue; }
                    let t = (yy - y0) / (y1 - y0);
                    hits.push((x0 + (x1 - x0) * t, if y1 > y0 { 1 } else { -1 }, e.idx));
                }
                if hits.is_empty() { continue; }
                // by x, and for equal x by edge order, which is where a stable sort of the path's
                // own edge list leaves them
                hits.sort_unstable_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal).then_with(|| a.2.cmp(&b.2)));
                let mut wind = 0;
                let mut span_start = 0.0f32;
                for (x, dir, _) in hits.iter() {
                    let was = wind;
                    wind += dir;
                    let inside_before = match rule { FillRule::NonZero => was != 0, FillRule::EvenOdd => was % 2 != 0 };
                    let inside_after = match rule { FillRule::NonZero => wind != 0, FillRule::EvenOdd => wind % 2 != 0 };
                    if !inside_before && inside_after { span_start = *x; }
                    if inside_before && !inside_after {
                        let (s, e) = (span_start, *x);
                        if !(s < e) { continue; }
                        // the pixels each sub-sample column covers, so a span marks its own range
                        // instead of the whole clip box
                        for sx in 0..SUB_X {
                            let c = (sx as f32 + 0.5) / SUB_X as f32;
                            let mut a = (s as f64 - c as f64).ceil() as i32;
                            if a < x_lo { a = x_lo; }
                            while a > x_lo && (a - 1) as f32 + c >= s { a -= 1; }
                            while a < x_hi && !((a as f32 + c) >= s) { a += 1; }
                            let mut b = (e as f64 - c as f64).floor() as i32;
                            if b > x_hi - 1 { b = x_hi - 1; }
                            while b < x_hi - 1 && (b + 1) as f32 + c < e { b += 1; }
                            while b >= x_lo && !((b as f32 + c) < e) { b -= 1; }
                            lo[sx] = a;
                            hi[sx] = b;
                        }
                        let a_min = *lo.iter().min().unwrap();
                        let b_max = *hi.iter().max().unwrap();
                        if a_min > b_max { continue; }
                        let full_a = *lo.iter().max().unwrap();
                        let full_b = *hi.iter().min().unwrap();
                        if full_a <= full_b {
                            for v in acc[(full_a - x_lo) as usize..=(full_b - x_lo) as usize].iter_mut() { *v += SUB_X as u8; }
                        }
                        for px in a_min..=b_max {
                            if px >= full_a && px <= full_b { continue; }
                            let mut m = 0u8;
                            for sx in 0..SUB_X { if px >= lo[sx] && px <= hi[sx] { m |= 1 << sx; } }
                            if m != 0 { acc[(px - x_lo) as usize] += m.count_ones() as u8; }
                        }
                        if a_min < row_min { row_min = a_min; }
                        if b_max > row_max { row_max = b_max; }
                    }
                }
            }
            if row_min > row_max { continue; }
            used_a = (row_min - x_lo) as usize;
            used_b = (row_max - x_lo) as usize;
            for px in row_min..=row_max {
                let n = acc[(px - x_lo) as usize];
                if n == 0 { continue; }
                let a = (n as f32 / (SUB_X * SUB_Y) as f32).min(1.0);
                let c = match solid { Some(c) => c, None => {
                    let (ux, uy) = inv.apply(px as f32 + 0.5, py as f32 + 0.5);
                    paint.at(ux, uy)
                } };
                let mut al = a * c[3];
                if al <= 0.0 { continue; }
                // every path clip in force multiplies into the coverage
                for m in &self.masks {
                    let i = (py as usize) * self.w + px as usize;
                    al *= m[i * 4 + 3];
                }
                if al <= 0.0 { continue; }
                let o = ((py as usize) * self.w + px as usize) * 4;
                if matches!(self.blend, Blend::DestinationOut) {
                    // keep the destination colour, scale its alpha down by the source's coverage
                    self.px[o] *= 1.0 - al;
                    self.px[o + 1] *= 1.0 - al;
                    self.px[o + 2] *= 1.0 - al;
                    self.px[o + 3] *= 1.0 - al;
                    continue;
                }
                // A blend mode composites in UNPREMULTIPLIED colour:
                //   Co = (1-as)*ab*Cb + as*ab*B(Cb,Cs) + (1-ab)*as*Cs ,  ao = as + ab*(1-as)
                // The old arms blended the source against the destination's PREMULTIPLIED colour and
                // then did a plain over, which is exact only over an opaque backdrop - so a halftone
                // dot or a fibre stroke multiplying into a translucent ground came out too dark, and
                // a wrong ground had been compensating for it. Normal is unchanged by the rewrite.
                let ab = self.px[o + 3];
                let dc = if ab > 0.0 { [self.px[o] / ab, self.px[o + 1] / ab, self.px[o + 2] / ab] } else { [0.0, 0.0, 0.0] };
                let b = match self.blend {
                    Blend::Normal | Blend::DestinationOut => [c[0], c[1], c[2]],
                    Blend::Multiply => [c[0] * dc[0], c[1] * dc[1], c[2] * dc[2]],
                    Blend::Screen => [
                        c[0] + dc[0] - c[0] * dc[0],
                        c[1] + dc[1] - c[1] * dc[1],
                        c[2] + dc[2] - c[2] * dc[2],
                    ],
                    Blend::Overlay => [overlay(c[0], dc[0]), overlay(c[1], dc[1]), overlay(c[2], dc[2])],
                    Blend::Add => [c[0] + dc[0], c[1] + dc[1], c[2] + dc[2]],
                };
                if matches!(self.blend, Blend::Add) {
                    // 'lighter' is not a separable blend: it ADDS the premultiplied colours and adds
                    // the alphas, clamped, which is a different picture from the blend formula above
                    for ch in 0..3 { self.px[o + ch] = al * c[ch] + ab * dc[ch]; }
                    self.px[o + 3] = (al + ab).min(1.0);
                    continue;
                }
                let k = al * ab;
                for ch in 0..3 {
                    self.px[o + ch] = (1.0 - al) * ab * dc[ch] + k * b[ch] + (1.0 - ab) * al * c[ch];
                }
                self.px[o + 3] = (al + ab * (1.0 - al)).min(1.0);
            }
        }
    }

    /// Blend this canvas into another at an offset, which is how a pass that works on its own buffer
    /// gets back into the frame.
    pub fn compose_at(&self, dst: &mut Canvas, dx: f32, dy: f32) {
        for y in 0..self.h {
            let ty = y as f32 + dy;
            if ty < 0.0 || ty >= dst.h as f32 { continue; }
            for x in 0..self.w {
                let tx = x as f32 + dx;
                if tx < 0.0 || tx >= dst.w as f32 { continue; }
                let i = (y * self.w + x) * 4;
                let a = self.px[i + 3];
                if a <= 0.0 { continue; }
                let o = ((ty as usize) * dst.w + tx as usize) * 4;
                for c in 0..3 { dst.px[o + c] = self.px[i + c] + dst.px[o + c] * (1.0 - a); }
                dst.px[o + 3] = a + dst.px[o + 3] * (1.0 - a);
            }
        }
    }

    /// Blend the canvas over an RGB frame buffer, straight sRGB, the way the caption overlay does.
    pub fn compose_into(&self, rgb: &mut [u8]) {
        for i in 0..self.w * self.h {
            let a = self.px[i * 4 + 3];
            if a <= 0.0 { continue; }
            for c in 0..3 {
                let dst = rgb[i * 3 + c] as f32 / 255.0;
                rgb[i * 3 + c] = ((self.px[i * 4 + c] + dst * (1.0 - a)).clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        }
    }
}

/// The proof frame: one image drawn only through this layer, so a regression in the layer shows up
/// as a changed picture. `canvas::prove()` returns the frame's RGB bytes.
pub fn prove(w: usize, h: usize) -> Vec<u8> {
    let mut c = Canvas::new(w, h);
    c.clear([0.965, 0.949, 0.914, 1.0]);
    // a linear gradient panel with a rounded corner
    let panel = Path::rrect(40.0, 60.0, w as f32 - 80.0, 300.0, 36.0);
    c.fill(&panel, &Paint::linear((40.0, 60.0), (40.0, 360.0), vec![[0.176, 0.314, 0.478, 1.0], [0.42, 0.62, 0.86, 1.0]]));
    // a radial glow inside it
    let glow = Path::circle(w as f32 - 130.0, 200.0, 90.0);
    c.fill(&glow, &Paint::radial((w as f32 - 130.0, 200.0), 0.0, 90.0, vec![[1.0, 0.95, 0.6, 0.95], [1.0, 0.95, 0.6, 0.0]]));
    // a stroked circle and a transformed rect
    c.stroke(&Path::circle(150.0, 210.0, 62.0), 5.0, &Paint::solid([1.0, 1.0, 1.0, 1.0]));
    c.save();
    c.translate(300.0, 210.0);
    c.rotate(0.35);
    c.scale(1.4, 1.4);
    c.fill(&Path::rect(-40.0, -40.0, 80.0, 80.0), &Paint::solid([0.98, 0.45, 0.24, 1.0]));
    c.restore();
    // text through the baked Plex metrics
    let ink = [0.141, 0.196, 0.263, 1.0];
    c.text(Face::SansBold, 54.0, 40.0, 450.0, "2D layer", &Paint::solid(ink));
    c.text(Face::MonoMedium, 28.0, 40.0, 500.0, "paths fills gradients", &Paint::solid([0.36, 0.42, 0.5, 1.0]));
    // clipping: three stripes, only the clipped one shows
    c.save();
    c.clip_rect(40.0, 560.0, 300.0, 60.0);
    for i in 0..6 {
        let x = 40.0 + i as f32 * 70.0;
        c.fill(&Path::rect(x, 540.0, 46.0, 100.0), &Paint::solid([0.16, 0.35, 0.55, 1.0]));
    }
    c.restore();
    // a stroked polyline with joins
    let mut zig = Path::new();
    zig.move_to(420.0, 560.0);
    zig.line_to(470.0, 620.0);
    zig.line_to(520.0, 560.0);
    zig.line_to(570.0, 620.0);
    zig.line_to(620.0, 560.0);
    c.stroke(&zig, 6.0, &Paint::solid([0.85, 0.25, 0.35, 1.0]));
    // a dashed rule and a dashed circle, both through set_dash
    c.set_dash(&[16.0, 10.0], 0.0);
    let mut rule = Path::new();
    rule.move_to(40.0, 700.0);
    rule.line_to(w as f32 - 40.0, 700.0);
    c.stroke(&rule, 3.0, &Paint::solid([0.55, 0.42, 0.3, 1.0]));
    c.stroke(&Path::circle(150.0, 800.0, 56.0), 4.0, &Paint::solid([0.85, 0.25, 0.35, 1.0]));
    c.clear_dash();
    // a group at 40%: the two squares overlap but do not double up inside it
    c.push_group(0.4);
    c.fill(&Path::rect(300.0, 740.0, 90.0, 90.0), &Paint::solid([0.16, 0.35, 0.55, 1.0]));
    c.fill(&Path::rect(350.0, 780.0, 90.0, 90.0), &Paint::solid([0.98, 0.45, 0.24, 1.0]));
    c.pop_group();
    // an image, sampled both ways
    let img = std::env::var("CUTE3D_PROOF_IMAGE").unwrap_or_else(|_| "/workspace/cute3d-render/harness/textures1/engine-reference.png".to_string());
    let drawn = c.draw_image(&img, 40.0, 900.0, 220.0, 130.0, true);
    let drawn2 = c.draw_image(&img, 280.0, 900.0, 220.0, 130.0, false);
    let _ = (drawn, drawn2);
    // a shadow pass, a blurred band, a path clip and a blend mode
    c.shadow_of(&Path::rrect(420.0, 1060.0, 220.0, 120.0, 18.0), 0.0, 10.0, 14.0, [0.1, 0.12, 0.2, 0.55]);
    c.fill(&Path::rrect(420.0, 1060.0, 220.0, 120.0, 18.0), &Paint::linear((420.0, 1060.0), (420.0, 1180.0), vec![[1.0, 1.0, 1.0, 1.0], [0.86, 0.9, 0.96, 1.0]]));
    c.save();
    c.clip_path(&Path::circle(150.0, 1100.0, 70.0));
    c.set_blend(Blend::Multiply);
    for i in 0..8 {
        let x = 70.0 + i as f32 * 24.0;
        c.fill(&Path::rect(x, 1020.0, 18.0, 160.0), &Paint::solid(if i % 2 == 0 { [0.2, 0.45, 0.8, 1.0] } else { [0.95, 0.7, 0.2, 1.0] }));
    }
    c.set_blend(Blend::Normal);
    c.pop_mask();
    c.restore();
    let mut rgb = vec![0u8; w * h * 3];
    c.compose_into(&mut rgb);
    rgb
}

/// `--radprove`: the same four gradients as `harness/radial/plate.html`, drawn through this layer so
/// the two can be diffed. Two circles with offset centres, an inverse cone, the first one again
/// inside a translate+scale, and a linear gradient inside a rotate. The engine reference is Chrome's
/// own 2D canvas, which is the only thing that settles the cone solution.
pub fn radprove(w: usize, h: usize) -> Vec<u8> {
    let blk: Rgba = [0.0, 0.0, 0.0, 1.0];
    let wht: Rgba = [1.0, 1.0, 1.0, 1.0];
    let mut c = Canvas::new(w, h);
    c.fill(&Path::rect(0.0, 0.0, w as f32, h as f32), &Paint::solid([1.0, 1.0, 1.0, 1.0]));
    // A
    c.fill(&Path::rect(0.0, 0.0, 270.0, 270.0), &Paint::Radial2 {
        c0: (120.0, 110.0), r0: 10.0, c1: (140.0, 130.0), r1: 220.0,
        stops: vec![(0.0, blk), (1.0, wht)],
    });
    // B
    c.fill(&Path::rect(270.0, 0.0, 270.0, 270.0), &Paint::Radial2 {
        c0: (400.0, 140.0), r0: 200.0, c1: (400.0, 140.0), r1: 40.0,
        stops: vec![(0.0, blk), (1.0, wht)],
    });
    // C: the same gradient as A under translate(0,270) scale(0.9)
    c.save();
    c.translate(0.0, 270.0);
    c.scale(0.9, 0.9);
    c.fill(&Path::rect(0.0, 0.0, 300.0, 300.0), &Paint::Radial2 {
        c0: (120.0, 110.0), r0: 10.0, c1: (140.0, 130.0), r1: 220.0,
        stops: vec![(0.0, blk), (1.0, wht)],
    });
    c.restore();
    // D: a linear gradient under translate + rotate
    c.save();
    c.translate(405.0, 405.0);
    c.transform(Mat::rotate(0.5));
    c.fill(&Path::rect(-135.0, -135.0, 270.0, 270.0), &Paint::linear(
        (-100.0, 0.0), (100.0, 0.0),
        vec![[200.0 / 255.0, 20.0 / 255.0, 20.0 / 255.0, 1.0], [20.0 / 255.0, 20.0 / 255.0, 200.0 / 255.0, 1.0]],
    ));
    c.restore();
    // E: THREE stops - opaque, part-transparent at 0.55, transparent at 1
    let e3: Vec<(f32, Rgba)> = vec![
        (0.0, [20.0 / 255.0, 61.0 / 255.0, 140.0 / 255.0, 1.0]),
        (0.55, [41.0 / 255.0, 120.0 / 255.0, 199.0 / 255.0, 0.85]),
        (1.0, [1.0, 1.0, 1.0, 0.0]),
    ];
    c.fill(&Path::rect(540.0, 0.0, 270.0, 270.0), &Paint::Radial2 {
        c0: (675.0, 110.0), r0: 10.0, c1: (695.0, 130.0), r1: 220.0, stops: e3.clone(),
    });
    // F: black to white through a half-alpha grey
    c.fill(&Path::rect(810.0, 0.0, 270.0, 270.0), &Paint::Radial2 {
        c0: (945.0, 110.0), r0: 10.0, c1: (965.0, 130.0), r1: 220.0,
        stops: vec![(0.0, blk), (0.55, [128.0 / 255.0, 128.0 / 255.0, 128.0 / 255.0, 0.5]), (1.0, [1.0, 1.0, 1.0, 0.0])],
    });
    // G: E again under translate(0,270) scale(0.9)
    c.save();
    c.translate(0.0, 270.0);
    c.scale(0.9, 0.9);
    c.fill(&Path::rect(600.0, 0.0, 300.0, 300.0), &Paint::Radial2 {
        c0: (675.0, 110.0), r0: 10.0, c1: (695.0, 130.0), r1: 220.0, stops: e3.clone(),
    });
    c.restore();
    // H: three stops on a line, inside a rotate
    c.save();
    c.translate(945.0, 405.0);
    c.transform(Mat::rotate(0.5));
    c.fill(&Path::rect(-135.0, -135.0, 270.0, 270.0), &Paint::Linear {
        from: (-100.0, 0.0), to: (100.0, 0.0),
        stops: vec![
            (0.0, [200.0 / 255.0, 20.0 / 255.0, 20.0 / 255.0, 1.0]),
            (0.55, [20.0 / 255.0, 200.0 / 255.0, 60.0 / 255.0, 0.8]),
            (1.0, [20.0 / 255.0, 20.0 / 255.0, 200.0 / 255.0, 0.0]),
        ],
    });
    c.restore();
    // I/J/K/L: an opaque colour fading to a FULLY TRANSPARENT different colour. Premultiplied
    // interpolation keeps the first colour and only fades alpha; straight shifts the hue. Chrome
    // keeps the first colour, which is the one case that separates the two domains.
    let red: Rgba = [1.0, 0.0, 0.0, 1.0];
    let blue0: Rgba = [0.0, 0.0, 1.0, 0.0];
    c.fill(&Path::rect(540.0, 540.0, 270.0, 270.0), &Paint::Radial2 {
        c0: (675.0, 650.0), r0: 10.0, c1: (695.0, 670.0), r1: 220.0,
        stops: vec![(0.0, red), (1.0, blue0)],
    });
    c.fill(&Path::rect(810.0, 540.0, 270.0, 270.0), &Paint::Radial2 {
        c0: (945.0, 650.0), r0: 10.0, c1: (965.0, 670.0), r1: 220.0,
        stops: vec![(0.0, blue0), (1.0, red)],
    });
    c.fill(&Path::rect(0.0, 540.0, 270.0, 270.0), &Paint::linear(
        (0.0, 650.0), (270.0, 650.0), vec![red, blue0]));
    c.save();
    c.translate(405.0, 675.0);
    c.transform(Mat::rotate(0.5));
    c.fill(&Path::rect(-135.0, -135.0, 270.0, 270.0), &Paint::linear(
        (-100.0, 0.0), (100.0, 0.0), vec![red, blue0]));
    c.restore();
    // M/N/P: the material agent's atom call - two NESTED circles (|d| = 0.816r against
    // r1 - r0 = 1.17r), so the quadratic opens downward and the root choice is the whole picture.
    // Three opaque stops, so nothing but the solve can show. M at identity, N under 0.9, P under 1.25.
    let atom_stops: Vec<(f32, Rgba)> = vec![
        (0.0, [1.0, 1.0, 1.0, 1.0]),
        (0.42, [242.0 / 255.0, 191.0 / 255.0, 38.0 / 255.0, 1.0]),
        (1.0, [128.0 / 255.0, 51.0 / 255.0, 13.0 / 255.0, 1.0]),
    ];
    let atom = |cx: f32, cy: f32, r: f32| Paint::Radial2 {
        c0: (cx - 0.38 * r, cy - 0.42 * r), r0: 0.08 * r,
        c1: (cx + 0.15 * r, cy + 0.20 * r), r1: 1.25 * r,
        stops: atom_stops.clone(),
    };
    c.fill(&Path::rect(0.0, 810.0, 270.0, 270.0), &atom(135.0, 945.0, 110.0));
    c.save();
    c.translate(270.0, 810.0);
    c.scale(0.9, 0.9);
    c.fill(&Path::rect(15.0, 15.0, 270.0, 270.0), &atom(150.0, 150.0, 110.0));
    c.restore();
    c.save();
    c.translate(540.0, 810.0);
    c.scale(1.25, 1.25);
    c.fill(&Path::rect(-27.0, -27.0, 270.0, 270.0), &atom(108.0, 108.0, 110.0));
    c.restore();
    // Q: the same atom under translate + ROTATE, which is what a rotation-separates-the-spaces case
    // needs - a uniform scale cannot, because it keeps a canvas-space circle a circle.
    c.save();
    c.translate(945.0, 945.0);
    c.transform(Mat::rotate(0.4));
    c.fill(&Path::rect(-135.0, -135.0, 270.0, 270.0), &atom(0.0, 0.0, 110.0));
    c.restore();
    // R: clip to the SAME path it then fills, under a rotation - the material agent's discriminator.
    // A non-convex quad ring, because a circle stays a circle under a rotation.
    let ring: Vec<(f32, f32)> = vec![(43.56f32, 0.0f32), (21.892f32, 11.5541f32), (0.0f32, 24.13f32), (-24.1831f32, 12.7633f32), (-42.48f32, 0.0f32), (-19.3464f32, -10.2106f32), (-0.0f32, -20.71f32), (20.6192f32, -10.8824f32)];
    let mut ring_path = Path::new();
    ring_path.move_to(ring[0].0, ring[0].1);
    for p in ring.iter().skip(1) { ring_path.line_to(p.0, p.1); }
    ring_path.close();
    let ring_paint = Paint::Radial2 {
        c0: (-8.0190, -8.4413), r0: 10.0, c1: (1.6838, -0.3819), r1: 49.9,
        stops: vec![
            (0.0, [232.0 / 255.0, 146.0 / 255.0, 80.0 / 255.0, 1.0]),
            (0.5, [166.0 / 255.0, 82.0 / 255.0, 40.0 / 255.0, 1.0]),
            (1.0, [70.0 / 255.0, 34.0 / 255.0, 20.0 / 255.0, 1.0]),
        ],
    };
    c.save();
    c.translate(1215.0, 945.0);
    c.transform(Mat::rotate(1.2217));
    c.clip_path(&ring_path);
    c.fill(&ring_path, &ring_paint);
    c.restore();
    let mut rgb = vec![255u8; w * h * 3];
    c.compose_into(&mut rgb);
    rgb
}

/// The state a plate must leave behind: identity transform, no clip, no open group, no mask, Normal
/// blend, no dash. Every kit's `plate()` ends with `snap_plate(&c)` so the state-balance harness can
/// say "balanced" for all of them instead of "no capture" for the ones that forgot.
fn balanced(st: &GState) -> bool {
    st.xf.m == Mat::IDENTITY.m && st.clip.is_none() && st.mask_depth == 0 && st.group_depth == 0
        && st.blend == Blend::Normal && st.dash.is_empty()
}

static PLATE_STATE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Record the drawing state a plate finished in. Cheap, called once per plate.
pub fn snap_plate(c: &Canvas) {
    let st = c.state();
    let v = if balanced(&st) { "balanced".to_string() } else {
        format!("leaked: xf={:?} clip={:?} blend={:?} masks={} groups={} dash={:?}",
                st.xf.m, st.clip, st.blend, st.mask_depth, st.group_depth, st.dash)
    };
    if let Ok(mut g) = PLATE_STATE.lock() { *g = Some(v); }
}

/// What the last `snap_plate` saw: `None` when no plate has captured (the harness prints
/// "no capture"), `Some("balanced")`, or `Some("leaked: ...")` naming the field.
pub fn plate_balance() -> Option<String> {
    PLATE_STATE.lock().ok().and_then(|g| g.clone())
}

/// `--blendprove`: the four blend modes over a 50%-alpha backdrop, the same four as
/// `harness/blend/plate.html`. A translucent backdrop is the only case that tells blending against
/// the premultiplied destination from blending against the unpremultiplied one, and every plate
/// drawn on paper is opaque, which is why that difference hid for so long.
pub fn blendprove(w: usize, h: usize) -> Vec<u8> {
    // NO opaque ground: the canvas starts transparent, so the 50% backdrop stays translucent and the
    // source meets a destination with alpha 0.5. Over an opaque ground the two domains agree and the
    // case proves nothing - which is exactly how this defect survived every plate.
    let mut c = Canvas::new(w, h);
    let cells: [(f32, f32, Blend); 4] = [
        (0.0, 0.0, Blend::Multiply), (270.0, 0.0, Blend::Screen),
        (0.0, 270.0, Blend::Overlay), (270.0, 270.0, Blend::Add),
    ];
    for (cx, cy, mode) in cells {
        c.save();
        c.clip_rect(cx, cy, 270.0, 270.0);
        c.fill(&Path::rect(cx, cy, 270.0, 270.0), &Paint::solid([20.0 / 255.0, 60.0 / 255.0, 200.0 / 255.0, 0.5]));
        c.set_blend(mode);
        c.fill(&Path::rect(cx + 40.0, cy + 40.0, 190.0, 190.0), &Paint::solid([220.0 / 255.0, 40.0 / 255.0, 30.0 / 255.0, 0.5]));
        c.set_blend(Blend::Normal);
        c.pop_mask();
        c.restore();
    }
    let mut rgb = vec![255u8; w * h * 3];
    c.compose_into(&mut rgb);
    rgb
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A gradient is defined in the USER space of the fill and moves with the transform. Filling
    /// under a translate+uniform scale must give the same pixels as filling with the transform baked
    /// into the path and the gradient's control points. This is the check that catches a paint
    /// sampled in canvas space, which put every gradient inside a transform in the wrong place.
    #[test]
    fn gradient_moves_with_the_transform() {
        let (w, h) = (120usize, 100usize);
        let m = Mat::translate(24.0, 18.0).mul(Mat::scale(0.9, 0.9));
        let stops = vec![
            (0.0, [0.0, 0.0, 0.0, 1.0]),
            (1.0, [1.0, 1.0, 1.0, 1.0]),
        ];
        // radial, the one the copper statue's shading uses
        let (c0, r0, c1, r1) = ((30.0f32, 20.0f32), 4.0f32, (34.0f32, 22.0f32), 70.0f32);
        let (ux, uy) = m.apply(c0.0, c0.1);
        let (vx, vy) = m.apply(c1.0, c1.1);
        let s = 0.9f32;

        let mut a = Canvas::new(w, h);
        a.transform(m);
        a.fill(&Path::rect(0.0, 0.0, 90.0, 80.0), &Paint::Radial2 { c0, r0, c1, r1, stops: stops.clone() });

        let mut b = Canvas::new(w, h);
        b.fill(
            &Path::rect(0.0, 0.0, 90.0, 80.0).transformed(m),
            &Paint::Radial2 { c0: (ux, uy), r0: r0 * s, c1: (vx, vy), r1: r1 * s, stops },
        );

        let mut worst = 0.0f32;
        let mut drawn = 0;
        for i in (0..w * h * 4).step_by(4) {
            if a.px[i + 3] == 0.0 && b.px[i + 3] == 0.0 { continue; }
            drawn += 1;
            for k in 0..4 { worst = worst.max((a.px[i + k] - b.px[i + k]).abs()); }
        }
        assert!(drawn > 4000, "the test filled almost nothing ({drawn} px)");
        assert!(worst <= 2.0 / 255.0, "transformed gradient differs from the baked one by {}/255", worst * 255.0);
    }

    /// The two clip mechanisms must unwind together: `clip_rect` sets one rect field that only
    /// `restore` used to clear, so `clip_rect` then `pop_mask` left the rect in force and every later
    /// fill in the plate was confined to it. That stranded window is the 40x21 fragment at the origin.
    #[test]
    fn clip_rect_then_pop_mask_leaves_no_clip() {
        let mut c = Canvas::new(100, 100);
        c.clip_rect(0.0, 0.0, 40.0, 20.0);
        c.fill(&Path::rect(0.0, 0.0, 100.0, 100.0), &Paint::solid([1.0, 0.0, 0.0, 1.0]));
        c.pop_mask();
        assert_eq!(c.state().clip, None, "the rect clip outlived its pop");
        c.fill(&Path::rect(0.0, 0.0, 100.0, 100.0), &Paint::solid([0.0, 0.0, 1.0, 1.0]));
        let corner = c.px[(99 * 100 + 99) * 4];
        assert!(corner < 0.01, "the corner is still clipped, red = {corner}");
    }

    /// A clip rasterised under DestinationOut used to come out EMPTY, so everything drawn afterwards
    /// vanished with no error.
    #[test]
    fn clip_path_under_destination_out_still_masks() {
        let mut c = Canvas::new(100, 100);
        c.set_blend(Blend::DestinationOut);
        c.clip_path(&Path::rect(0.0, 0.0, 50.0, 50.0));
        c.set_blend(Blend::Normal);
        c.pop_mask();
        c.clip_path(&Path::rect(0.0, 0.0, 50.0, 50.0));
        c.fill(&Path::rect(0.0, 0.0, 100.0, 100.0), &Paint::solid([0.0, 1.0, 0.0, 1.0]));
        let inside = c.px[(10 * 100 + 10) * 4 + 1];
        let outside = c.px[(80 * 100 + 80) * 4 + 1];
        assert!(inside > 0.9, "the mask is empty: inside = {inside}");
        assert!(outside < 0.01, "the mask did not clip: outside = {outside}");
    }

    /// A degenerate rect clip is an empty clip, and it must not strand itself either.
    /// The material agent's blob call, as close to verbatim as the base can be: a SMOOTHED quad ring
    /// (start at the midpoint of the last edge, one quad per point, control = the point, end = the
    /// midpoint of the next edge), clipped to itself, filled with its Radial2 numbers, under a
    /// translate + 70 degree rotation with the transform left on the CTM. Its stroke lands correctly
    /// and its fill lands at the origin, which would mean the coverage and the paint disagree about
    /// the space. This asserts they do not.
    #[test]
    fn quad_ring_radial2_fill_lands_on_its_shape() {
        let amp = [0.21f32, -0.14, 0.27, -0.05, 0.18, -0.24, 0.09, -0.19];
        let n = amp.len();
        let pts: Vec<(f32, f32)> = (0..n).map(|i| {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            let k = 1.0 + amp[i];
            (a.cos() * 36.0 * k, a.sin() * 19.0 * k)
        }).collect();
        let mid = |a: (f32, f32), b: (f32, f32)| ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5);
        let mut shape = Path::new();
        let start = mid(pts[n - 1], pts[0]);
        shape.move_to(start.0, start.1);
        for i in 0..n {
            let e = mid(pts[i], pts[(i + 1) % n]);
            shape.quad_to(pts[i].0, pts[i].1, e.0, e.1);
        }
        shape.close();

        // the real numbers from the scene, not a round number: translate(629.550, 1193.087), rotate
        // 70 degrees, so a window taken from the gradient's own user-space bounds could not coincide
        // with the shape's box by accident
        let mut c = Canvas::new(1400, 1400);
        c.save();
        c.translate(629.550, 1193.087);
        c.transform(Mat::rotate(1.2217));
        c.fill_radial2(&shape, Some(&shape),
            (-8.0190, -8.4413), 10.0, (1.6838, -0.3819), 49.9,
            &[(0.0, [232.0 / 255.0, 146.0 / 255.0, 80.0 / 255.0, 1.0]),
              (0.5, [166.0 / 255.0, 82.0 / 255.0, 40.0 / 255.0, 1.0]),
              (1.0, [70.0 / 255.0, 34.0 / 255.0, 20.0 / 255.0, 1.0])]);
        c.restore();
        // nothing at the canvas corner, where a canvas-space coverage pass puts a fragment
        let corner = c.px[(2 * 400 + 2) * 4 + 3];
        assert!(corner < 0.01, "ink at the canvas origin: alpha {corner}");
        // and the fill is where the shape is: the transformed box is (610,1164)..(650,1224)
        let mut ink = 0;
        let mut in_box = 0;
        for y in 0..1400 { for x in 0..1400 {
            let a = c.px[(y * 1400 + x) * 4 + 3];
            if a > 0.5 { ink += 1; if (605..655).contains(&x) && (1160..1230).contains(&y) { in_box += 1; } }
        } }
        assert!(ink > 800, "the fill covers almost nothing: {ink} px");
        assert!(in_box as f32 > ink as f32 * 0.9, "only {in_box} of {ink} ink px are in the shape's box - the fill is elsewhere");
    }

    #[test]
    fn degenerate_clip_rect_pops_clean() {
        let mut c = Canvas::new(100, 100);
        c.clip_rect(10.0, 10.0, 0.0, 30.0);
        c.fill(&Path::rect(0.0, 0.0, 100.0, 100.0), &Paint::solid([1.0, 0.0, 0.0, 1.0]));
        assert!(c.px[(50 * 100 + 50) * 4] < 0.01, "a zero-width clip still drew");
        c.pop_mask();
        assert_eq!(c.state().clip, None);
    }

    #[test]
    fn inverse_undoes_the_transform() {
        let m = Mat::translate(13.0, -7.0).mul(Mat::rotate(0.6)).mul(Mat::scale(0.9, 1.4));
        let inv = m.inverse();
        for p in [(0.0f32, 0.0f32), (1.0, 2.0), (-30.0, 55.0), (200.0, 3.5)] {
            let (x, y) = m.apply(p.0, p.1);
            let (rx, ry) = inv.apply(x, y);
            assert!((rx - p.0).abs() < 1e-3 && (ry - p.1).abs() < 1e-3, "{p:?} -> {rx},{ry}");
        }
        // a collapsed transform must not produce NaN or an infinite canvas
        let z = Mat::scale(0.0, 0.0).inverse();
        assert_eq!(z.m, Mat::IDENTITY.m);
    }
}
