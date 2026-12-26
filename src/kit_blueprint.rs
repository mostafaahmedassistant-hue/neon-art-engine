// THE DRAFTSMAN'S KIT, ported from art-engine 0.18.0 src/canvas-core/blueprintKit.ts (111 lines)
// plus drafting.ts lettering. Every mark a cyanotype plate is made of: a ruling pen that is never
// quite straight, a swung compass ring, a chain line, section lining that starts and stops inside
// the part, an arrowhead, and inclined gothic lettering.
//
// The TypeScript kit binds to a `Gfx` (groups, inkGroup bloom, textures, the pen's pressure model).
// This tree has no Gfx, so the marks are spelled against Canvas and three things diverge, recorded
// here rather than tuned: (1) the ink bloom of `inkGroup` is a group alpha instead of a blurred
// group with a draftTooth texture, (2) `g.pen` is a Canvas stroke displaced for the tremor instead
// of the pen's pressure model, (3) no text manifest row for lettering.
use crate::canvas::{Canvas, FillRule, Paint, Path, Rgba};
use crate::gallery::{self, clamp, displace, lerp, lerp_p, P};
use crate::gallery::{letter, letter_width, Align, LetterOpts};
use crate::texpass::Rng;

pub const KIT: &str = "blueprint";
pub fn plates() -> usize { 1 }
pub fn manifest() -> &'static [(&'static str, &'static str)] {
    &[("sheet", "ground, fold lines, dust"), ("border", "double rule, zone marks"),
      ("pen/ln/dash/chain", "the ruling pen"), ("circle/chainRing", "compass swing, pitch circle"),
      ("hatch", "section lining inside the part"), ("dim", "witness lines, arrows, figure"),
      ("balloon/callout", "numbered balloon, note with leader"), ("letter", "inclined gothic")]
}

pub const WHITE: Rgba = [0.945, 0.969, 0.984, 1.0];   // #f1f7fb
pub const CYAN: Rgba = [0.655, 0.847, 0.925, 1.0];    // #a7d8ec
pub const GROUND: Rgba = [0.071, 0.227, 0.388, 1.0];  // #123a63
const INK_COL: Rgba = [0.933, 0.965, 0.984, 1.0];     // #eef6fb

fn with_alpha(c: Rgba, a: f64) -> Rgba { [c[0], c[1], c[2], a as f32] }

pub struct PenO { pub color: Rgba, pub seed: u32, pub opacity: f64, pub closed: bool, pub taper: f64, pub wobble: f64, pub progress: f64 }
impl Default for PenO {
    fn default() -> Self { PenO { color: WHITE, seed: 1, opacity: 0.95, closed: false, taper: 0.6, wobble: 0.5, progress: 1.0 } }
}

pub struct Kit<'a> { pub c: &'a mut Canvas }

impl<'a> Kit<'a> {
    pub fn new(c: &'a mut Canvas) -> Self { Kit { c } }

    /// the ruling pen: the engine's own g.pen on the DRAFT medium (jitter, Catmull-Rom sample,
    /// the pressure ribbon). Ported, not approximated - see lettering::pen.
    pub fn pen(&mut self, pts: &[P], w: f64, o: &PenO) {
        if pts.len() < 2 || o.progress <= 0.0 { return; }
        let po = crate::gallery::PenOpts { w, color: o.color, seed: o.seed, closed: o.closed,
            wobble: o.wobble, boil: 0.0, taper: o.taper, opacity: o.opacity, retrace: false, progress: o.progress };
        crate::gallery::pen(self.c, pts, &crate::gallery::DRAFT, &po, 0);
    }

    /// nobody rules a dead straight line freehand: a small bow, its size from the seed
    pub fn ln(&mut self, a: P, b: P, w: f64, o: &PenO) {
        let bow = ((o.seed % 3) as f64 - 1.0) * 0.6;
        let l = gallery::line(a, b, bow);
        self.pen(&l, w, o);
    }

    fn lerp_t(a: P, b: P, t: f64) -> P { lerp_p(a, b, t) }

    /// a run of pieces along a line, each drawn as the pen reaches it
    fn pieces(&mut self, a: P, b: P, segs: &[(f64, f64)], w: f64, o: &PenO) {
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        if l <= 0.0 { return; }
        let q = o.progress * l;
        for (i, (d0, d1)) in segs.iter().enumerate() {
            if q <= *d0 { continue; }
            let e = d1.min(q);
            let p0 = Self::lerp_t(a, b, d0 / l);
            let p1 = Self::lerp_t(a, b, e / l);
            let oo = PenO { seed: o.seed + i as u32, taper: 0.3, progress: 1.0, ..*o };
            self.ln(p0, p1, w, &oo);
        }
    }

    pub fn dash(&mut self, a: P, b: P, on: f64, off: f64, w: f64, o: &PenO) {
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        let mut segs = Vec::new();
        let mut d = 0.0;
        while d < l { segs.push((d, (d + on).min(l))); d += on + off; }
        self.pieces(a, b, &segs, w, o);
    }

    /// long dash, short dash: a centre line
    pub fn chain(&mut self, a: P, b: P, w: f64, o: &PenO) {
        let l = (b[0] - a[0]).hypot(b[1] - a[1]);
        let mut segs = Vec::new();
        let mut d = 0.0;
        while d < l {
            segs.push((d, (d + 22.0).min(l)));
            if d + 29.0 < l { segs.push((d + 26.0, d + 29.0)); }
            d += 34.0;
        }
        self.pieces(a, b, &segs, w, o);
    }

    pub fn arrow(&mut self, tip: P, ang: f64, size: f64, color: Rgba) {
        let pts = [tip,
            [tip[0] - (ang - 0.17).cos() * size, tip[1] - (ang - 0.17).sin() * size],
            [tip[0] - ang.cos() * size * 0.82, tip[1] - ang.sin() * size * 0.82],
            [tip[0] - (ang + 0.17).cos() * size, tip[1] - (ang + 0.17).sin() * size]];
        let p = gallery::trace(&pts, true);
        self.c.fill(&p, &Paint::solid(with_alpha(color, 0.95)));
    }

    pub fn fill(&mut self, pts: &[P], color: Rgba, alpha: f64) {
        if pts.len() < 3 { return; }
        let p = gallery::trace(pts, true);
        self.c.fill(&p, &Paint::solid(with_alpha(color, alpha)));
    }

    /// hand-swung, never a true circle
    pub fn ring(&mut self, cx: f64, cy: f64, r: f64, w: f64, seed: u32, o: &PenO) {
        let ry = r * (0.97 + (seed % 5) as f64 * 0.012);
        let ov = gallery::arc(cx, cy, r, ry, -1.9 + seed as f64, -1.9 + seed as f64 + std::f64::consts::PI * 2.0, 12);
        let jit = displace(&ov, r * 0.03, 0.4, 1, seed);
        let oo = PenO { seed, closed: true, taper: 0.4, ..*o };
        self.pen(&jit, w, &oo);
    }

    /// a compass circle: true round, swung from a0, part-way by progress
    pub fn circle(&mut self, cx: f64, cy: f64, r: f64, w: f64, o: &PenO) {
        let q = o.progress;
        if q <= 0.0 { return; }
        let a0 = -2.2;
        let n = ((r * 0.5) as usize).max(24);
        let mut pts: Vec<P> = Vec::new();
        for i in 0..=n {
            let a = a0 + (i as f64 / n as f64) * std::f64::consts::PI * 2.0 * 1.02;
            pts.push([cx + a.cos() * r, cy + a.sin() * r]);
        }
        let oo = PenO { taper: 0.25, wobble: 0.08, progress: q, ..*o };
        self.pen(&pts, w, &oo);
    }

    /// a pitch circle as a long-dash-short-dash line
    pub fn chain_ring(&mut self, cx: f64, cy: f64, r: f64, w: f64, o: &PenO) {
        let q = o.progress;
        if q <= 0.0 { return; }
        let l = std::f64::consts::PI * 2.0 * r;
        let a0 = -2.2;
        let n = ((l / 34.0).round() as usize).max(1);
        let per = std::f64::consts::PI * 2.0 / n as f64;
        let drawn = q * n as f64;
        let mut i = 0;
        while i < n && (i as f64) < drawn {
            let a = a0 + i as f64 * per;
            let fr = (drawn - i as f64).min(1.0);
            let seg = |s: f64, e: f64, k: u32, c: &mut Canvas| {
                let m = (((e - s) * r / 5.0).round() as usize).max(3);
                let mut pts: Vec<P> = Vec::new();
                for j in 0..=m {
                    let t = a + s + ((e - s) * j as f64 / m as f64);
                    pts.push([cx + t.cos() * r, cy + t.sin() * r]);
                }
                let oo = PenO { color: CYAN, seed: o.seed + i as u32 * 2 + k, opacity: 0.85, taper: 0.3, wobble: 0.05, progress: 1.0, ..*o };
                Kit { c }.pen(&pts, w, &oo);
            };
            let d1 = per * (22.0 / 34.0) * fr.min(1.0) * 1.3f64.min(1.0);
            seg(0.0, d1, 0, self.c);
            if fr >= 0.85 { seg(per * (26.0 / 34.0), per * (29.0 / 34.0), 1, self.c); }
            i += 1;
        }
    }

    /// section lines: parallel strokes that start and stop inside the part
    pub fn hatch(&mut self, pts: &[P], ang: f64, gap: f64, w: f64, seed: u32, color: Rgba, opacity: f64, progress: f64) {
        let (c, s) = (ang.cos(), ang.sin());
        let mut r = Rng::new(seed);
        let proj: Vec<f64> = pts.iter().map(|[x, y]| -s * x + c * y).collect();
        let lo = proj.iter().cloned().fold(f64::INFINITY, f64::min);
        let hi = proj.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        let mut segs: Vec<(P, P, u32)> = Vec::new();
        let mut off = lo + gap * 0.5;
        let mut n = 0u32;
        while off < hi {
            let (ox, oy) = (-s * off, c * off);
            let mut ts: Vec<f64> = Vec::new();
            let np = pts.len();
            let mut j = np - 1;
            for i in 0..np {
                let a = pts[j];
                let b = pts[i];
                let (ex, ey) = (b[0] - a[0], b[1] - a[1]);
                let den = c * ey - s * ex;
                if den.abs() >= 1e-9 {
                    let t = ((a[0] - ox) * ey - (a[1] - oy) * ex) / den;
                    let u = ((a[0] - ox) * s - (a[1] - oy) * c) / den;
                    if (0.0..1.0).contains(&u) { ts.push(t); }
                }
                j = i;
            }
            ts.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let mut k = 0;
            while k + 1 < ts.len() {
                let t0 = ts[k] + 0.6 + r.next() * 1.2;
                let t1 = ts[k + 1] - 0.6 - r.next() * 1.2;
                if t1 - t0 >= 2.0 {
                    segs.push(([ox + c * t0, oy + s * t0], [ox + c * t1, oy + s * t1], seed + n * 7 + k as u32));
                }
                k += 2;
            }
            off += gap * (0.9 + r.next() * 0.2);
            n += 1;
        }
        let vis = progress * segs.len() as f64;
        for (i, (a, b, sd)) in segs.iter().enumerate() {
            let q = (vis - i as f64).min(1.0);
            if q > 0.0 {
                let oo = PenO { seed: *sd, color, opacity, taper: 0.7, progress: q, ..Default::default() };
                self.ln(*a, *b, w, &oo);
            }
        }
    }

    /// white ink dots inside the part, density from a callback
    pub fn stipple(&mut self, pts: &[P], n: usize, seed: u32, dens: impl Fn(f64, f64) -> f64, color: Rgba) {
        let b = gallery::bounds(pts);
        let mut r = Rng::new(seed);
        for _ in 0..n {
            let x = b[0] + r.next() * (b[2] - b[0]);
            let y = b[1] + r.next() * (b[3] - b[1]);
            if !gallery::inside(pts, x, y) || r.next() > dens(x, y) { continue; }
            let a = 0.6 + r.next() * 0.35;
            let rx = 0.7 + r.next() * 0.7;
            let ry = 0.6 + r.next() * 0.5;
            let p = Path::circle(x as f32, y as f32, rx as f32);
            let _ = ry;
            self.c.fill(&p, &Paint::solid(with_alpha(color, a)));
        }
    }

    pub fn text(&mut self, s: &str, x: f64, y: f64, cap: f64, seed: u32, align: Align, progress: f64) {
        let o = LetterOpts { cap, color: INK_COL, seed, align, opacity: 0.95, track: 1.25, progress, slant: 0.2 };
        letter(self.c, s, x, y, &o);
    }

    pub fn balloon(&mut self, n: &str, at: P, to: P, seed: u32, q: f64) {
        if q <= 0.0 { return; }
        let a = (to[1] - at[1]).atan2(to[0] - at[0]);
        let s3 = |i: f64| (q * 3.0 - i).clamp(0.0, 1.0);
        self.ring(at[0], at[1], 12.5, 1.5, seed, &PenO { progress: s3(0.0), ..Default::default() });
        self.text(n, at[0] - 0.5, at[1] - 6.0, 12.0, seed, Align::Center, s3(1.0));
        let from = [at[0] + a.cos() * 13.0, at[1] + a.sin() * 13.0];
        self.ln(from, to, 1.05, &PenO { seed: seed + 1, color: CYAN, progress: s3(2.0), ..Default::default() });
        if q >= 1.0 { let p = Path::circle(to[0] as f32, to[1] as f32, 2.4); self.c.fill(&p, &Paint::solid(WHITE)); }
    }

    /// a note with its leader: the word first, the rule under it, then the leader out to the part
    pub fn callout(&mut self, t: &str, at: P, to: P, seed: u32, left: bool, q: f64, cap: f64) {
        if q <= 0.0 { return; }
        let wd = letter_width(t, cap, 1.25);
        let x0 = if left { at[0] } else { at[0] - wd };
        let s3 = |i: f64| (q * 3.0 - i).clamp(0.0, 1.0);
        self.text(t, x0, at[1] - cap - 1.0, cap, seed, Align::Left, s3(0.0));
        self.ln([x0 - 2.0, at[1] + 4.0], [x0 + wd + 2.0, at[1] + 4.0], 1.0,
                &PenO { seed: seed + 1, color: CYAN, progress: s3(1.0), ..Default::default() });
        let from = if left { [x0 - 2.0, at[1] + 4.0] } else { [x0 + wd + 2.0, at[1] + 4.0] };
        self.ln(from, to, 1.0, &PenO { seed: seed + 2, color: CYAN, progress: s3(2.0), ..Default::default() });
        if q >= 1.0 { let p = Path::circle(to[0] as f32, to[1] as f32, 2.2); self.c.fill(&p, &Paint::solid(WHITE)); }
    }

    /// a whole linear dimension: witness lines, dimension line, arrows, figure, in drafting order
    pub fn dim(&mut self, a: P, b: P, off: f64, label: &str, seed: u32, q: f64, cap: f64) {
        if q <= 0.0 { return; }
        let (gap, ext) = (4.0, 5.0);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx.hypot(dy);
        let l = if l == 0.0 { 1.0 } else { l };
        let u: P = [dx / l, dy / l];
        let n: P = [u[1], -u[0]];
        let pa: P = [a[0] + n[0] * off, a[1] + n[1] * off];
        let pb: P = [b[0] + n[0] * off, b[1] + n[1] * off];
        let sg = if off < 0.0 { -1.0 } else { 1.0 };
        let cut = |p: f64, x: f64, y: f64| if p >= 1.0 { 1.0 } else { ((p - x) / (y - x)).clamp(0.0, 1.0) };
        let wit = |p0: P, i: u32, qq: f64, k: &mut Kit| {
            k.ln([p0[0] + n[0] * gap * sg, p0[1] + n[1] * gap * sg],
                 [p0[0] + n[0] * (off + ext * sg), p0[1] + n[1] * (off + ext * sg)],
                 0.85, &PenO { seed: seed + i, color: CYAN, progress: qq, ..Default::default() });
        };
        wit(a, 0, cut(q, 0.0, 0.25), self);
        wit(b, 1, cut(q, 0.1, 0.35), self);
        self.ln(pa, pb, 0.95, &PenO { seed: seed + 2, color: CYAN, progress: cut(q, 0.3, 0.6), ..Default::default() });
        if cut(q, 0.6, 0.7) >= 1.0 {
            let ang = u[1].atan2(u[0]);
            self.arrow(pa, ang + std::f64::consts::PI, 10.0, CYAN);
            self.arrow(pb, ang, 10.0, CYAN);
        }
        let m = lerp_p(pa, pb, 0.5);
        let tq = cut(q, 0.7, 1.0);
        let wd = letter_width(label, cap, 1.25);
        if u[0].abs() >= u[1].abs() {
            self.text(label, m[0], m[1] - cap - 3.5, cap, seed + 3, Align::Center, tq);
        } else if m[0] + 6.0 + wd < 2000.0 {
            self.text(label, m[0] + 6.0, m[1] - cap / 2.0, cap, seed + 3, Align::Left, tq);
        }
    }
}

/// the sheet: the ground of the plate, its uneven exposure, two old fold lines, dust
pub fn sheet(c: &mut Canvas, w: f64, h: f64) {
    let p = Path::rect(0.0, 0.0, w as f32, h as f32);
    c.fill(&p, &Paint::solid(GROUND));
    // the exposure is never even: brighter where the arc lamp stood
    // the engine's two-circle radial, now the real thing: canvas.rs fill_radial2 with the inner
    // circle at (0.46W, 0.4H) r60 and the outer at (0.5W, 0.5H) r0.78W, premultiplied stop
    // interpolation (the port agent's, matching what the browser's createRadialGradient does).
    c.fill_radial2(&p, None, (w * 0.46, h * 0.4), 60.0, (w * 0.5, h * 0.5), w * 0.78, &[
        (0.0, [58.0 / 255.0, 120.0 / 255.0, 178.0 / 255.0, 0.34]),
        (0.55, [30.0 / 255.0, 84.0 / 255.0, 140.0 / 255.0, 0.10]),
        (1.0, [4.0 / 255.0, 16.0 / 255.0, 36.0 / 255.0, 0.50]),
    ]);
    // g.paper("blueMottle", 0.55): the engine's paper pass, the same tile and the same math
    let (cw, ch) = (w as usize, h as usize);
    crate::texpass::paper(c.pixels_mut(), cw, ch, "blueMottle", 0.55);
    // dust
    let mut r = Rng::new(77);
    for _ in 0..260 {
        let x = r.next() * w;
        let y = r.next() * h;
        let rr = 0.4 + r.next() * r.next() * 1.8;
        let a = 0.1 + r.next() * 0.3;
        let col: [f32; 4] = if r.next() < 0.75 { [223.0 / 255.0, 241.0 / 255.0, 251.0 / 255.0, a as f32] } else { [6.0 / 255.0, 20.0 / 255.0, 44.0 / 255.0, a as f32] };
        let p = Path::circle(x as f32, y as f32, rr as f32);
        c.fill(&p, &Paint::solid(col));
    }
}

/// the border is ruled stroke by stroke, outer frame first, inner rule chasing it; zone marks after
pub fn border(k: &mut Kit, w: f64, h: f64, p: f64) {
    if p <= 0.0 { return; }
    let cut = |q: f64, a: f64, b: f64| if q >= 1.0 { 1.0 } else { ((q - a) / (b - a)).clamp(0.0, 1.0) };
    let stagger = |pp: f64, n: usize, dur: f64| { let step = if n > 1 { (1.0 - dur) / (n - 1) as f64 } else { 0.0 }; move |i: usize| if pp >= 1.0 { 1.0 } else { ((pp - i as f64 * step) / dur).clamp(0.0, 1.0) } };
    let q = stagger(cut(p, 0.0, 0.7), 8, 0.42);
    for (j, (m, wd)) in [(22.0, 2.6), (34.0, 1.2)].iter().enumerate() {
        let segs = [([*m, *m], [w - *m, *m]), ([w - *m, *m], [w - *m, h - *m]), ([w - *m, h - *m], [*m, h - *m]), ([*m, h - *m], [*m, *m])];
        for (i, (a, b)) in segs.iter().enumerate() {
            let oo = PenO { seed: 900 + j as u32 * 4 + i as u32, taper: 0.15, progress: q(i * 2 + j), ..Default::default() };
            k.ln(*a, *b, *wd, &oo);
        }
    }
    let z = cut(p, 0.65, 1.0);
    for (i, t) in ["A", "B", "C", "D"].iter().enumerate() {
        let y = 34.0 + ((h - 68.0) * (i as f64 + 0.5)) / 4.0;
        let qq = stagger(z, 8, 0.4)(i);
        k.text(t, 24.5, y - 4.0, 7.0, 910 + i as u32, Align::Left, qq);
        if i > 0 {
            let yy = 34.0 + ((h - 68.0) * i as f64) / 4.0;
            k.ln([22.0, yy], [34.0, yy], 1.0, &PenO { seed: 920 + i as u32, color: CYAN, progress: qq, ..Default::default() });
        }
    }
    for (i, t) in ["1", "2", "3", "4"].iter().enumerate() {
        let x = 34.0 + ((w - 68.0) * (i as f64 + 0.5)) / 4.0;
        let qq = stagger(z, 8, 0.4)(i + 4);
        k.text(t, x, 24.5, 7.0, 930 + i as u32, Align::Center, qq);
        if i > 0 {
            let xx = 34.0 + ((w - 68.0) * i as f64) / 4.0;
            k.ln([xx, 22.0], [xx, 34.0], 1.0, &PenO { seed: 940 + i as u32, color: CYAN, progress: qq, ..Default::default() });
        }
    }
}

/// THE DRIVER PLATE. The same composition the 0.18.0 reference draws (harness/blueprint/plate.ts),
/// so the two can be compared mark for mark. 720x1280 is the reference size.
pub fn plate(w: usize, h: usize, t: f32, probe: bool) -> Vec<u8> {
    let (fw, fh) = (w as f64, h as f64);
    let s = fw / 720.0;
    let mut c = Canvas::new(w, h);
    c.scale(s as f32, s as f32);
    sheet(&mut c, 720.0, 1280.0);
    {
        let mut k = Kit::new(&mut c);
        border(&mut k, 720.0, 1280.0, 1.0);
        let _ = t;
        k.circle(360.0, 300.0, 90.0, 1.6, &PenO { seed: 5, ..Default::default() });
        k.chain_ring(360.0, 300.0, 150.0, 1.1, &PenO { seed: 7, ..Default::default() });
        let part = [[280.0, 560.0], [440.0, 560.0], [440.0, 700.0], [280.0, 700.0]];
        k.fill(&part, CYAN, 0.25);
        k.hatch(&part, 0.7, 9.0, 0.9, 11, CYAN, 0.8, 1.0);
        let mut closed: Vec<P> = part.to_vec();
        closed.push(part[0]);
        k.pen(&closed, 1.8, &PenO { seed: 3, closed: true, taper: 0.4, ..Default::default() });
        k.dim([280.0, 560.0], [440.0, 560.0], -40.0, "160", 21, 1.0, 11.0);
        k.dim([440.0, 560.0], [440.0, 700.0], 40.0, "140", 31, 1.0, 11.0);
        k.balloon("1", [470.0, 520.0], [430.0, 580.0], 41, 1.0);
        k.callout("SECTION A-A", [120.0, 980.0], [330.0, 700.0], 51, true, 1.0, 12.0);
        k.text("BLUEPRINT KIT", 120.0, 1080.0, 16.0, 61, Align::Left, 1.0);
    }
    let _ = probe;
    let mut rgb = vec![255u8; w * h * 3];
    c.compose_into(&mut rgb);
    rgb
}

/// The same plate with its marks drawn on progressively, in the engine's order. This is the film
/// check: plate() is the completed end state and ignores t, so a time-varying defect cannot show in it.
/// Not called by the harness; the merge contract's entries are untouched.
pub fn frame(w: usize, h: usize, q: f64) -> Vec<u8> {
    let (fw, fh) = (w as f64, h as f64);
    let s = fw / 720.0;
    let mut c = Canvas::new(w, h);
    c.scale(s as f32, s as f32);
    sheet(&mut c, 720.0, 1280.0);
    let seg = |a: f64, b: f64| ((q - a) / (b - a)).clamp(0.0, 1.0);
    {
        let mut k = Kit::new(&mut c);
        border(&mut k, 720.0, 1280.0, seg(0.00, 0.18));
        k.circle(360.0, 300.0, 90.0, 1.6, &PenO { seed: 5, progress: seg(0.12, 0.34), ..Default::default() });
        k.chain_ring(360.0, 300.0, 150.0, 1.1, &PenO { seed: 7, progress: seg(0.30, 0.50), ..Default::default() });
        let part = [[280.0, 560.0], [440.0, 560.0], [440.0, 700.0], [280.0, 700.0]];
        k.fill(&part, CYAN, 0.25);
        k.hatch(&part, 0.7, 9.0, 0.9, 11, CYAN, 0.8, seg(0.45, 0.66));
        let mut closed: Vec<P> = part.to_vec();
        closed.push(part[0]);
        k.pen(&closed, 1.8, &PenO { seed: 3, closed: true, taper: 0.4, progress: seg(0.40, 0.58), ..Default::default() });
        k.dim([280.0, 560.0], [440.0, 560.0], -40.0, "160", 21, seg(0.58, 0.72), 11.0);
        k.dim([440.0, 560.0], [440.0, 700.0], 40.0, "140", 31, seg(0.66, 0.80), 11.0);
        k.balloon("1", [470.0, 520.0], [430.0, 580.0], 41, seg(0.78, 0.88));
        k.callout("SECTION A-A", [120.0, 980.0], [330.0, 700.0], 51, true, seg(0.86, 0.95), 12.0);
        k.text("BLUEPRINT KIT", 120.0, 1080.0, 16.0, 61, Align::Left, seg(0.93, 1.0));
    }
    let mut rgb = vec![255u8; w * h * 3];
    c.compose_into(&mut rgb);
    rgb
}
