//! kit_charcoal.rs: the charcoal + erasure kit, ported from the engine's `charcoalErasureKit.ts`
//! (0.18.0, 118 lines). The marks a charcoal draughtsman makes, as geometry on a canvas surface:
//! the stick's point (vine = soft grey, compressed = black and crisp), the SIDE of the stick for
//! tone, the paper stump that rubs tone into the tooth, and the kneaded eraser that lifts it off
//! again but never quite all of it. Plus the pass/mark clock the charcoal film is timed by.
//!
//! Everything here is the kit's own geometry. The shared helpers (`sample`, `resample`, `bounds`,
//! `hatch_runs`, `inside`, `fill_shape`, `poly_len`) come from `gallery.rs`; the tiles come from
//! `texpass::tile_spec` (`ce_vine`/`ce_comp`/`ce_blend`/`ce_streak`/`ce_sheet`, registered there
//! because a tile is noise data, not kit geometry); the group-with-texture composite is
//! `Canvas::pop_group_with`, the Rust spelling of `g.group(kind, fn, {textures, blur, blend, alpha})`.
//!
//! Divergence from the engine, named: `g.touch` (the damage box a Gfx group reports so the host can
//! composite only that box) has no counterpart - this renderer redraws whole frames, so there is no
//! incremental box. No primitive here relied on `touch` for correctness, only for speed.
use crate::canvas::{Blend, Canvas, Paint};
use crate::gallery::{self as gl, P};
use crate::texpass::{self, Rng};

pub const KIT: &str = "charcoal";

pub fn plates() -> usize { 1 }

pub fn manifest() -> &'static [(&'static str, &'static str)] {
    &[
        ("plate", "a charcoal study on rag paper: a vine contour, a compressed stick over it, the side of the stick for tone, a stump rub, and a kneaded-eraser lift, laid down on the pass clock at t"),
        ("stick", "taperPoly + stick: a centreline cut at p, width running w0 -> w1 along the finished stroke"),
        ("side", "sideMarks: broad parallel drags of the stick's side, clipped to a region, density from `keep`"),
        ("rub", "zigzag + spiral + rubMark: the stump's and the eraser's contact patch dragged along a path"),
        ("clock", "runPass: marks laid one after another inside a pass, each step one group"),
    ]
}

pub const INK: &str = "#1b1917"; // charcoal is warm black, never #000
const PAPER: &str = "#f4efe4";

/// The `g.group(..., opts)` options the kit's constants carry.
#[derive(Clone, Copy)]
pub struct Grp {
    pub textures: &'static [&'static str],
    pub blur: f64,
    pub alpha: f64,
    pub blend: Blend,
}

pub const VINE: Grp = Grp { textures: &["ce_vine"], blur: 0.55, alpha: 1.0, blend: Blend::Normal };
pub const COMP: Grp = Grp { textures: &["ce_comp"], blur: 0.0, alpha: 1.0, blend: Blend::Normal };
pub const fn stump(blur: f64) -> Grp { Grp { textures: &["ce_blend"], blur, alpha: 1.0, blend: Blend::Normal } }
pub const fn erase(alpha: f64, blur: f64) -> Grp { Grp { textures: &["ce_streak"], blur, alpha, blend: Blend::DestinationOut } }

/// `g.group("plain", fn, o)`: draw into the group's own buffer, then composite it with the blur,
/// the texture masks and the blend the kit asked for.
pub fn group(c: &mut Canvas, o: &Grp, f: impl FnOnce(&mut Canvas)) {
    c.push_group(1.0);
    f(c);
    c.pop_group_with(o.alpha as f32, o.textures, o.blur as f32, o.blend);
}

// ---------------------------------------------------------------- the clock
pub type Mark = (f64, Box<dyn Fn(&mut Canvas, f64)>);
pub struct Step { pub o: Grp, pub m: Vec<Mark> }

/// `dur()`: long strokes fast, fiddly strokes slow.
pub fn dur(len: f64, base: f64, per: f64) -> f64 { base + len / per }

/// `runPass`: steps in order, each mark drawn to its own progress, the budget running out at `p`.
pub fn run_pass(c: &mut Canvas, steps: &[Step], p: f64) {
    let total: f64 = steps.iter().map(|s| s.m.iter().map(|m| m.0).sum::<f64>()).sum();
    let mut budget = if p >= 1.0 { f64::INFINITY } else { p * total };
    for st in steps {
        if budget <= 0.0 { break; }
        let start = budget;
        let o = st.o;
        group(c, &o, |c| {
            let mut b = start;
            for (t, d) in &st.m {
                if b <= 0.0 { break; }
                d(c, if b >= *t { 1.0 } else { b / *t });
                b -= *t;
            }
        });
        budget -= st.m.iter().map(|m| m.0).sum::<f64>();
    }
}

// ---------------------------------------------------------------- the stick
/// Cut a polyline at fraction `p` of its vertex run (on the centreline).
pub fn up_to(s: &[P], p: f64) -> Vec<P> {
    if p >= 1.0 { return s.to_vec(); }
    let n = (s.len() - 1) as f64 * p;
    let i = n.floor() as usize;
    let f = n - i as f64;
    let mut h: Vec<P> = s[..=i.min(s.len() - 1)].to_vec();
    if f > 1e-9 && i + 1 < s.len() { h.push(gl::lerp_p(s[i], s[i + 1], f)); }
    if h.len() > 1 { h } else { s[..2.min(s.len())].to_vec() }
}

#[derive(Clone, Copy)]
pub struct TaperOpts { pub rough: f64, pub p: f64, pub ends: f64, pub step: f64 }
impl Default for TaperOpts {
    fn default() -> Self { TaperOpts { rough: 0.5, p: 1.0, ends: 0.0, step: 3.0 } }
}

/// A centreline -> tapered ribbon whose edges the paper bites. Width runs w0 -> w1 along the
/// FINISHED stroke, so a stroke seen half made already has its final weight where it has been.
pub fn taper_poly(c0: &[P], w0: f64, w1: f64, seed: u32, o: &TaperOpts) -> Vec<P> {
    let (rough, p, ends, step) = (o.rough, o.p, o.ends, o.step);
    let l0 = gl::poly_len(c0);
    let n = (l0 / step).round().max(3.0) as usize;
    let s = gl::resample(c0, n);
    let mut r = Rng::new(seed);
    let cut = if p >= 1.0 { (n - 1) as f64 } else { (n - 1) as f64 * p };
    let ph = (seed % 13) as f64 * 0.7;
    let mut l: Vec<P> = Vec::new();
    let mut rr: Vec<P> = Vec::new();
    let last = cut.ceil() as usize;
    for i in 0..=last {
        if i >= n { break; }
        let tt = (i as f64).min(cut);
        let i0 = tt.floor() as usize;
        let f = tt - i0 as f64;
        let pt = if i0 + 1 < n { gl::lerp_p(s[i0], s[i0 + 1], f) } else { s[i0] };
        let a = s[i0.saturating_sub(1)];
        let b = s[(i0 + 1).min(n - 1)];
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let mut l0 = dx.hypot(dy);
        if l0 == 0.0 { l0 = 1.0; }
        let t = tt / (n - 1) as f64;
        let endk = if ends != 0.0 { (t / ends).min((1.0 - t) / ends).min(1.0) } else { 1.0 };
        let w = gl::lerp(w0, w1, t.powf(0.85)) * (0.3 + 0.7 * gl::clamp(endk, 0.0, 1.0).powf(0.6)) * (1.0 + 0.1 * (t * 11.0 + ph).sin()) / 2.0;
        let j1 = (r.next() - 0.5) * rough;
        let j2 = (r.next() - 0.5) * rough;
        l.push([pt[0] - (dy / l0) * (w + j1), pt[1] + (dx / l0) * (w + j1)]);
        rr.push([pt[0] + (dy / l0) * (w + j2), pt[1] - (dx / l0) * (w + j2)]);
    }
    rr.reverse();
    l.extend(rr);
    l
}

#[allow(clippy::too_many_arguments)]
pub fn stick(c: &mut Canvas, centre: &[P], w0: f64, w1: f64, alpha: f64, seed: u32, p: f64, o: &TaperOpts, color: &str) {
    if p <= 0.0 || centre.len() < 2 { return; }
    let mut oo = *o;
    oo.p = p;
    let pts = taper_poly(centre, w0, w1, seed, &oo);
    gl::fill_shape(c, &pts, color, alpha);
}

// ---------------------------------------------------------------- the side of the stick
pub struct SideOpts<'a> {
    pub angle: f64,
    pub gap: f64,
    pub w: f64,
    pub alpha: f64,
    pub seed: u32,
    pub color: &'a str,
    pub per: f64,
    /// the kit's `keep`: steers density inside the region
    pub keep: Option<Box<dyn Fn(f64, f64) -> bool>>,
    /// the kit's `test`: replaces the region test outright
    pub test: Option<Box<dyn Fn(f64, f64) -> bool>>,
}

/// Broad parallel drags clipped to a region, density steered by `keep`. One mark per drag.
pub fn side_marks(region: &[P], o: SideOpts) -> Vec<Mark> {
    let b = gl::bounds(region);
    let region = region.to_vec();
    let (test, keep) = (o.test, o.keep);
    let keepf = move |x: f64, y: f64| -> bool {
        let base = match &test { Some(t) => t(x, y), None => gl::inside(&region, x, y) };
        base && match &keep { Some(k) => k(x, y), None => true }
    };
    let runs = gl::hatch_runs(b, o.angle, o.gap, keepf, 4.0, o.seed);
    let mut r = Rng::new(o.seed);
    let (w, color) = (o.w, o.color.to_string());
    runs.into_iter().map(|run| {
        let a = o.alpha * (0.75 + r.next() * 0.45);
        let mut jit: Vec<P> = Vec::new();
        let n = run.len();
        for (k, q) in run.iter().enumerate() {
            if k % 3 == 0 || k == n - 1 {
                jit.push([q[0] + (r.next() - 0.5) * 1.6, q[1] + (r.next() - 0.5) * 1.6]);
            }
        }
        let len = gl::poly_len(&jit);
        let colour = color.clone();
        (0.12 + len / o.per, Box::new(move |c: &mut Canvas, p: f64| {
            let pts = up_to(&jit, p);
            if pts.len() < 2 { return; }
            let path = gl::trace(&pts, false);
            c.stroke(&path, w as f32, &Paint::solid(gl::rgba(&colour, a)));
        }) as Box<dyn Fn(&mut Canvas, f64)>)
    }).collect()
}

// ---------------------------------------------------------------- rubbing paths (stump and eraser)
/// A back-and-forth rub across a region's box: rows `gap` apart, each a zigzag of amplitude `amp`.
pub fn zigzag(b: [f64; 4], gap: f64, amp: f64, seed: u32, angle: f64) -> Vec<Vec<P>> {
    let mut r = Rng::new(seed);
    let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
    let (ca, sa) = (angle.cos(), angle.sin());
    let hw = (b[2] - b[0]) / 2.0 + gap;
    let hh = (b[3] - b[1]) / 2.0 + gap;
    let rad = hw.hypot(hh);
    let mut rows: Vec<Vec<P>> = Vec::new();
    let mut v = -rad;
    let mut k = 0;
    while v <= rad {
        let mut row: Vec<P> = Vec::new();
        let dir = if k % 2 == 1 { -1.0 } else { 1.0 };
        let mut u = -rad;
        let mut j = 0;
        while u <= rad {
            let uu = dir * u;
            let vv = v + (if j % 2 == 1 { amp } else { -amp }) * 0.5 + (r.next() - 0.5) * amp * 0.3;
            let x = cx + uu * ca - vv * sa;
            let y = cy + uu * sa + vv * ca;
            if x > b[0] - gap && x < b[2] + gap && y > b[1] - gap && y < b[3] + gap { row.push([x, y]); }
            u += amp * 0.9;
            j += 1;
        }
        if row.len() > 1 { rows.push(row); }
        v += gap;
        k += 1;
    }
    rows
}

pub fn spiral(cx: f64, cy: f64, r0: f64, r1: f64, turns: f64, seed: u32) -> Vec<P> {
    let mut r = Rng::new(seed);
    let n = (turns * 28.0).round() as usize;
    let mut out: Vec<P> = Vec::new();
    for i in 0..=n {
        let t = i as f64 / n as f64;
        let a = t * turns * std::f64::consts::PI * 2.0;
        let rr = gl::lerp(r0, r1, t) * (1.0 + (r.next() - 0.5) * 0.08);
        out.push([cx + a.cos() * rr, cy + a.sin() * rr * 0.96]);
    }
    out
}

/// One or more outlines, traced as subpaths of one nonzero path and clipped to.
pub fn clip_to(c: &mut Canvas, clip: &[Vec<P>]) {
    let mut p = crate::canvas::Path::new();
    for s in clip {
        if s.is_empty() { continue; }
        p.move_to(s[0][0] as f32, s[0][1] as f32);
        for q in &s[1..] { p.line_to(q[0] as f32, q[1] as f32); }
        p.close();
    }
    c.clip_path(&p);
}

/// A rub is a round, soft, wide stroke: the stump's or the eraser's contact patch dragged along.
pub fn rub_mark(path: &[P], w: f64, alpha: f64, color: &str, clip: Option<&[Vec<P>]>, per: f64) -> Mark {
    let (pts0, colour, cl) = (path.to_vec(), color.to_string(), clip.map(|c| c.to_vec()));
    (0.2 + gl::poly_len(&pts0) / per, Box::new(move |c: &mut Canvas, p: f64| {
        let pts = up_to(&pts0, p);
        if pts.len() < 2 { return; }
        c.save();
        if let Some(cl) = &cl { clip_to(c, cl); }
        let pth = gl::trace(&pts, false);
        c.stroke(&pth, w as f32, &Paint::solid(gl::rgba(&colour, alpha)));
        c.restore();
    }) as Box<dyn Fn(&mut Canvas, f64)>)
}

/// A soft-edged dab (a leaf, a bud, a blot): a small bitten blob.
#[allow(clippy::too_many_arguments)]
pub fn dab(c: &mut Canvas, x: f64, y: f64, rx: f64, ry: f64, rot: f64, alpha: f64, seed: u32, color: &str) {
    let mut r = Rng::new(seed);
    let n = 9;
    let mut pts: Vec<P> = Vec::new();
    for i in 0..n {
        let a = (i as f64 / n as f64) * std::f64::consts::PI * 2.0;
        let k = 0.75 + r.next() * 0.45;
        let px = a.cos() * rx * k;
        let py = a.sin() * ry * k;
        pts.push([x + px * rot.cos() - py * rot.sin(), y + px * rot.sin() + py * rot.cos()]);
    }
    gl::fill_shape(c, &pts, color, alpha);
}

pub fn noise_at(seed: i64, x: f64, y: f64, f: f64) -> f64 {
    let mut n = texpass::Noise::new();
    n.fractal(seed, x, y, f, f, 3, texpass::TILE)
}

// ---------------------------------------------------------------- the driver plate
/// The plate: a charcoal study drawn with the kit's own primitives, on the pass clock at `t`.
/// The composition is the one `harness/charcoal/plate.ts` draws in the engine; both sides name the
/// same numbers, so the pixel comparison measures the kit, not the layout.
pub fn plate(w: usize, h: usize, t: f32, _probe: bool) -> Vec<u8> {
    let s = (w as f64 / 720.0).max(0.1); // the composition is written at 720 x 1280
    let mut c = Canvas::new(w, h);
    c.clear(gl::rgba(PAPER, 1.0));
    c.save();
    c.scale(s as f32, s as f32);

    let jug: Vec<P> = vec![
        [300.0, 296.0], [252.0, 306.0], [216.0, 352.0], [203.0, 430.0], [206.0, 520.0],
        [215.0, 620.0], [225.0, 700.0], [241.0, 762.0], [272.0, 794.0], [318.0, 800.0],
        [357.0, 780.0], [377.0, 726.0], [387.0, 640.0], [392.0, 540.0], [388.0, 446.0],
        [368.0, 366.0], [336.0, 310.0],
    ];
    let contour = gl::smooth(&jug, true, 10);
    let table = gl::line([40.0, 812.0], [680.0, 826.0], 7.0);
    // the tone sits on the jug's shaded right flank
    let tone_region: Vec<P> = vec![
        [318.0, 330.0], [386.0, 372.0], [398.0, 470.0], [396.0, 600.0], [382.0, 700.0],
        [356.0, 772.0], [322.0, 792.0], [318.0, 690.0], [314.0, 520.0],
    ];
    let shadow = gl::blob(372.0, 892.0, 246.0, 92.0, 61, 0.12, 18, 0.0);
    let lift = spiral(300.0, 470.0, 18.0, 96.0, 2.4, 41);

    // one pass, six steps, the clock at t
    let mut steps: Vec<Step> = Vec::new();
    // 1. the vine contour: one long gesture
    {
        let contour1 = contour.clone();
        steps.push(Step { o: VINE, m: vec![(1.0, Box::new(move |c: &mut Canvas, p: f64| {
            stick(c, &contour1, 6.4, 3.2, 0.9, 11, p, &TaperOpts { rough: 0.6, ..Default::default() }, INK);
        }) as Box<dyn Fn(&mut Canvas, f64)>)] });
    }
    // 2. the compressed stick: the contour again, crisper, and the table line
    {
        let contour2 = contour.clone();
        let table2 = table.clone();
        steps.push(Step { o: COMP, m: vec![
            (0.55, Box::new(move |c: &mut Canvas, p: f64| {
                stick(c, &contour2, 3.4, 2.2, 0.95, 12, p, &TaperOpts { rough: 0.6, ..Default::default() }, INK);
            }) as Box<dyn Fn(&mut Canvas, f64)>),
            (0.45, Box::new(move |c: &mut Canvas, p: f64| {
                stick(c, &table2, 5.0, 5.0, 0.8, 13, p, &TaperOpts { rough: 0.9, ..Default::default() }, INK);
            }) as Box<dyn Fn(&mut Canvas, f64)>),
        ] });
    }
    // 3. the side of the stick for tone
    steps.push(Step { o: stump(7.0), m: side_marks(&tone_region, SideOpts {
        angle: -0.95, gap: 7.5, w: 11.0, alpha: 0.5, seed: 21, color: INK, per: 900.0, keep: None, test: None,
    }) });
    // 4. the stump: a zigzag rub over the cast shadow
    {
        let rows = zigzag(gl::bounds(&shadow), 9.0, 14.0, 31, 0.0);
        let m: Vec<Mark> = rows.iter().map(|row| rub_mark(row, 26.0, 0.55, INK, Some(&[shadow.clone()]), 1400.0)).collect();
        steps.push(Step { o: stump(9.0), m });
    }
    // 5. the kneaded eraser lifts a spiral out of the tone
    steps.push(Step { o: erase(0.8, 2.6), m: vec![rub_mark(&lift, 22.0, 1.0, INK, None, 1400.0)] });
    // 6. the lit edge: one dab
    steps.push(Step { o: COMP, m: vec![(0.3, Box::new(|c: &mut Canvas, _p: f64| {
        dab(c, 330.0, 384.0, 9.0, 7.0, -0.4, 0.8, 51, INK);
    }) as Box<dyn Fn(&mut Canvas, f64)>)] });

    run_pass(&mut c, &steps, t as f64);
    c.restore();
    // the sheet itself, over everything: heavy rag paper, felt-marked
    texpass::paper(c.pixels_mut(), w, h, "ce_sheet", 0.55);

    let mut rgb = vec![0u8; w * h * 3];
    c.compose_into(&mut rgb);
    rgb
}
