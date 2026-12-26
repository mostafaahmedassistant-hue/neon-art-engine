//! Software raster primitives: premultiplied RGBA frames, coverage masks,
//! supersampled glyph masks, Gaussian blur, exact Euclidean distance for the
//! text stroke, and analytic rounded rectangles for the caption pill.

#[derive(Clone, Copy, Debug)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Rgba {
        Rgba { r, g, b, a }
    }
    pub fn rgb(r: u8, g: u8, b: u8) -> Rgba {
        Rgba::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0)
    }
    pub fn rgba(r: u8, g: u8, b: u8, a: f32) -> Rgba {
        Rgba::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a)
    }
    pub fn with_alpha(self, a: f32) -> Rgba {
        Rgba { a, ..self }
    }
}

pub struct Frame {
    pub w: usize,
    pub h: usize,
    /// premultiplied RGBA
    pub px: Vec<[f32; 4]>,
}

impl Frame {
    pub fn new(w: usize, h: usize) -> Frame {
        Frame { w, h, px: vec![[0.0; 4]; w * h] }
    }

    #[inline]
    fn at(&mut self, x: i32, y: i32) -> Option<&mut [f32; 4]> {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return None;
        }
        Some(&mut self.px[y as usize * self.w + x as usize])
    }

    /// Source-over one colour through a coverage mask.
    pub fn over_mask(&mut self, mask: &Mask, color: Rgba) {
        for row in 0..mask.h {
            let y = mask.oy + row as i32;
            for col in 0..mask.w {
                let cov = mask.v[row * mask.w + col];
                if cov <= 0.0 {
                    continue;
                }
                let a = (cov * color.a).clamp(0.0, 1.0);
                if let Some(d) = self.at(mask.ox + col as i32, y) {
                    let inv = 1.0 - a;
                    d[0] = color.r * a + d[0] * inv;
                    d[1] = color.g * a + d[1] * inv;
                    d[2] = color.b * a + d[2] * inv;
                    d[3] = a + d[3] * inv;
                }
            }
        }
    }

    /// Source-over one colour through a coverage mask, resampled by the affine
    /// map `dest -> src` around `origin` (used for the hook pop-in transform).
    pub fn over_mask_transformed(
        &mut self,
        mask: &Mask,
        color: Rgba,
        origin: (f32, f32),
        inv: [[f32; 2]; 2],
    ) {
        let ox = mask.ox as f32;
        let oy = mask.oy as f32;
        let w = mask.w as f32;
        let h = mask.h as f32;
        // transformed bbox of the mask rect
        let mut bx0 = f32::MAX;
        let mut by0 = f32::MAX;
        let mut bx1 = f32::MIN;
        let mut by1 = f32::MIN;
        for (cx, cy) in [(ox, oy), (ox + w, oy), (ox, oy + h), (ox + w, oy + h)] {
            // forward map for the bbox: invert `inv` numerically is unnecessary;
            // we map the destination grid instead, so just take the source rect
            // expanded by the transform magnitude.
            bx0 = bx0.min(cx);
            by0 = by0.min(cy);
            bx1 = bx1.max(cx);
            by1 = by1.max(cy);
        }
        let _ = (bx0, by0, bx1, by1);
        // Map every frame pixel inside a generous window; cheaper and exact.
        for y in 0..self.h as i32 {
            for x in 0..self.w as i32 {
                let dx = x as f32 + 0.5 - origin.0;
                let dy = y as f32 + 0.5 - origin.1;
                let sx = origin.0 + inv[0][0] * dx + inv[0][1] * dy - 0.5;
                let sy = origin.1 + inv[1][0] * dx + inv[1][1] * dy - 0.5;
                let cov = mask.sample_bilinear(sx, sy);
                if cov <= 0.0 {
                    continue;
                }
                let a = (cov * color.a).clamp(0.0, 1.0);
                if let Some(d) = self.at(x, y) {
                    let inv_a = 1.0 - a;
                    d[0] = color.r * a + d[0] * inv_a;
                    d[1] = color.g * a + d[1] * inv_a;
                    d[2] = color.b * a + d[2] * inv_a;
                    d[3] = a + d[3] * inv_a;
                }
            }
        }
    }

    /// Unpremultiplied 8-bit RGBA.
    pub fn to_rgba8(&self) -> Vec<u8> {
        let mut out = vec![0u8; self.w * self.h * 4];
        for (i, p) in self.px.iter().enumerate() {
            let a = p[3].clamp(0.0, 1.0);
            let (r, g, b) = if a > 1e-6 {
                (p[0] / a, p[1] / a, p[2] / a)
            } else {
                (0.0, 0.0, 0.0)
            };
            out[i * 4] = (r.clamp(0.0, 1.0) * 255.0).round() as u8;
            out[i * 4 + 1] = (g.clamp(0.0, 1.0) * 255.0).round() as u8;
            out[i * 4 + 2] = (b.clamp(0.0, 1.0) * 255.0).round() as u8;
            out[i * 4 + 3] = (a * 255.0).round() as u8;
        }
        out
    }

    /// Bounding box of pixels with alpha above `thresh`, inclusive-exclusive.
    pub fn ink_bbox(&self, thresh: f32) -> Option<(f32, f32, f32, f32)> {
        let mut x0 = self.w;
        let mut y0 = self.h;
        let mut x1 = 0usize;
        let mut y1 = 0usize;
        for y in 0..self.h {
            for x in 0..self.w {
                if self.px[y * self.w + x][3] > thresh {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x + 1);
                    y1 = y1.max(y + 1);
                }
            }
        }
        if x1 == 0 {
            None
        } else {
            Some((x0 as f32, y0 as f32, x1 as f32, y1 as f32))
        }
    }
}

#[derive(Clone, Debug)]
pub struct Mask {
    pub w: usize,
    pub h: usize,
    /// frame-space position of pixel (0,0)
    pub ox: i32,
    pub oy: i32,
    pub v: Vec<f32>,
}

impl Mask {
    pub fn new(w: usize, h: usize, ox: i32, oy: i32) -> Mask {
        Mask { w, h, ox, oy, v: vec![0.0; w * h] }
    }

    #[inline]
    pub fn sample_bilinear(&self, x: f32, y: f32) -> f32 {
        let fx = x - self.ox as f32;
        let fy = y - self.oy as f32;
        if fx < -1.0 || fy < -1.0 || fx > self.w as f32 || fy > self.h as f32 {
            return 0.0;
        }
        let x0 = fx.floor();
        let y0 = fy.floor();
        let tx = fx - x0;
        let ty = fy - y0;
        let get = |xi: i32, yi: i32| -> f32 {
            if xi < 0 || yi < 0 || xi >= self.w as i32 || yi >= self.h as i32 {
                0.0
            } else {
                self.v[yi as usize * self.w + xi as usize]
            }
        };
        let (x0, y0) = (x0 as i32, y0 as i32);
        let a = get(x0, y0) * (1.0 - tx) + get(x0 + 1, y0) * tx;
        let b = get(x0, y0 + 1) * (1.0 - tx) + get(x0 + 1, y0 + 1) * tx;
        a * (1.0 - ty) + b * ty
    }

    pub fn bbox(&self, thresh: f32) -> Option<(f32, f32, f32, f32)> {
        let mut x0 = self.w;
        let mut y0 = self.h;
        let mut x1 = 0usize;
        let mut y1 = 0usize;
        for y in 0..self.h {
            for x in 0..self.w {
                if self.v[y * self.w + x] > thresh {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x + 1);
                    y1 = y1.max(y + 1);
                }
            }
        }
        if x1 == 0 {
            None
        } else {
            Some((
                (self.ox + x0 as i32) as f32,
                (self.oy + y0 as i32) as f32,
                (self.ox + x1 as i32) as f32,
                (self.oy + y1 as i32) as f32,
            ))
        }
    }

    pub fn sum(&self) -> f64 {
        self.v.iter().map(|&v| v as f64).sum()
    }
}

/// Glyph coverage at `sub`x device resolution, before downsampling.
#[derive(Clone, Debug)]
pub struct HiMask {
    pub w: usize,
    pub h: usize,
    pub ox: i32,
    pub oy: i32,
    pub v: Vec<u8>,
}

impl HiMask {
    pub fn new(w: usize, h: usize, ox: i32, oy: i32) -> HiMask {
        HiMask { w, h, ox, oy, v: vec![0; w * h] }
    }

    /// Max-blend a glyph cell in (overlaps never double-darken).
    pub fn blit(&mut self, cell: &crate::atlas::Cell, x: i32, y: i32) {
        for row in 0..cell.h {
            let dy = y + row as i32 - self.oy;
            if dy < 0 || dy >= self.h as i32 {
                continue;
            }
            for col in 0..cell.w {
                let dx = x + col as i32 - self.ox;
                if dx < 0 || dx >= self.w as i32 {
                    continue;
                }
                let s = cell.cov[row * cell.w + col];
                let d = &mut self.v[dy as usize * self.w + dx as usize];
                if s > *d {
                    *d = s;
                }
            }
        }
    }

    pub fn downsample(&self, sub: i32) -> Mask {
        let sub = sub.max(1) as usize;
        let w = (self.w + sub - 1) / sub;
        let h = (self.h + sub - 1) / sub;
        let mut out = Mask::new(w, h, self.ox.div_euclid(sub as i32), self.oy.div_euclid(sub as i32));
        let inv = 1.0 / (sub * sub) as f32;
        for y in 0..h {
            for x in 0..w {
                let mut acc = 0.0f32;
                for sy in 0..sub {
                    let yy = y * sub + sy;
                    if yy >= self.h {
                        continue;
                    }
                    for sx in 0..sub {
                        let xx = x * sub + sx;
                        if xx >= self.w {
                            continue;
                        }
                        acc += self.v[yy * self.w + xx] as f32 / 255.0;
                    }
                }
                out.v[y * w + x] = acc * inv;
            }
        }
        // keep the downsample aligned to the hi-res origin
        out.ox = self.ox.div_euclid(sub as i32);
        out.oy = self.oy.div_euclid(sub as i32);
        out
    }

    /// Bounding box of non-zero coverage in hi-res coordinates.
    pub fn bbox(&self) -> Option<(i32, i32, i32, i32)> {
        let mut x0 = self.w;
        let mut y0 = self.h;
        let mut x1 = 0usize;
        let mut y1 = 0usize;
        for y in 0..self.h {
            for x in 0..self.w {
                if self.v[y * self.w + x] > 0 {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x + 1);
                    y1 = y1.max(y + 1);
                }
            }
        }
        if x1 == 0 {
            None
        } else {
            Some((self.ox + x0 as i32, self.oy + y0 as i32, self.ox + x1 as i32, self.oy + y1 as i32))
        }
    }
}

/// Separable Gaussian blur, padded by 3 sigma so nothing is clipped.
pub fn gaussian(mask: &Mask, sigma: f32) -> Mask {
    if sigma <= 0.0 {
        return mask.clone();
    }
    let radius = (3.0 * sigma).ceil() as i32;
    let mut tmp = Mask::new(
        mask.w + 2 * radius as usize,
        mask.h + 2 * radius as usize,
        mask.ox - radius,
        mask.oy - radius,
    );
    let n = (2 * radius + 1) as usize;
    let mut kernel = vec![0.0f32; n];
    let mut sum = 0.0;
    for (i, k) in kernel.iter_mut().enumerate() {
        let d = i as f32 - radius as f32;
        let v = (-(d * d) / (2.0 * sigma * sigma)).exp();
        *k = v;
        sum += v;
    }
    for k in kernel.iter_mut() {
        *k /= sum;
    }
    // horizontal: tmp index x maps to mask index x + i - 2*radius
    for y in 0..tmp.h {
        for x in 0..tmp.w {
            let mut acc = 0.0;
            for (i, k) in kernel.iter().enumerate() {
                let mx = x as i32 + i as i32 - 2 * radius;
                let my = y as i32 - radius;
                if mx >= 0 && my >= 0 && (mx as usize) < mask.w && (my as usize) < mask.h {
                    acc += mask.v[my as usize * mask.w + mx as usize] * k;
                }
            }
            tmp.v[y * tmp.w + x] = acc;
        }
    }
    let mut out = Mask::new(tmp.w, tmp.h, tmp.ox, tmp.oy);
    // vertical: out index y maps to tmp index y + i - radius
    for y in 0..out.h {
        for x in 0..out.w {
            let mut acc = 0.0;
            for (i, k) in kernel.iter().enumerate() {
                let my = y as i32 + i as i32 - radius;
                if my >= 0 && (my as usize) < tmp.h {
                    acc += tmp.v[my as usize * tmp.w + x] * k;
                }
            }
            out.v[y * out.w + x] = acc;
        }
    }
    out
}

/// Squared Euclidean distance transform (Felzenszwalb & Huttenlocher).
fn edt_squared(f: &[f32], w: usize, h: usize) -> Vec<f32> {
    let inf = 1e20f32;
    let mut grid = f.to_vec();
    let mut out = vec![0.0f32; w * h];
    let maxn = w.max(h) + 1;
    let mut d = vec![0.0f32; maxn];
    let mut v = vec![0usize; maxn];
    let mut z = vec![0.0f32; maxn + 1];
    // columns
    for x in 0..w {
        let mut col = vec![0.0f32; h];
        for y in 0..h {
            col[y] = grid[y * w + x];
        }
        dt_1d(&col, h, &mut d, &mut v, &mut z, inf);
        for y in 0..h {
            out[y * w + x] = d[y];
        }
    }
    // rows
    for y in 0..h {
        let mut row = vec![0.0f32; w];
        row.copy_from_slice(&out[y * w..y * w + w]);
        dt_1d(&row, w, &mut d, &mut v, &mut z, inf);
        out[y * w..y * w + w].copy_from_slice(&d[..w]);
    }
    out
}

fn dt_1d(f: &[f32], n: usize, d: &mut [f32], v: &mut [usize], z: &mut [f32], inf: f32) {
    let mut k = 0usize;
    v[0] = 0;
    z[0] = -inf;
    z[1] = inf;
    for q in 1..n {
        let mut s = intersection(f, q, v[k]);
        while s <= z[k] {
            if k == 0 {
                break;
            }
            k -= 1;
            s = intersection(f, q, v[k]);
        }
        if s <= z[k] {
            // q replaces the parabola at k = 0
            v[0] = q;
            z[0] = -inf;
            z[1] = inf;
            continue;
        }
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = inf;
    }
    k = 0;
    for q in 0..n {
        while z[k + 1] < q as f32 {
            k += 1;
        }
        let p = v[k];
        let dq = q as f32 - p as f32;
        d[q] = dq * dq + f[p];
    }
}

#[inline]
fn intersection(f: &[f32], q: usize, p: usize) -> f32 {
    let qf = q as f32;
    let pf = p as f32;
    ((f[q] + qf * qf) - (f[p] + pf * pf)) / (2.0 * qf - 2.0 * pf)
}

/// The 3px `-webkit-text-stroke`: a ring of half-width `radius` px centred on
/// the glyph outline, so it grows the glyph by `radius` and eats `radius` of
/// its edge. Computed from an exact signed distance field at hi-res.
pub fn stroke_ring_hi(hi: &HiMask, radius_px: f32, sub: i32) -> HiMask {
    let w = hi.w;
    let h = hi.h;
    let inf = 1e20f32;
    let mut inside_seed = vec![inf; w * h]; // distance to glyph
    let mut outside_seed = vec![inf; w * h]; // distance to background
    let mut any_in = false;
    let mut any_out = false;
    for i in 0..w * h {
        if hi.v[i] >= 128 {
            inside_seed[i] = 0.0;
            any_in = true;
        } else {
            outside_seed[i] = 0.0;
            any_out = true;
        }
    }
    if !any_in || !any_out {
        return HiMask::new(0, 0, 0, 0);
    }
    let d_out = edt_squared(&inside_seed, w, h); // for background px: distance to glyph
    let d_in = edt_squared(&outside_seed, w, h); // for glyph px: distance to background
    let r_hi = radius_px * sub as f32;
    // The ring's edges need a one *device* pixel antialiasing ramp, i.e. `sub`
    // hi-res pixels. A ramp of one hi-res pixel (0.25 device px) reads as a hard
    // ring: invisible on white type, obvious where a yellow line meets the blue
    // stroke.
    let subf = sub as f32;
    let ramp = subf;
    let mut ring = HiMask::new(w, h, hi.ox, hi.oy);
    for i in 0..w * h {
        let inside = hi.v[i] >= 128;
        let sdf = if inside { -d_in[i].sqrt() } else { d_out[i].sqrt() };
        let cov = ((r_hi + 0.5 * ramp - sdf.abs()) / ramp).clamp(0.0, 1.0);
        ring.v[i] = (cov * 255.0).round() as u8;
    }
    let _ = subf;
    ring
}

/// Convenience wrapper that returns the ring at device resolution.
pub fn stroke_ring(hi: &HiMask, radius_px: f32, sub: i32) -> Mask {
    stroke_ring_hi(hi, radius_px, sub).downsample(sub)
}

/// Analytic rounded rectangle coverage (1px ramp) for a box whose edges are
/// fractional, placed in frame coordinates: the mask starts at the floor of the
/// box's top-left.
///
/// The caption pill's height is fractional by construction (`2*14 + 31*1.25`
/// per line, so 66.75 and 105.5), and a browser paints a fractional box by
/// covering each row by the share of it the box overlaps: a row whose top edge
/// cuts it 25% down is 75% opaque, and the rows past the bottom edge get
/// nothing. Drawing the box as an integer rectangle has to choose, and no
/// choice matches both heights: rounding the height up draws the one-line pill
/// right and overshoots the two-line pill by a pixel, rounding it down does the
/// opposite. Painting every row by its own vertical overlap lands both heights
/// on the same bottom edge the browser lands on.
pub fn rounded_rect_mask(x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> Mask {
    let ox = x0.floor() as i32;
    let oy = y0.floor() as i32;
    let w = ((x1.ceil() as i32) - ox).max(1) as usize;
    let h = ((y1.ceil() as i32) - oy).max(1) as usize;
    let mut m = Mask::new(w, h, ox, oy);
    let (fw, fh) = ((x1 - x0).max(0.0), (y1 - y0).max(0.0));
    let r = r.min(fw / 2.0).min(fh / 2.0);
    let (cx, cy) = (x0 + fw / 2.0, y0 + fh / 2.0);
    for row in 0..h {
        let y = (oy + row as i32) as f32;
        // the share of this row the box covers; 1 for every interior row
        let vy = (y1.min(y + 1.0) - y0.max(y)).clamp(0.0, 1.0);
        if vy <= 0.0 {
            continue;
        }
        for col in 0..w {
            let px = (ox + col as i32) as f32 + 0.5 - cx;
            let py = y + 0.5 - cy;
            let qx = px.abs() - (fw / 2.0 - r);
            let qy = py.abs() - (fh / 2.0 - r);
            let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
            let sdf = outside + qx.max(qy).min(0.0) - r;
            // `min`, not a product: the 1px ramp below already carries the same
            // fraction on a fractional top edge (it reads 0.75 where the row is
            // 75% covered), so multiplying would darken the edge twice.
            m.v[row * w + col] = (0.5 - sdf).clamp(0.0, 1.0).min(vy);
        }
    }
    m
}

/// Analytic rounded rectangle coverage (1px ramp), local coordinates.
pub fn rounded_rect(w: usize, h: usize, r: f32) -> Vec<f32> {
    rounded_rect_mask(0.0, 0.0, w as f32, h as f32, r).v
}
