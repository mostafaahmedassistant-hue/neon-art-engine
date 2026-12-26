//! The overlay itself: the cute3d hook (two stroked lines with stacked
//! shadows), the caption pill (rounded, translucent, drop-shadowed) and the
//! tag, laid out and painted at 720x1280 exactly as `index.html` does with CSS.

use crate::atlas::Atlas;
use crate::font::Font;
use crate::layout::{self, Align, TextStyle};
use crate::raster::{self, Frame, Mask, Rgba};

pub const SUB: i32 = 4;

#[derive(Clone, Copy, Debug, Default)]
pub struct Rect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Rect {
    pub fn new(x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
        Rect { x0, y0, x1, y1 }
    }
    pub fn area(&self) -> f32 {
        (self.x1 - self.x0).max(0.0) * (self.y1 - self.y0).max(0.0)
    }
    pub fn intersect(&self, o: &Rect) -> Rect {
        Rect::new(
            self.x0.max(o.x0),
            self.y0.max(o.y0),
            self.x1.min(o.x1),
            self.y1.min(o.y1),
        )
    }
    pub fn overlap_ratio(&self, o: &Rect) -> f32 {
        let i = self.intersect(o);
        let a = self.area();
        if a <= 0.0 {
            0.0
        } else {
            i.area() / a
        }
    }
    pub fn contains(&self, o: &Rect) -> bool {
        o.x0 >= self.x0 && o.y0 >= self.y0 && o.x1 <= self.x1 && o.y1 <= self.y1
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Shadow {
    pub dx: f32,
    pub dy: f32,
    /// CSS blur radius; the Gaussian sigma is half of it
    pub blur: f32,
    pub color: Rgba,
}

#[derive(Clone, Debug)]
pub struct TextStyleFull {
    pub size: f32,
    pub letter_spacing: f32,
    pub line_height: f32,
    pub align: Align,
    pub color: Rgba,
    pub stroke: Option<(f32, Rgba)>,
    pub shadows: Vec<Shadow>,
}

#[derive(Clone, Copy, Debug)]
pub struct Transform {
    pub origin: (f32, f32),
    pub scale: f32,
    pub rotate_deg: f32,
}

#[derive(Clone, Debug)]
pub struct TextBlock {
    pub name: String,
    pub text: String,
    pub style: TextStyleFull,
    /// layout box, frame px
    pub x: f32,
    pub y: f32,
    pub w: f32,
    /// wrap width; None = no wrapping (hard newlines only)
    pub wrap: Option<f32>,
    pub transform: Option<Transform>,
}

#[derive(Clone, Debug)]
pub struct Pill {
    pub rect: Rect,
    pub radius: f32,
    pub color: Rgba,
    pub shadow: Option<Shadow>,
}

#[derive(Clone, Debug)]
pub enum Item {
    Text(TextBlock),
    Pill(Pill),
}

#[derive(Clone, Debug)]
pub struct OverlaySpec {
    pub width: usize,
    pub height: usize,
    pub items: Vec<Item>,
    pub face_zone: Option<Rect>,
    pub safe_zone: Option<Rect>,
}

#[derive(Clone, Debug)]
pub struct ItemMetrics {
    pub name: String,
    pub kind: &'static str,
    /// true for a container (the caption pill) whose own text sits inside it
    pub container: bool,
    pub rect: Option<Rect>,
    pub lines: Vec<LineMetrics>,
    pub overflow: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct LineMetrics {
    pub text: String,
    pub advance: f32,
    pub x: f32,
    pub baseline: f32,
}

pub struct Render {
    pub frame: Frame,
    pub items: Vec<ItemMetrics>,
    pub unsupported: Vec<char>,
    pub atlas_stats: (usize, usize),
}

// ---------------------------------------------------------------- geometry

/// The exact geometry `index.html` uses for the cute3d story overlay.
pub const HOOK_TOP: f32 = 40.0;
pub const HOOK_SIZE: f32 = 74.0;
pub const HOOK_LINE_HEIGHT: f32 = 0.98;
pub const HOOK_LETTER_SPACING: f32 = 2.0;
pub const HOOK_STROKE: f32 = 3.0;
pub const CAPTION_BOTTOM: f32 = 54.0;
pub const CAPTION_WIDTH: f32 = 632.0;
pub const CAPTION_PAD_V: f32 = 14.0;
pub const CAPTION_PAD_H: f32 = 26.0;
pub const CAPTION_SIZE: f32 = 31.0;
pub const CAPTION_LINE_HEIGHT: f32 = 1.25;
pub const CAPTION_RADIUS: f32 = 34.0;
pub const TAG_BOTTOM: f32 = 14.0;
pub const TAG_RIGHT: f32 = 18.0;
pub const TAG_SIZE: f32 = 19.0;
pub const TAG_LETTER_SPACING: f32 = 2.0;

pub const C_HOOK: Rgba = Rgba::new(1.0, 1.0, 1.0, 1.0);
pub const C_HOOK_2: Rgba = Rgba::new(1.0, 224.0 / 255.0, 102.0 / 255.0, 1.0);
pub const C_HOOK_STROKE: Rgba = Rgba::new(43.0 / 255.0, 108.0 / 255.0, 176.0 / 255.0, 1.0);
pub const C_CAPTION: Rgba = Rgba::new(36.0 / 255.0, 80.0 / 255.0, 122.0 / 255.0, 1.0);
pub const C_PILL: Rgba = Rgba::new(1.0, 1.0, 1.0, 0.9);
pub const C_TAG: Rgba = Rgba::new(36.0 / 255.0, 80.0 / 255.0, 122.0 / 255.0, 0.65);

pub fn hook_shadows() -> Vec<Shadow> {
    vec![
        Shadow { dx: 0.0, dy: 5.0, blur: 0.0, color: Rgba::rgb(43, 108, 176) },
        Shadow { dx: 0.0, dy: 10.0, blur: 0.0, color: Rgba::rgba(43, 108, 176, 0.35) },
        Shadow { dx: 0.0, dy: 14.0, blur: 28.0, color: Rgba::rgba(30, 80, 120, 0.35) },
    ]
}

pub fn pill_shadow() -> Shadow {
    Shadow { dx: 0.0, dy: 8.0, blur: 24.0, color: Rgba::rgba(30, 80, 120, 0.25) }
}

/// `easeOutBack`, as in cute3d.js.
pub fn ease_out_back(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    let c = 1.70158f32;
    1.0 + (c + 1.0) * (x - 1.0).powi(3) + c * (x - 1.0).powi(2)
}

/// The transform `beatDriver` puts on `#hook` at time `t` for a beat starting
/// at `beat_start` (pop-in over 0.55s, then a slow breathe and sway).
pub fn hook_transform(t: f32, beat_start: f32, hook_height: f32) -> Transform {
    let p = ((t - beat_start) / 0.55).clamp(0.0, 1.0);
    let pop_in = ease_out_back(p);
    let breathe = 1.0 + (t * 2.1).sin() * 0.012;
    Transform {
        origin: (360.0, HOOK_TOP + 0.4 * hook_height),
        scale: (pop_in * breathe).max(0.01),
        rotate_deg: (t * 1.4).sin() * 0.7,
    }
}

/// Build the cute3d overlay for one frame.
pub fn cute3d_spec(
    font: &Font,
    width: usize,
    height: usize,
    hook: &[String],
    caption: Option<&str>,
    tag: Option<&str>,
    t: Option<f32>,
) -> OverlaySpec {
    let mut items = Vec::new();
    let fw = width as f32;
    let fh = height as f32;

    // ---- hook: one block per line, each its own element (own text-shadow)
    if !hook.is_empty() {
        let lh = HOOK_LINE_HEIGHT * HOOK_SIZE;
        let hook_h = lh * hook.len() as f32;
        let transform = t.map(|t| hook_transform(t, 0.0, hook_h));
        for (i, line) in hook.iter().enumerate() {
            items.push(Item::Text(TextBlock {
                name: format!("hook.line{}", i + 1),
                text: line.clone(),
                style: TextStyleFull {
                    size: HOOK_SIZE,
                    letter_spacing: HOOK_LETTER_SPACING,
                    line_height: lh,
                    align: Align::Center,
                    color: if i == 0 { C_HOOK } else { C_HOOK_2 },
                    stroke: Some((HOOK_STROKE, C_HOOK_STROKE)),
                    shadows: hook_shadows(),
                },
                x: 0.0,
                y: HOOK_TOP + i as f32 * lh,
                w: fw,
                wrap: None,
                transform,
            }));
        }
    }

    // ---- caption pill + text
    if let Some(cap) = caption {
        if !cap.is_empty() {
            let style = TextStyle {
                size: CAPTION_SIZE,
                letter_spacing: 0.0,
                line_height: CAPTION_LINE_HEIGHT * CAPTION_SIZE,
                align: Align::Center,
            };
            let lines = layout::wrap(font, cap, &style, CAPTION_WIDTH);
            let n = lines.len().max(1) as f32;
            let pill_h = n * style.line_height + 2.0 * CAPTION_PAD_V;
            let pill_w = CAPTION_WIDTH + 2.0 * CAPTION_PAD_H;
            let pill_x = (fw - pill_w) / 2.0;
            let pill_y = fh - CAPTION_BOTTOM - pill_h;
            items.push(Item::Pill(Pill {
                rect: Rect::new(pill_x, pill_y, pill_x + pill_w, pill_y + pill_h),
                radius: CAPTION_RADIUS,
                color: C_PILL,
                shadow: Some(pill_shadow()),
            }));
            items.push(Item::Text(TextBlock {
                name: "caption".into(),
                text: cap.to_string(),
                style: TextStyleFull {
                    size: CAPTION_SIZE,
                    letter_spacing: 0.0,
                    line_height: style.line_height,
                    align: Align::Center,
                    color: C_CAPTION,
                    stroke: None,
                    shadows: Vec::new(),
                },
                x: pill_x + CAPTION_PAD_H,
                y: pill_y + CAPTION_PAD_V,
                w: CAPTION_WIDTH,
                wrap: Some(CAPTION_WIDTH),
                transform: None,
            }));
        }
    }

    // ---- tag: absolutely positioned bottom-right, shrink to fit
    if let Some(tag) = tag {
        if !tag.is_empty() {
            let style = TextStyle {
                size: TAG_SIZE,
                letter_spacing: TAG_LETTER_SPACING,
                line_height: TextStyle::normal_line_height(font, TAG_SIZE),
                align: Align::Left,
            };
            let w = layout::measure(font, tag, &style);
            let h = style.line_height;
            items.push(Item::Text(TextBlock {
                name: "tag".into(),
                text: tag.to_string(),
                style: TextStyleFull {
                    size: TAG_SIZE,
                    letter_spacing: TAG_LETTER_SPACING,
                    line_height: h,
                    align: Align::Left,
                    color: C_TAG,
                    stroke: None,
                    shadows: Vec::new(),
                },
                x: fw - TAG_RIGHT - w,
                y: fh - TAG_BOTTOM - h,
                w,
                wrap: None,
                transform: None,
            }));
        }
    }

    OverlaySpec { width, height, items, face_zone: None, safe_zone: None }
}

// ---------------------------------------------------------------- painting

fn offset_mask(m: &Mask, dx: f32, dy: f32) -> Mask {
    Mask {
        w: m.w,
        h: m.h,
        ox: m.ox + dx.round() as i32,
        oy: m.oy + dy.round() as i32,
        v: m.v.clone(),
    }
}

/// Everything that decides the glyph mask of a block. The element transform is
/// deliberately not part of it: it is applied after the cached mask is built.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct CacheKey {
    name: String,
    text: String,
    size_q: u32,
    ls_q: i32,
    lh_q: u32,
    x_q: i32,
    y_q: i32,
    w_q: u32,
    wrap_q: i32,
    stroke_q: u32,
    align_q: u8,
}

struct CachedMasks {
    fill: raster::HiMask,
    ring: Option<raster::HiMask>,
    last_used: u64,
}

/// A renderer that keeps the glyph atlas and the last few blocks' hi-res masks
/// between frames. Films render one overlay per frame with the same strings, so
/// this is what makes per-frame cost a few milliseconds instead of tens.
pub struct Renderer<'a> {
    font: &'a Font,
    atlas: Atlas,
    cache: std::collections::BTreeMap<CacheKey, CachedMasks>,
    tick: u64,
    pub cache_capacity: usize,
}

impl<'a> Renderer<'a> {
    pub fn new(font: &'a Font) -> Renderer<'a> {
        Renderer {
            font,
            atlas: Atlas::new(SUB),
            cache: std::collections::BTreeMap::new(),
            tick: 0,
            cache_capacity: 8,
        }
    }

    pub fn font(&self) -> &Font {
        self.font
    }

    /// Glyphs rasterised and glyph-cell reuses so far (cache health).
    pub fn atlas_stats(&self) -> (usize, usize) {
        (self.atlas.rasterised, self.atlas.reused)
    }

    pub fn render(&mut self, spec: &OverlaySpec) -> Render {
        let mut frame = Frame::new(spec.width, spec.height);
        let mut unsupported = Vec::new();
        let mut items = Vec::new();
        for item in &spec.items {
            match item {
                Item::Text(b) => items.push(self.paint_text(&mut frame, b, &mut unsupported)),
                Item::Pill(p) => items.push(paint_pill(&mut frame, p)),
            }
        }
        Render { frame, items, unsupported, atlas_stats: self.atlas_stats() }
    }

    fn key(block: &TextBlock) -> CacheKey {
        CacheKey {
            name: block.name.clone(),
            text: block.text.clone(),
            size_q: (block.style.size * 100.0).round() as u32,
            ls_q: (block.style.letter_spacing * 100.0).round() as i32,
            lh_q: (block.style.line_height * 100.0).round() as u32,
            x_q: (block.x * 100.0).round() as i32,
            y_q: (block.y * 100.0).round() as i32,
            w_q: (block.w * 100.0).round() as u32,
            wrap_q: block.wrap.map(|w| (w * 100.0).round() as i32).unwrap_or(-1),
            stroke_q: block.style.stroke.map(|(w, _)| (w * 100.0).round() as u32).unwrap_or(0),
            align_q: match block.style.align {
                Align::Left => 0,
                Align::Center => 1,
                Align::Right => 2,
            },
        }
    }

    /// The block's glyph mask and stroke ring at hi-res, built once per string.
    fn block_masks(
        &mut self,
        block: &TextBlock,
        lines: &[layout::Line],
    ) -> Option<(raster::HiMask, Option<raster::HiMask>)> {
        let key = Self::key(block);
        self.tick += 1;
        if let Some(c) = self.cache.get_mut(&key) {
            c.last_used = self.tick;
            return Some((c.fill.clone(), c.ring.clone()));
        }
        let sub = self.atlas.sub;
        let style = TextStyle {
            size: block.style.size,
            letter_spacing: block.style.letter_spacing,
            line_height: block.style.line_height,
            align: block.style.align,
        };
        let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        for line in lines {
            for g in &line.glyphs {
                let pen_hi = (g.x * sub as f32).round() as i32;
                let base_hi = (g.y * sub as f32).round() as i32;
                let cell = self.atlas.cell(self.font, g.id, style.size, pen_hi, base_hi);
                if cell.w == 0 || cell.h == 0 {
                    continue;
                }
                let gx0 = pen_hi + cell.xmin;
                let gy0 = base_hi - cell.top;
                x0 = x0.min(gx0);
                y0 = y0.min(gy0);
                x1 = x1.max(gx0 + cell.w as i32);
                y1 = y1.max(gy0 + cell.h as i32);
            }
        }
        if x1 <= x0 {
            return None;
        }
        // align the hi-res origin to a multiple of `sub` so downsampling lines up
        x0 = x0.div_euclid(sub) * sub;
        y0 = y0.div_euclid(sub) * sub;
        let mut hi = raster::HiMask::new((x1 - x0) as usize, (y1 - y0) as usize, x0, y0);
        for line in lines {
            for g in &line.glyphs {
                let pen_hi = (g.x * sub as f32).round() as i32;
                let base_hi = (g.y * sub as f32).round() as i32;
                let cell = self.atlas.cell(self.font, g.id, style.size, pen_hi, base_hi);
                if cell.w == 0 || cell.h == 0 {
                    continue;
                }
                hi.blit(cell, pen_hi + cell.xmin, base_hi - cell.top);
            }
        }
        let ring = block
            .style
            .stroke
            .as_ref()
            .map(|(w, _)| raster::stroke_ring_hi(&hi, w * 0.5, sub));
        // bounded cache: drop the least recently used entry
        if self.cache.len() >= self.cache_capacity {
            if let Some(old) = self
                .cache
                .iter()
                .min_by_key(|(_, v)| v.last_used)
                .map(|(k, _)| k.clone())
            {
                self.cache.remove(&old);
            }
        }
        self.cache.insert(
            key,
            CachedMasks { fill: hi.clone(), ring: ring.clone(), last_used: self.tick },
        );
        Some((hi, ring))
    }

    fn paint_text(
        &mut self,
        frame: &mut Frame,
        block: &TextBlock,
        unsupported: &mut Vec<char>,
    ) -> ItemMetrics {
        let style = TextStyle {
            size: block.style.size,
            letter_spacing: block.style.letter_spacing,
            line_height: block.style.line_height,
            align: block.style.align,
        };
        let lines = layout::layout(self.font, &block.text, &style, block.x, block.w, block.y, block.wrap);
        for ch in block.text.chars() {
            if ch != '\n' && ch != ' ' && !self.font.has_char(ch) && !unsupported.contains(&ch) {
                unsupported.push(ch);
            }
        }
        let mut metrics = ItemMetrics {
            name: block.name.clone(),
            kind: "text",
            container: false,
            rect: None,
            lines: lines
                .iter()
                .map(|l| LineMetrics {
                    text: l.text.clone(),
                    advance: l.width,
                    x: l.x,
                    baseline: l.baseline,
                })
                .collect(),
            overflow: lines
                .iter()
                .filter(|l| l.width > block.w + 0.01)
                .map(|l| l.text.clone())
                .collect(),
        };

        let Some((hi, ring)) = self.block_masks(block, &lines) else {
            return metrics;
        };
        let sub = self.atlas.sub;

        // The element transform is applied to the glyph mask at hi-res, so a
        // scaled hook is rasterised at its scaled size (crisp), the way a
        // browser renders text through a transform, instead of resampling a
        // 1x bitmap.
        let tf = block.transform;
        let scale = tf.map(|t| t.scale).unwrap_or(1.0);
        let mut fill_hi = hi;
        let mut stroke_hi = ring;
        if let Some(t) = &tf {
            fill_hi = transform_hi(&fill_hi, t, sub);
            stroke_hi = stroke_hi.map(|s| transform_hi(&s, t, sub));
        }
        let fill = fill_hi.downsample(sub);
        let stroke = stroke_hi.map(|s| s.downsample(sub));

        // shadows: CSS paints the first shadow last (on top of the others).
        // They are cast from the fill, not the stroke, and their offsets and
        // blur scale with the element transform.
        for sh in block.style.shadows.iter().rev() {
            let mut m = offset_mask(&fill, sh.dx * scale, sh.dy * scale);
            if sh.blur > 0.0 {
                m = raster::gaussian(&m, sh.blur * 0.5 * scale);
            }
            frame.over_mask(&m, sh.color);
        }

        // fill, then the stroke ring on top (Blink paints fill then stroke)
        frame.over_mask(&fill, block.style.color);
        if let (Some(s), Some((_, col))) = (&stroke, &block.style.stroke) {
            frame.over_mask(s, *col);
        }

        let mut rect = fill.bbox(0.0).map(|b| Rect::new(b.0, b.1, b.2, b.3));
        if let (Some(r), Some(s)) = (rect, &stroke) {
            if let Some(sb) = s.bbox(0.0) {
                rect = Some(Rect::new(r.x0.min(sb.0), r.y0.min(sb.1), r.x1.max(sb.2), r.y1.max(sb.3)));
            }
        }
        metrics.rect = rect;
        metrics
    }
}

fn paint_pill(frame: &mut Frame, pill: &Pill) -> ItemMetrics {
    // Fractional box, painted the way the browser paints one: rows carry the
    // share of themselves the box covers, so a 66.75px pill and a 105.5px pill
    // both end on the same bottom edge. See `raster::rounded_rect_mask`.
    let mask = raster::rounded_rect_mask(
        pill.rect.x0,
        pill.rect.y0,
        pill.rect.x1,
        pill.rect.y1,
        pill.radius,
    );
    if let Some(sh) = &pill.shadow {
        let mut m = offset_mask(&mask, sh.dx, sh.dy);
        if sh.blur > 0.0 {
            m = raster::gaussian(&m, sh.blur * 0.5);
        }
        frame.over_mask(&m, sh.color);
    }
    frame.over_mask(&mask, pill.color);
    ItemMetrics {
        name: "caption.pill".into(),
        kind: "pill",
        container: true,
        rect: Some(pill.rect),
        lines: Vec::new(),
        overflow: Vec::new(),
    }
}

/// Resample a hi-res mask through the element transform (inverse mapping with
/// bilinear sampling at `sub`x resolution).
fn transform_hi(hi: &raster::HiMask, tf: &Transform, sub: i32) -> raster::HiMask {
    let (ox, oy) = tf.origin;
    let rad = tf.rotate_deg.to_radians();
    let (c, sn) = (rad.cos(), rad.sin());
    let s = if tf.scale.abs() < 1e-6 { 1e-6 } else { tf.scale };
    let (hx, hy) = (ox * sub as f32, oy * sub as f32);
    let mut bx0 = f32::MAX;
    let mut by0 = f32::MAX;
    let mut bx1 = f32::MIN;
    let mut by1 = f32::MIN;
    for (x, y) in [
        (hi.ox as f32, hi.oy as f32),
        ((hi.ox + hi.w as i32) as f32, hi.oy as f32),
        (hi.ox as f32, (hi.oy + hi.h as i32) as f32),
        ((hi.ox + hi.w as i32) as f32, (hi.oy + hi.h as i32) as f32),
    ] {
        let dx = (x - hx) * s;
        let dy = (y - hy) * s;
        let px = hx + c * dx - sn * dy;
        let py = hy + sn * dx + c * dy;
        bx0 = bx0.min(px);
        by0 = by0.min(py);
        bx1 = bx1.max(px);
        by1 = by1.max(py);
    }
    let x0 = (bx0.floor() as i32).div_euclid(sub) * sub - sub;
    let y0 = (by0.floor() as i32).div_euclid(sub) * sub - sub;
    let w = (((bx1.ceil() as i32) - x0) as usize) + 2 * sub as usize;
    let h = (((by1.ceil() as i32) - y0) as usize) + 2 * sub as usize;
    let mut out = raster::HiMask::new(w, h, x0, y0);
    // inverse of R*S
    let (ic, isn) = (c / s, -sn / s);
    for y in 0..h {
        for x in 0..w {
            let dx = (x0 + x as i32) as f32 + 0.5 - hx;
            let dy = (y0 + y as i32) as f32 + 0.5 - hy;
            let sx = hx + ic * dx - isn * dy;
            let sy = hy + isn * dx + ic * dy;
            out.v[y * w + x] = (sample_hi(hi, sx, sy) * 255.0).round() as u8;
        }
    }
    out
}

fn sample_hi(hi: &raster::HiMask, x: f32, y: f32) -> f32 {
    let fx = x - 0.5 - hi.ox as f32;
    let fy = y - 0.5 - hi.oy as f32;
    if fx < -1.0 || fy < -1.0 || fx > hi.w as f32 || fy > hi.h as f32 {
        return 0.0;
    }
    let x0 = fx.floor() as i32;
    let y0 = fy.floor() as i32;
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;
    let get = |xi: i32, yi: i32| -> f32 {
        if xi < 0 || yi < 0 || xi >= hi.w as i32 || yi >= hi.h as i32 {
            0.0
        } else {
            hi.v[yi as usize * hi.w + xi as usize] as f32 / 255.0
        }
    };
    let a = get(x0, y0) * (1.0 - tx) + get(x0 + 1, y0) * tx;
    let b = get(x0, y0 + 1) * (1.0 - tx) + get(x0 + 1, y0 + 1) * tx;
    a * (1.0 - ty) + b * ty
}

/// One-shot render. For a film, hold a [`Renderer`] instead so glyph masks are
/// reused between frames.
pub fn render(spec: &OverlaySpec, font: &Font) -> Render {
    Renderer::new(font).render(spec)
}
