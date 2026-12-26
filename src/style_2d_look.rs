//! The 2D look layer - how a 2D film is painted.
//!
//! Three looks, one path: the rig, the camera, the blinks and the caption are untouched. The look
//! only decides how the frame is painted, so a film picks one with `style <name>` under a shot and
//! everything else in the file keeps working. No `style` line is the plain path, unchanged.
//!
//!   style issen     anime action: cel bands, ink outline, dark grade, electric blue / blood red
//!   style cartoon   flat western cartoon: flat colour, thick warm outline, bright daylight
//!   style shader    shader-painted anime: painted fills, soft gradients, glow and light bleed

use crate::canvas::Canvas;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look { Plain, Issen, Cartoon, Shader }

impl Look {
    pub fn of(name: &str) -> Option<Look> {
        match name {
            "" | "plain" | "default" => Some(Look::Plain),
            "issen" => Some(Look::Issen),
            "cartoon" => Some(Look::Cartoon),
            "shader" => Some(Look::Shader),
            _ => None,
        }
    }
    pub fn id(self) -> &'static str {
        match self { Look::Plain => "plain", Look::Issen => "issen", Look::Cartoon => "cartoon", Look::Shader => "shader" }
    }
    /// The named looks a film may ask for, for --list-looks and the error message.
    pub const NAMES: [&'static str; 3] = ["issen", "cartoon", "shader"];
    /// Cel bands. 0 is a smooth gradient fill (no banding at all).
    fn bands(self) -> u32 { match self { Look::Issen => 3, Look::Cartoon => 4, _ => 0 } }
    /// Ink outline width in pixels, 0 for none.
    fn outline(self) -> f32 {
        match self { Look::Issen => 3.0, Look::Cartoon => 5.0, _ => 0.0 } }
    /// The edge strength an outline needs. The rule is silhouette and major shape boundaries only:
    /// a low threshold inks every shading edge and the figure gets double lines and stray dashes.
    fn edge_thr(self) -> f32 { match self { Look::Issen => 0.12, Look::Cartoon => 0.16, _ => 0.10 } }
    /// The luma is smoothed before the edge is measured, so a fold is not an edge and a 2-pixel
    /// shading step does not become a scratch across a cheek.
    fn edge_blur(self) -> usize { match self { Look::Issen => 3, Look::Cartoon => 4, _ => 2 } }
    /// The smallest run of ink that is allowed to survive. A stray segment anywhere is a defect,
    /// not a style: a rain drop, a fold and a highlight are all smaller than this.
    fn ink_min(self) -> usize { match self { Look::Issen => 900, Look::Cartoon => 1200, _ => 0 } }
    /// The darkest a painted shadow may go, and the colour it floors toward: a shadow is a shape,
    /// never a black slab.
    fn shadow_floor(self) -> (f32, [f32; 3]) {
        match self {
            Look::Cartoon => (0.18, [0.30, 0.28, 0.34]),
            Look::Issen => (0.16, [0.07, 0.11, 0.24]),
            _ => (0.0, [0.0, 0.0, 0.0]),
        }
    }
    fn outline_col(self) -> [f32; 3] {
        match self { Look::Issen => [0.016, 0.024, 0.055], Look::Cartoon => [0.16, 0.10, 0.07], _ => [0.0, 0.0, 0.0] }
    }
    fn saturate(self) -> f32 { match self { Look::Issen => 1.30, Look::Cartoon => 1.34, Look::Shader => 1.12, Look::Plain => 1.0 } }
    fn contrast(self) -> f32 { match self { Look::Issen => 1.12, Look::Cartoon => 1.05, Look::Shader => 1.04, Look::Plain => 1.0 } }
    fn brighten(self) -> f32 { match self { Look::Cartoon => 1.08, Look::Shader => 1.02, _ => 1.0 } }
    fn gamma(self) -> f32 { match self { Look::Issen => 1.04, _ => 1.0 } }
    /// Shadow tint and how far the shadows are pulled toward it.
    fn tint(self) -> ([f32; 3], f32) {
        match self { Look::Issen => ([0.03, 0.06, 0.18], 0.30), Look::Shader => ([0.10, 0.06, 0.20], 0.20), _ => ([0.0, 0.0, 0.0], 0.0) }
    }
    /// Bright pass: the luma above which a pixel blooms, and how much of the blurred bloom is added.
    fn glow(self) -> (f32, f32) {
        match self { Look::Issen => (0.62, 0.62), Look::Cartoon => (0.92, 0.10), Look::Shader => (0.55, 0.55), Look::Plain => (1.1, 0.0) }
    }
    /// Screen a blurred copy of the frame back over it: the soft light bleed of a painted fill.
    fn bleed(self) -> f32 { match self { Look::Shader => 0.34, Look::Issen => 0.10, _ => 0.0 } }
    /// Rim light: cool key from the left, warm fill from the right, scaled by luma.
    fn rim(self) -> ([f32; 3], [f32; 3], f32) {
        match self { Look::Issen => ([0.16, 0.55, 1.00], [1.00, 0.16, 0.20], 0.30), _ => ([0.0; 3], [0.0; 3], 0.0) }
    }
}

fn luma(c: [f32; 3]) -> f32 { 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2] }

/// One separable box blur pass over an RGB f32 buffer. Three of these approximate a gaussian.
fn box_pass(px: &[f32], w: usize, h: usize, r: usize, tmp: &mut [f32], out: &mut [f32]) {
    if r == 0 { out.copy_from_slice(px); return; }
    let n = (2 * r + 1) as f32;
    for y in 0..h {
        for ch in 0..3 {
            let mut acc = 0.0;
            for x in 0..=r.min(w - 1) { acc += px[(y * w + x) * 3 + ch]; }
            for x in 0..w {
                tmp[(y * w + x) * 3 + ch] = acc / n;
                let add = (x + r + 1).min(w - 1);
                let sub = x.saturating_sub(r);
                acc += px[(y * w + add) * 3 + ch] - px[(y * w + sub) * 3 + ch];
            }
        }
    }
    for x in 0..w {
        for ch in 0..3 {
            let mut acc = 0.0;
            for y in 0..=r.min(h - 1) { acc += tmp[(y * w + x) * 3 + ch]; }
            for y in 0..h {
                out[(y * w + x) * 3 + ch] = acc / n;
                let add = (y + r + 1).min(h - 1);
                let sub = y.saturating_sub(r);
                acc += tmp[(add * w + x) * 3 + ch] - tmp[(sub * w + x) * 3 + ch];
            }
        }
    }
}

fn blur1(src: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    if r == 0 { return src.to_vec(); }
    let n = (2 * r + 1) as f32;
    let mut a = src.to_vec();
    let mut tmp = vec![0.0f32; src.len()];
    let mut out = vec![0.0f32; src.len()];
    for y in 0..h {
        let mut acc = 0.0;
        for x in 0..=r.min(w - 1) { acc += a[y * w + x]; }
        for x in 0..w {
            tmp[y * w + x] = acc / n;
            acc += a[y * w + (x + r + 1).min(w - 1)] - a[y * w + x.saturating_sub(r)];
        }
    }
    for x in 0..w {
        let mut acc = 0.0;
        for y in 0..=r.min(h - 1) { acc += tmp[y * w + x]; }
        for y in 0..h {
            out[y * w + x] = acc / n;
            acc += tmp[(y + r + 1).min(h - 1) * w + x] - tmp[y.saturating_sub(r) * w + x];
        }
    }
    out
}

fn blur3(px: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    let mut a = px.to_vec();
    let mut b = vec![0.0f32; px.len()];
    let mut t = vec![0.0f32; px.len()];
    for _ in 0..3 {
        box_pass(&a, w, h, r, &mut t, &mut b);
        std::mem::swap(&mut a, &mut b);
    }
    a
}

/// Paint the frame in this look. Runs on the composed frame before the caption goes on, so the type
/// stays crisp and its contrast rule measures type against paint, not type against a filter.
pub fn grade(c: &mut Canvas, look: Look, w: usize, h: usize, face: (f32, f32, f32, f32)) {
    if look == Look::Plain { return; }
    let (bands, outline, ocol) = (look.bands(), look.outline(), look.outline_col());
    let (sat, con, bright, gam) = (look.saturate(), look.contrast(), look.brighten(), look.gamma());
    let (tint, tw) = look.tint();
    let (gthr, gam_gain) = look.glow();
    let bleed = look.bleed();
    let (rim_cool, rim_warm, rim_k) = look.rim();

    let px = c.pixels_mut();
    let n = w * h;
    // The ink is measured on the DRAWING, not on what the look did to it. The cel bands and the
    // shadow floor are tone quantisers: on a smooth glow they step, and an edge test run on the
    // graded frame then inks those steps as lines that belong to nothing - a horizontal line across
    // the whole frame at the height of one band. Keep the paint's own luma for the edge test.
    let mut paint = vec![0.0f32; n];
    for i in 0..n {
        let a = px[i * 4 + 3];
        let mut col = [px[i * 4], px[i * 4 + 1], px[i * 4 + 2]];
        if a > 0.003 { for k in 0..3 { col[k] /= a; } }
        paint[i] = luma(col);
    }
    let mut base = vec![0.0f32; n * 3];
    for i in 0..n {
        let a = px[i * 4 + 3];
        let mut col = [px[i * 4], px[i * 4 + 1], px[i * 4 + 2]];
        if a > 0.003 { for k in 0..3 { col[k] /= a; } }
        // grade: contrast about mid grey, then saturation about the pixel's own luma
        let l0 = luma(col);
        for k in 0..3 { col[k] = ((col[k] - 0.5) * con + 0.5) * bright; }
        let l1 = luma(col);
        for k in 0..3 { col[k] = l1 + (col[k] - l1) * sat; }
        if gam != 1.0 { for k in 0..3 { col[k] = col[k].max(0.0).powf(gam); } }
        if tw > 0.0 {
            let sh = (1.0 - l1.max(0.0).min(1.0)).powf(2.4) * tw;
            for k in 0..3 { col[k] = col[k] * (1.0 - sh) + tint[k] * sh; }
        }
        // rim light, left cool and right warm, only where there is paint to catch it
        if rim_k > 0.0 {
            let fx = i % w;
            let side = fx as f32 / w as f32;
            let catch = l1.max(0.0).min(1.0).powf(2.0) * rim_k;
            for k in 0..3 {
                col[k] += rim_cool[k] * (1.0 - side) * catch + rim_warm[k] * side * catch;
            }
        }
        // cel bands: quantise the luma and carry the hue with it, but only where the picture has
        // tone to band. A ground shadow and a dark wall keep their gradient: quantising them turns
        // a soft shadow into a hard black slab with a cut edge.
        if bands > 0 {
            let l = luma(col).max(0.0);
            // A hard quantiser on a smooth vertical glow rules a straight line across the frame at a
            // constant height - the wall and the coat step together, because both sit in the same tone
            // band at that height. So the step is spread over about six luma levels: the bands still
            // read flat, and there is no contour to see. The band count and strength are untouched:
            // lowering those would flatten the look instead of fixing the edge.
            let x = l * bands as f32;
            let i0 = x.floor();
            let f = x - i0;
            let w2 = (0.0235 * bands as f32).min(0.6);
            let t = if f <= 0.0 { 0.0 } else if f >= w2 { 1.0 } else { let u = f / w2; u * u * (3.0 - 2.0 * u) };
            let q = ((i0 - 0.5 + t) / bands as f32).max(0.0);
            let k = if l > 0.0001 { q / l } else { 0.0 };
            let wb = ((l - 0.16) / 0.22).max(0.0).min(1.0);
            for c2 in 0..3 {
                let banded = col[c2] * k * 0.82 + col[c2] * 0.18;
                col[c2] = col[c2] * (1.0 - wb) + banded * wb;
            }
        }
        // a shadow is a shape, not a black slab: floor the darkest paint at the look's colour,
        // after the bands, so nothing the picture paints lands at zero
        let (floor_l, floor_c) = look.shadow_floor();
        if floor_l > 0.0 {
            let l = luma(col).max(0.0);
            if l < floor_l {
                let w = (1.0 - l / floor_l).min(1.0);
                for k in 0..3 { col[k] = col[k] * (1.0 - w) + floor_c[k] * w; }
            }
        }
        for k in 0..3 { base[i * 3 + k] = col[k].max(0.0).min(1.0); }
    }

    // light bleed: screen a blurred copy back over the paint
    if bleed > 0.0 {
        let bl = blur3(&base, w, h, 14);
        for i in 0..n * 3 {
            let b = bl[i].max(0.0).min(1.0) * bleed;
            base[i] = 1.0 - (1.0 - base[i]) * (1.0 - b);
        }
    }

    // ink outline: silhouette and major shape boundaries only. The luma is smoothed first, then an
    // edge must be strong AND connected to another strong edge (hysteresis), which is what stops a
    // 2-pixel shading step becoming a scratch across a cheek.
    if outline > 0.0 {
        let mut lum = paint.clone();
        // Smooth the luma before the edge test. A boundary whose contrast wobbles along its length
        // otherwise inks in dashes where it dips under the threshold, and a dashed hem is a defect.
        // Smoothing evens the contrast along the boundary so the line runs whole, and it also drops
        // the single-pixel speckle that has nothing to do with the drawing.
        let lum = blur1(&lum, w, h, 1);
        // The edge is measured over a WIDE baseline, not pixel to pixel: a real boundary (a
        // silhouette, a major shape) holds across `b` pixels, a rain line or a 2-pixel shading step
        // does not. This is what keeps the ink on the drawing and off the weather.
        let b = look.edge_blur().max(1);
        let thr = look.edge_thr();
        let mut grad = vec![0.0f32; n];
        let mut loc = vec![0.0f32; n];
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let i = y * w + x;
                // the wide test says "this is a real boundary, not weather"
                if x >= b && x + b < w && y >= b && y + b < h {
                    let gx = (lum[i + b] - lum[i - b]).abs();
                    let gy = (lum[i + w * b] - lum[i - w * b]).abs();
                    // The axis maximum, not the sum. A real boundary is a step in ONE direction. Adding
                    // the two axes lets two weak gradients - a soft edge across the frame plus the
                    // glow's own falloff up it - pass the gate together and ink a line that belongs to
                    // neither, which is how a ruled line appeared across the wall and the coat.
                    grad[i] = gx.max(gy);
                }
                // the local test says where exactly the line goes: it keeps the ink a CONTOUR, so a
                // thin limb is outlined and never filled in solid
                loc[i] = (lum[i + 1] - lum[i - 1]).abs() + (lum[i + w] - lum[i - w]).abs();
            }
        }
        // The smoothing above is what keeps a boundary from inking in dashes; the gate stays at a
        // fraction of the threshold so the soft shading contours (a cheek, a fold) keep their ink.
        let weak = thr * 0.80;
        // no hysteresis and no size floor: a stray dash is killed by the wide-baseline gate, and a
        // size floor would delete exactly the small ink the face is made of
        const MASS_RULE: bool = false;
        const ERODE_RULE: bool = false; // measured: fails all three bars, see notes
        const COMP_RULE: bool = false;
        // THE TICK BESIDE HER HAND: three rules measured, all three dead. Do not add a fourth
        // without reading this.
        //
        // The defect: at frame 20 of the proof, a 7x7 black block sits beside her right hand in
        // issen and cartoon. It is a 2 px stray dash in the source art just outside the hand's
        // edge, which the thicken step below (a max filter) inflates to the width of the outline.
        //
        // 1. Mass rule (MASS_RULE): keep ink only where the paint under it has a body of dark
        //    pixels. Kills the block and leaves her outline, but also kills set ink - the facade
        //    studs and the thin facade lines - 25,812 px changed on cartoon f20, 58,337 on issen.
        //    It cannot tell a stud on flat dark wall from a rim shadow beside the hand.
        // 2. Erosion (ERODE_RULE), drop ink deeper than 2.5 px inside the mask. Hollows her
        //    outline to a 1 px ring (figure box -13% cartoon), hollows the window frames (-80% in
        //    one crop) and leaves the block as a black ring, not gone. Worse than the tick.
        // 3. Raw-edge component floor (COMP_RULE), drop 8-connected components under 12 px before
        //    the thicken. This one works on all three bars - outline intact, window frames
        //    pixel-identical, block gone - and it still cannot ship, because it also eats the
        //    sky's dark speck field (issen 76 to 66 components at f20) and every removed speck
        //    uncovers a white fleck: those specks are ink sitting on the paint's own highlight.
        //    Removing a dot does not restore sky, it exposes the highlight under it, so the sky
        //    reads speckled white instead of speckled dark.
        //
        // The lesson, which is the part worth keeping: no ink-removal rule can touch this speck
        // field, at any stage or by any shape measure, because the speck and the highlight are
        // the same mark seen from two sides. The clean fix is to remove the 2 px dash from the
        // source art, not to teach the renderer to recognise it.
        let mut grow = vec![false; n];
        for i in 0..n { grow[i] = grad[i] > weak && loc[i] > 0.05; }
        // Ink belongs to a shape, and a shape has mass. A small rim shadow beside the drawing has a
        // strong edge and a couple of dozen dark pixels and nothing else, so ink drawn round it becomes
        // a solid black block - the one thing a shadow must never read as. A silhouette, a window
        // mullion, a coat and a hem all have real dark mass behind them. So an ink point only survives
        // when its own dark side is a body of paint and not a pocket: count the darker pixels in a
        // small window and drop the point when there is nothing there to outline. This is a shape test,
        // not a contrast test, which is why it can tell a rim shadow from a small silhouette when no
        // threshold on the gradient can.
        {
            let mut mass = vec![false; n];
            for y in 7..h - 7 {
                for x in 7..w - 7 {
                    let i = y * w + x;
                    if !grow[i] { continue; }
                    let pv = paint[i];
                    let mut c = 0u32;
                    for dy in 0..15 {
                        let row = (y + dy - 7) * w + x - 7;
                        for dx in 0..15 {
                            if paint[row + dx] < pv - 0.10 { c += 1; }
                        }
                    }
                    mass[i] = c >= 60;
                }
            }
            // DISABLED: measured on frame 20 it removes the 7x7 block beside the hand but also drops
            // the facade's stud marks and thin facade lines (set ink), so it fails the untouched-set bar.
            // Kept inert so the tree reproduces the shipped 08:48 look.
            if MASS_RULE { for i in 0..n { if grow[i] && !mass[i] { grow[i] = false; } } }
        }
        // Raw-edge component filter, before any thicken: a real line in this drawing is a long
        // component; a stray mark is a short one. Drop raw-edge components under 12 px so the
        // thicken step never inflates a dash into a block. One size, no tuning.
        if COMP_RULE {
            let mut label = vec![0u32; n];
            let mut sizes: Vec<usize> = vec![0];
            let mut comp = 0u32;
            let mut stack: Vec<usize> = Vec::new();
            for start in 0..n {
                if !grow[start] || label[start] != 0 { continue; }
                comp += 1;
                label[start] = comp;
                stack.push(start);
                let mut sz = 0usize;
                while let Some(i) = stack.pop() {
                    sz += 1;
                    let (x, y) = (i % w, i / w);
                    for dy in 0..3usize {
                        for dx in 0..3usize {
                            let nx = x as isize + dx as isize - 1;
                            let ny = y as isize + dy as isize - 1;
                            if nx < 0 || ny < 0 || nx >= w as isize || ny >= h as isize { continue; }
                            let j = ny as usize * w + nx as usize;
                            if grow[j] && label[j] == 0 { label[j] = comp; stack.push(j); }
                        }
                    }
                }
                sizes.push(sz);
            }
            for i in 0..n { if grow[i] && sizes[label[i] as usize] < 12 { grow[i] = false; } }
        }
        let mut edge = vec![0.0f32; n];
        for i in 0..n { if grow[i] { edge[i] = ((loc[i] - 0.04) * 9.0).min(1.0); } }
        // thicken: a max filter of the radius the look asks for, done as two 1D passes
        let r = (outline * 0.5).round() as usize;
        let mut wide = edge.clone();
        if r > 0 {
            let mut tmp = vec![0.0f32; n];
            for y in 0..h {
                for x in 0..w {
                    let mut m = 0.0f32;
                    for d in x.saturating_sub(r)..=(x + r).min(w - 1) { m = m.max(edge[y * w + d]); }
                    tmp[y * w + x] = m;
                }
            }
            for x in 0..w {
                for y in 0..h {
                    let mut m = 0.0f32;
                    for d in y.saturating_sub(r)..=(y + r).min(h - 1) { m = m.max(tmp[d * w + x]); }
                    wide[y * w + x] = m;
                }
            }
        }
        // Ink-shape test (one depth, no tuning): a line in this drawing is 1-3 px wide, so no ink
        // pixel belongs more than ~2.5 px inside the ink mask. A filled block - the rim-shadow block
        // beside her hand - is 7x7 and its middle sits 3.5 px deep. Drop ink deeper than 2.5 px.
        if ERODE_RULE {
            let ink = |i: usize, v: &[f32]| v[i] > 0.02;
            let big = 1e9f32;
            let mut d = vec![0.0f32; n];
            for i in 0..n { d[i] = if wide[i] > 0.02 { big } else { 0.0 }; }
            for y in 0..h {
                for x in 0..w {
                    let i = y * w + x;
                    if !ink(i, &wide) { continue; }
                    let mut m = d[i];
                    if x > 0 { m = m.min(d[i - 1] + 1.0); }
                    if y > 0 {
                        m = m.min(d[i - w] + 1.0);
                        if x > 0 { m = m.min(d[i - w - 1] + 1.4142); }
                        if x + 1 < w { m = m.min(d[i - w + 1] + 1.4142); }
                    }
                    d[i] = m;
                }
            }
            for y in (0..h).rev() {
                for x in (0..w).rev() {
                    let i = y * w + x;
                    if !ink(i, &wide) { continue; }
                    let mut m = d[i];
                    if x + 1 < w { m = m.min(d[i + 1] + 1.0); }
                    if y + 1 < h {
                        m = m.min(d[i + w] + 1.0);
                        if x + 1 < w { m = m.min(d[i + w + 1] + 1.4142); }
                        if x > 0 { m = m.min(d[i + w - 1] + 1.4142); }
                    }
                    d[i] = m;
                }
            }
            let deep: Vec<usize> = (0..n).filter(|&i| ink(i, &wide) && d[i] > 2.5).collect();
            for i in deep { wide[i] = 0.0; }
        }
        // The face keeps the rig's own drawing, but the ink must FEATHER out of it, not stop at a
        // box edge: zero in the middle of the face, ramping back to full over a band, so the style's
        // ink carries into the jaw and the hairline instead of ending on a straight cut.
        let (fx0, fy0, fx1, fy1) = face;
        let (bw, bh) = (fx1 - fx0, fy1 - fy0);
        let mut protect = vec![0.0f32; n];
        if bw > 8.0 && bh > 8.0 {
            let (ix0, iy0) = (fx0 + bw * 0.10, fy0 + bh * 0.10);
            let (ix1, iy1) = (fx1 - bw * 0.10, fy1 - bh * 0.10);
            let fw = (bw * 0.22).max(6.0);
            for y in 0..h {
                let dy = if (y as f32) < iy0 { iy0 - y as f32 } else if (y as f32) > iy1 { y as f32 - iy1 } else { 0.0 };
                for x in 0..w {
                    let dx = if (x as f32) < ix0 { ix0 - x as f32 } else if (x as f32) > ix1 { x as f32 - ix1 } else { 0.0 };
                    let d = dx.max(dy);
                    let t = (d / fw).max(0.0).min(1.0);
                    protect[y * w + x] = t * t * (3.0 - 2.0 * t);
                }
            }
        } else {
            for v in protect.iter_mut() { *v = 1.0; }
        }
        for i in 0..n {
            let e = wide[i] * protect[i];
            if e <= 0.0 { continue; }
            for k in 0..3 { base[i * 3 + k] = base[i * 3 + k] * (1.0 - e) + ocol[k] * e; }
        }
    }

    // bright pass bloom: additive, so overlapping light gets brighter instead of muddy
    if gam_gain > 0.0 {
        let mut bright_buf = vec![0.0f32; n * 3];
        for i in 0..n {
            let col = [base[i * 3], base[i * 3 + 1], base[i * 3 + 2]];
            let l = luma(col);
            if l > gthr {
                let k = ((l - gthr) / (1.0 - gthr).max(0.001)).min(1.0);
                for c2 in 0..3 { bright_buf[i * 3 + c2] = col[c2] * k; }
            }
        }
        let bl = blur3(&bright_buf, w, h, 12);
        for i in 0..n * 3 { base[i] = (base[i] + bl[i] * gam_gain).min(1.0); }
    }

    // write back over the frame's own alpha
    for i in 0..n {
        let a = px[i * 4 + 3];
        if a > 0.003 {
            for k in 0..3 { px[i * 4 + k] = base[i * 3 + k] * a; }
        }
    }
}
