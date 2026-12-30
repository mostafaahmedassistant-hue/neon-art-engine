//! Face-off shot: two silhouettes, blue and red auras, lightning, clash. t = seconds (0..5).
pub const KIT: &str = "issen";

fn h(n: u32) -> f32 { let mut x = n.wrapping_mul(0x9E3779B9) ^ 0x5bd1e995; x ^= x >> 15; x = x.wrapping_mul(0x2c1b3c6d); x ^= x >> 13; (x & 0xffffff) as f32 / 16777215.0 }
fn sm(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
type C = [f32; 3];
const BLUE: C = [0.12, 0.50, 1.0];
const RED: C = [1.0, 0.08, 0.18];

struct Img { w: usize, h: usize, px: Vec<C>, z: f32, sx: f32, sy: f32, u: f32 }
impl Img {
    // world is 1920x1080; camera zoom + shake
    fn to_px(&self, x: f32, y: f32) -> (f32, f32) { let k = self.u; (((x - 960.0) * self.z + 960.0 + self.sx) * k, ((y - 600.0) * self.z + 600.0 + self.sy) * k) }
    fn k(&self) -> f32 { self.z * self.u }
    fn each(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, mut f: impl FnMut(f32, f32, &mut C)) {
        let (a, b) = (x0.max(0.0) as usize, y0.max(0.0) as usize);
        let (c, d) = ((x1.max(0.0) as usize + 1).min(self.w), (y1.max(0.0) as usize + 1).min(self.h));
        for y in b..d { for x in a..c { f(x as f32, y as f32, &mut self.px[y * self.w + x]); } }
    }
    /// tapered capsule: solid fill (mix) or additive glow
    fn line(&mut self, p: (f32, f32), q: (f32, f32), r0: f32, r1: f32, col: C, a: f32, glow: f32) {
        let (p, q, k) = (self.to_px(p.0, p.1), self.to_px(q.0, q.1), self.k());
        let (r0, r1, glow) = (r0 * k, r1 * k, glow * k);
        let m = r0.max(r1) + glow * 3.0 + 2.0;
        let (dx, dy) = (q.0 - p.0, q.1 - p.1); let l2 = (dx * dx + dy * dy).max(1e-3);
        self.each(p.0.min(q.0) - m, p.1.min(q.1) - m, p.0.max(q.0) + m, p.1.max(q.1) + m, |x, y, c| {
            let u = (((x - p.0) * dx + (y - p.1) * dy) / l2).clamp(0.0, 1.0);
            let d = ((x - p.0 - dx * u).powi(2) + (y - p.1 - dy * u).powi(2)).sqrt() - (r0 + (r1 - r0) * u);
            if glow > 0.0 { let g = a * if d <= 0.0 { 1.0 } else { (-(d / glow)).exp() }; for i in 0..3 { c[i] += col[i] * g; } }
            else { let cov = (0.5 - d).clamp(0.0, 1.0) * a; for i in 0..3 { c[i] += (col[i] - c[i]) * cov; } }
        });
    }
    fn poly(&mut self, pts: &[(f32, f32)], col: C) {
        let v: Vec<(f32, f32)> = pts.iter().map(|p| self.to_px(p.0, p.1)).collect();
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in &v { x0 = x0.min(p.0); y0 = y0.min(p.1); x1 = x1.max(p.0); y1 = y1.max(p.1); }
        self.each(x0, y0, x1, y1, |x, y, c| {
            let mut n = 0;
            for (sx, sy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let (px, py) = (x + sx, y + sy); let mut ins = false; let mut j = v.len() - 1;
                for i in 0..v.len() { let (a, b) = (v[i], v[j]); if (a.1 > py) != (b.1 > py) && px < (b.0 - a.0) * (py - a.1) / (b.1 - a.1) + a.0 { ins = !ins; } j = i; }
                if ins { n += 1; }
            }
            let cov = n as f32 / 4.0; for i in 0..3 { c[i] += (col[i] - c[i]) * cov; }
        });
    }
    fn bolt(&mut self, a: (f32, f32), b: (f32, f32), jit: f32, col: C, w: f32, seed: u32) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1); let l = (dx * dx + dy * dy).sqrt().max(1.0); let (nx, ny) = (-dy / l, dx / l);
        let mut prev = a;
        for i in 1..=9u32 {
            let u = i as f32 / 9.0; let o = if i == 9 { 0.0 } else { (h(seed * 31 + i) - 0.5) * 2.0 * jit };
            let cur = (a.0 + dx * u + nx * o, a.1 + dy * u + ny * o);
            self.line(prev, cur, w * 2.0, w * 1.6, col, 0.35, 9.0);
            self.line(prev, cur, w * 0.6, w * 0.4, [0.85, 0.93, 1.0], 0.9, 0.0);
            prev = cur;
        }
    }
}

/// Joints facing +1: head, chest, hip, back knee/foot, front knee/foot, back elbow/hand, front elbow/hand; sword angle (deg, y down).
#[derive(Clone, Copy)]
struct Pose { j: [(f32, f32); 11], sw: f32 }
const fn po(j: [(f32, f32); 11], sw: f32) -> Pose { Pose { j, sw } }
const GUARD: Pose = po([(16.,495.),(10.,550.),(4.,690.),(-70.,800.),(-105.,925.),(62.,797.),(72.,925.),(-55.,622.),(5.,655.),(62.,625.),(40.,660.)], 155.);
const CHARGE: Pose = po([(30.,548.),(18.,598.),(-6.,722.),(-105.,810.),(-160.,925.),(95.,808.),(115.,925.),(-85.,622.),(-70.,690.),(80.,655.),(62.,718.)], 165.);
const THRUST: Pose = po([(52.,520.),(32.,572.),(-12.,702.),(-92.,805.),(-170.,925.),(100.,790.),(105.,925.),(5.,628.),(70.,622.),(72.,598.),(100.,618.)], 8.);
const READY: Pose = po([(72.,578.),(38.,620.),(-22.,735.),(-120.,830.),(-190.,925.),(90.,800.),(70.,925.),(-20.,690.),(18.,700.),(75.,672.),(30.,702.)], 172.);
const RUN_A: Pose = po([(125.,560.),(78.,598.),(-5.,700.),(-110.,760.),(-215.,810.),(100.,790.),(95.,920.),(10.,640.),(-45.,672.),(95.,665.),(40.,692.)], 178.);
const RUN_B: Pose = po([(125.,572.),(78.,610.),(-5.,712.),(60.,815.),(-70.,880.),(70.,810.),(-20.,790.),(10.,652.),(-45.,684.),(95.,677.),(40.,704.)], 172.);
const CUT: Pose = po([(100.,548.),(62.,592.),(0.,716.),(-105.,822.),(-205.,925.),(125.,800.),(130.,925.),(-30.,625.),(-100.,640.),(140.,568.),(200.,525.)], -28.);
const DOWN: Pose = po([(8.,478.),(6.,535.),(2.,685.),(-28.,805.),(-42.,925.),(34.,805.),(48.,925.),(-40.,625.),(-30.,700.),(48.,620.),(70.,695.)], 62.);
const HURT: Pose = po([(-75.,520.),(-40.,570.),(5.,695.),(-55.,810.),(-120.,925.),(80.,800.),(60.,925.),(-120.,590.),(-175.,540.),(30.,600.),(90.,545.)], -75.);
const KNEEL: Pose = po([(35.,665.),(15.,715.),(-15.,825.),(-85.,915.),(-175.,920.),(75.,830.),(65.,925.),(-30.,790.),(-15.,860.),(60.,790.),(85.,865.)], 25.);

fn mix(a: Pose, b: Pose, u: f32) -> Pose {
    let mut o = a; for i in 0..11 { o.j[i] = (a.j[i].0 + (b.j[i].0 - a.j[i].0) * u, a.j[i].1 + (b.j[i].1 - a.j[i].1) * u); }
    o.sw = a.sw + (b.sw - a.sw) * u; o
}
/// keyframes (time, pose), eased between
fn track(t: f32, k: &[(f32, Pose)]) -> Pose {
    if t <= k[0].0 { return k[0].1; }
    for w in k.windows(2) { if t <= w[1].0 { return mix(w[0].1, w[1].1, sm(w[0].0, w[1].0, t)); } }
    k[k.len() - 1].1
}
/// breathing and weight shift: feet stay planted, upper body moves
fn breathe(mut p: Pose, t: f32, amp: f32) -> Pose {
    let b = (t * 5.0).sin() * amp; let c = (t * 2.6).sin() * amp;
    for i in [0, 1, 7, 8, 9, 10] { p.j[i].1 += b; p.j[i].0 += c * 0.5; }
    p.j[2].1 += b * 0.5; p.sw += b * 0.4; p
}

fn fighter(im: &mut Img, x: f32, d: f32, col: C, long_hair: bool, t: f32, q: Pose) {
    let rim = [col[0] * 0.8 + 0.2, col[1] * 0.8 + 0.2, col[2] * 0.8 + 0.2];
    let [hd, ch, hp, kb, fb, kf, ff, eb, hb, ef, hf] = q.j;
    let a = q.sw.to_radians(); let dir = (a.cos(), a.sin());
    for (ox, oy, rimmed) in [(d * 7.0, -5.0, true), (0.0, 0.0, false)] {
        let body = if rimmed { rim } else if long_hair { [0.09, 0.02, 0.05] } else { [0.05, 0.08, 0.16] };
        let hair = if rimmed { rim } else if long_hair { [0.80, 0.78, 0.86] } else { [0.015, 0.02, 0.05] };
        let p = |v: (f32, f32)| (x + d * v.0 + ox, v.1 + oy);
        let w = (t * 9.0).sin() * 18.0; let w2 = (t * 9.0 + 2.0).sin() * 18.0;
        let hh = |a: f32, b: f32| p((hd.0 + a, hd.1 + b));
        if long_hair { im.poly(&[hh(-20., -27.), hh(14., -5.), hh(-46., 45.), hh(-126. + w, 145.), hh(-111., 95.), hh(-206. - w2, 125.), hh(-106., 25.), hh(-156. + w2, 15.), hh(-61., -25.)], hair); }
        for (knee, foot) in [(kb, fb), (kf, ff)] {
            im.line(p((hp.0, hp.1)), p(knee), 30.0, 20.0, body, 1.0, 0.0); im.line(p(knee), p(foot), 20.0, 13.0, body, 1.0, 0.0);
            im.line(p(foot), p((foot.0 + 34.0, foot.1 + 6.0)), 13.0, 9.0, body, 1.0, 0.0);
        }
        // coat tails trail behind the hip
        im.poly(&[p((hp.0 - 28., hp.1 - 30.)), p((hp.0 + 6., hp.1)), p((hp.0 - 44., hp.1 + 70.)), p((hp.0 - 154. + w, hp.1 + 150.)), p((hp.0 - 109., hp.1 + 75.)), p((hp.0 - 185. - w2, hp.1 + 75.)), p((hp.0 - 74., hp.1))], body);
        im.poly(&[p((ch.0 - 36., ch.1 - 14.)), p((ch.0 + 38., ch.1 - 10.)), p((hp.0 + 28., hp.1 - 50.)), p((hp.0 + 34., hp.1 + 10.)), p((hp.0 - 34., hp.1 + 10.)), p((hp.0 - 26., hp.1 - 60.))], body);
        im.line(p((ch.0, ch.1 - 20.)), p((hd.0, hd.1 + 15.)), 14.0, 11.0, body, 1.0, 0.0);
        im.poly(&[hh(-28., -27.), hh(14., -33.), hh(30., -1.), hh(20., 27.), hh(-4., 35.), hh(-26., 15.)], body);
        if long_hair { im.poly(&[hh(-36., 5.), hh(-34., -33.), hh(-4., -49.), hh(28., -31.), hh(40., 3.), hh(18., -15.), hh(8., -1.), hh(-2., -19.), hh(-20., 25.)], hair); }
        else { im.poly(&[hh(-38., 20.), hh(-62., -3.), hh(-40., -7.), hh(-68. + w * 0.5, -33.), hh(-30., -29.), hh(-34., -63.), hh(-8., -45.), hh(14., -61.), hh(16., -41.), hh(46., -33.), hh(30., -25.), hh(42., 9.), hh(18., -15.), hh(8., 1.), hh(-4., -21.), hh(-20., -7.)], hair); }
        for (dx, elbow, hand) in [(-24.0, eb, hb), (24.0, ef, hf)] {
            im.line(p((ch.0 + dx, ch.1)), p(elbow), 18.0, 12.0, body, 1.0, 0.0); im.line(p(elbow), p(hand), 12.0, 9.0, body, 1.0, 0.0);
        }
    }
    let g = (x + d * hf.0, hf.1); let tip = (g.0 + d * dir.0 * 260.0, g.1 + dir.1 * 260.0);
    im.line(g, tip, 5.0, 1.0, col, 0.7, 12.0);
    im.line(g, tip, 4.0, 0.5, [0.92, 0.96, 1.0], 1.0, 0.0);
    im.line((g.0 - d * dir.0 * 38.0, g.1 - dir.1 * 38.0), g, 6.0, 6.0, [0.02, 0.02, 0.03], 1.0, 0.0);
}

pub fn plate(w: usize, ht: usize, t: f32, _probe: bool) -> Vec<u8> {
    if t >= 5.0 { return finale(w, ht, t - 5.0); }
    let charge = sm(0.0, 2.4, t); let beam = sm(2.2, 3.1, t); let clash = sm(3.0, 3.5, t);
    let f = (t * 24.0) as u32;
    let shake = 3.0 * charge + 16.0 * clash * (1.0 - sm(4.2, 5.0, t));
    let mut im = Img { u: w as f32 / 1920.0, w, h: ht, px: vec![[0.0; 3]; w * ht], z: 1.0 + 0.10 * sm(0.0, 3.0, t) + 0.05 * clash, sx: (h(f * 3 + 1) - 0.5) * shake, sy: (h(f * 3 + 2) - 0.5) * shake };
    let k = w as f32 / 1920.0;
    // sky
    for y in 0..ht { let v = y as f32 / ht as f32; for x in 0..w {
        let u = x as f32 / w as f32; let c = &mut im.px[y * w + x];
        *c = [0.025 + 0.09 * v, 0.02 + 0.07 * v, 0.07 + 0.20 * v];
        let l = (-((u - 0.12).powi(2) * 9.0 + (v - 0.6).powi(2) * 5.0)).exp(); let r = (-((u - 0.88).powi(2) * 9.0 + (v - 0.6).powi(2) * 5.0)).exp();
        for i in 0..3 { c[i] += BLUE[i] * l * 0.28 * charge + RED[i] * r * 0.28 * charge; }
    } }
    for i in 0..380u32 { let p = (h(i * 7) * 1920.0, h(i * 7 + 1) * 700.0); im.line(p, p, 1.0 + h(i * 7 + 2) * 1.2, 1.0, [0.8, 0.85, 1.0], 0.25 + 0.6 * h(i * 7 + 3), 0.0); }
    // two layers of ruined pillars and arches
    for (layer, col, base) in [(0u32, [0.07, 0.07, 0.17], 800.0f32), (1, [0.035, 0.035, 0.09], 860.0)] {
        for i in 0..11u32 {
            let s = layer * 100 + i; let x = i as f32 * 190.0 + h(s) * 90.0 - 40.0; let mid = (x - 960.0).abs() < 330.0;
            let top = base - (if mid { 90.0 } else { 220.0 }) - h(s + 50) * (if mid { 90.0 } else { 280.0 }); let hw = 18.0 + h(s + 9) * 22.0;
            im.poly(&[(x - hw, base + 80.0), (x - hw, top + 30.0), (x - hw * 0.3, top), (x + hw * 0.2, top + 26.0), (x + hw, top + 8.0), (x + hw, base + 80.0)], col);
            im.line((x - hw * 1.4, top + 46.0), (x + hw * 1.4, top + 46.0), 7.0, 7.0, col, 1.0, 0.0);
            if h(s + 3) > 0.55 && !mid { im.line((x, top + 80.0), (x + 90.0, top + 40.0), 11.0, 10.0, col, 1.0, 0.0); im.line((x + 90.0, top + 40.0), (x + 150.0, top + 70.0), 10.0, 3.0, col, 1.0, 0.0); }
        }
    }
    // floor with perspective tiles
    im.poly(&[(-200.0, 860.0), (2120.0, 860.0), (2120.0, 1200.0), (-200.0, 1200.0)], [0.055, 0.055, 0.115]);
    for i in -12..=12i32 { let x = 960.0 + i as f32 * 110.0; im.line((x, 862.0), (960.0 + i as f32 * 330.0, 1200.0), 1.5, 3.0, [0.16, 0.18, 0.34], 0.8, 0.0); }
    for i in 0..7 { let y = 862.0 + (i as f32).powf(1.7) * 14.0; im.line((-200.0, y), (2120.0, y), 1.5, 1.5, [0.16, 0.18, 0.34], 0.8, 0.0); }
    im.line((380.0, 930.0), (540.0, 930.0), 6.0, 6.0, BLUE, 0.35 * charge, 45.0);
    im.line((1380.0, 930.0), (1540.0, 930.0), 6.0, 6.0, RED, 0.35 * charge, 45.0);
    // floating debris
    for i in 0..60u32 {
        let x = h(i * 11 + 500) * 1920.0; let y = 900.0 - ((h(i * 11 + 501) * 800.0 + t * (15.0 + 60.0 * h(i * 11 + 502)) * (0.3 + charge)) % 850.0);
        let r = 3.0 + h(i * 11 + 503).powi(3) * 24.0; let a = t * (h(i * 11 + 504) - 0.5) * 3.0 + i as f32;
        let pts: Vec<(f32, f32)> = (0..4).map(|j| { let q = a + j as f32 * 1.57; let rr = r * (0.55 + h(i * 11 + 505 + j) * 0.8); (x + q.cos() * rr, y + q.sin() * rr) }).collect();
        im.poly(&pts, [0.09, 0.08, 0.17]);
    }
    // auras: flame tongues and crackling bolts
    for (side, x, col) in [(0u32, 460.0f32, BLUE), (1, 1460.0, RED)] {
        let d = if side == 0 { 1.0 } else { -1.0 };
        for i in 0..16u32 {
            let s = side * 1000 + i + (f / 3) * 40;
            let a = (x + (h(s) - 0.5) * 150.0, 920.0 - h(s + 1) * 300.0);
            let b = (a.0 - d * h(s + 2) * 190.0 * charge, a.1 - (60.0 + h(s + 3) * 260.0) * charge);
            im.line(a, b, 16.0 * charge, 0.0, col, 0.09, 22.0);
        }
        for i in 0..7u32 {
            if h(side * 77 + i + f / 2 * 13) > 0.25 + 0.65 * charge { continue; }
            let s = side * 3000 + i + (f / 2) * 50;
            let a = (x + (h(s) - 0.5) * 80.0, 540.0 + h(s + 1) * 320.0);
            let b = (a.0 - d * (80.0 + h(s + 2) * 300.0), a.1 - 250.0 + h(s + 3) * 340.0);
            im.bolt(a, b, 40.0, col, 2.6, s);
        }
    }
    let act = |t: f32| breathe(track(t, &[(0.3, GUARD), (1.4, CHARGE), (2.0, CHARGE), (2.4, THRUST)]), t, 6.0);
    let strain = (t * 21.0).sin() * 5.0 * clash;
    fighter(&mut im, 460.0 - 35.0 * clash * sm(3.0, 4.6, t) + strain, 1.0, BLUE, false, t, act(t));
    fighter(&mut im, 1460.0 + 35.0 * clash * sm(3.0, 4.6, t) + strain, -1.0, RED, true, t + 1.3, act(t - 0.07));
    // beams meet, then the clash sphere
    if beam > 0.0 {
        let mid = 960.0 + (t * 5.0).sin() * 10.0 * clash;
        for (x, col, s) in [(540.0f32, BLUE, 0u32), (1380.0, RED, 1)] {
            let len = (mid - x) * beam;
            // braided, writhing strands that flare toward the clash; no straight core
            for n in 0..9u32 {
                let ph = h(s * 90 + n) * 6.283; let fq = 1.5 + h(s * 90 + n + 20) * 2.5; let amp = if n < 3 { 10.0 + 6.0 * n as f32 } else { 20.0 + h(s * 90 + n + 40) * 55.0 };
                let at = |u: f32| {
                    let env = (u * 3.1416).sin() * 0.75 + u * 0.25;
                    let wob = (u * fq * 6.283 - t * 9.0 + ph).sin() + 0.45 * (u * fq * 15.0 - t * 15.0 + ph * 2.0).sin();
                    (x + len * u, 620.0 + wob * amp * env * (1.0 - 0.6 * sm(0.85, 1.0, u)))
                };
                for i in 0..44 {
                    let (u0, u1) = (i as f32 / 44.0, (i + 1) as f32 / 44.0);
                    let r = |u: f32| (1.0 + 9.0 * u * h(s * 90 + n + 60)) * beam;
                    im.line(at(u0), at(u1), r(u0), r(u1), col, 0.16, 10.0);
                    if n < 3 { im.line(at(u0), at(u1), r(u0) * 0.3, r(u1) * 0.3, [0.85, 0.92, 1.0], 0.75, 0.0); }
                }
            }
            // sparks streaming into the clash
            for i in 0..70u32 {
                let q = s * 700 + i; let u = (h(q) + t * (1.2 + h(q + 1))).fract();
                let y = 620.0 + (h(q + 2) - 0.5) * 200.0 * (1.0 - u * u);
                im.line((x + len * u, y), (x + len * (u - 0.06).max(0.0), y), 2.5, 0.0, col, 0.8 * u, 4.0);
            }
        }
    }
    if clash > 0.0 {
        let c = (960.0, 620.0);
        im.line(c, c, 50.0 * clash, 50.0 * clash, [0.9, 0.92, 1.0], 1.0, 45.0);
        for i in 0..44u32 { let a = h(i + f * 61) * 6.283; let r = (150.0 + h(i * 3 + f) * 420.0) * clash; im.line(c, (c.0 + a.cos() * r, c.1 + a.sin() * r), 5.0, 0.0, if a.cos() < 0.0 { BLUE } else { RED }, 0.7, 4.0); }
        for (rr, sp) in [(230.0f32, 0.0f32), (150.0, 0.35)] {
            let r = rr * (0.4 + 0.6 * sm(3.0 + sp, 3.9 + sp, t)) + 6.0 * (t * 31.0).sin();
            for i in 0..72 { let (a, b) = (i as f32 / 72.0 * 6.2832, (i + 1) as f32 / 72.0 * 6.2832); im.line((c.0 + a.cos() * r, c.1 + a.sin() * r), (c.0 + b.cos() * r, c.1 + b.sin() * r), 3.0, 3.0, [0.55, 0.75, 1.0], 0.35 * clash, 5.0); }
        }
    }
    // end flash, fade in, soft tone map, vignette
    let flash = sm(4.45, 4.95, t); let fade = sm(0.0, 0.5, t);
    let mut out = vec![0u8; w * ht * 3];
    for y in 0..ht { for x in 0..w {
        let (u, v) = ((x as f32 / k - 960.0) / 960.0, (y as f32 / k - 540.0) / 960.0);
        let vig = 1.0 - 0.45 * (u * u + v * v).min(1.0);
        for i in 0..3 {
            let mut c = im.px[y * w + x][i];
            if c > 0.75 { c = 0.75 + 0.25 * (1.0 - (-(c - 0.75) * 2.0).exp()); }
            c = c * vig * fade; c += (1.0 - c) * flash;
            out[(y * w + x) * 3 + i] = (c.clamp(0.0, 1.0) * 255.0) as u8;
        }
    } }
    out
}

fn ell(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<(f32, f32)> { (0..72).map(|i| { let a = i as f32 / 72.0 * 6.2832; (cx + a.cos() * rx, cy + a.sin() * ry) }).collect() }

/// 0..1 eye close-up, 1..2.4 dash and cut, 2.4..6 aftermath under the title.
fn finale(w: usize, ht: usize, t: f32) -> Vec<u8> {
    let f = (t * 24.0) as u32;
    let hit = sm(1.75, 1.85, t);
    let shake = 4.0 + 30.0 * hit * (1.0 - sm(1.9, 2.8, t));
    let still = 1.0 - sm(2.4, 2.6, t);
    let z = if t < 1.0 { 1.0 + 0.12 * t } else { 1.0 + 0.05 * sm(2.4, 6.0, t) };
    let mut im = Img { u: w as f32 / 1920.0, w, h: ht, px: vec![[0.02, 0.02, 0.06]; w * ht], z, sx: (h(f * 3 + 7) - 0.5) * shake * still, sy: (h(f * 3 + 8) - 0.5) * shake * still };
    for y in 0..ht { let v = y as f32 / ht as f32; for x in 0..w { im.px[y * w + x] = [0.02 + 0.08 * v, 0.02 + 0.09 * v, 0.07 + 0.24 * v]; } }
    if t < 1.0 {
        // eye: lids, iris, pupil, hair strands across
        im.poly(&[(-300.0, -200.0), (2200.0, -200.0), (2200.0, 1300.0), (-300.0, 1300.0)], [0.05, 0.05, 0.11]);
        let open = 0.25 + 0.75 * sm(0.15, 0.4, t);
        let lid = |u: f32, k: f32| (330.0 + u * 1260.0, 560.0 + k * (u * 3.1416).sin() * open);
        let mut almond: Vec<(f32, f32)> = (0..=30).map(|i| lid(i as f32 / 30.0, -250.0)).collect();
        almond.extend((0..=30).rev().map(|i| lid(i as f32 / 30.0, 190.0)));
        im.poly(&almond, [0.55, 0.66, 0.85]);
        let glow = sm(0.3, 0.9, t);
        im.poly(&ell(960.0, 540.0, 215.0, 215.0 * open), [0.03, 0.16, 0.45]);
        im.poly(&ell(960.0, 550.0, 180.0, 180.0 * open), [0.08, 0.45, 0.95]);
        for i in 0..90u32 { let a = i as f32 / 90.0 * 6.2832; let r = 110.0 + h(i) * 65.0; im.line((960.0 + a.cos() * 70.0, 550.0 + a.sin() * 70.0 * open), (960.0 + a.cos() * r, 550.0 + a.sin() * r * open), 3.0, 0.5, [0.6, 0.9, 1.0], 0.25 + 0.5 * glow, 0.0); }
        im.poly(&ell(960.0, 550.0, 62.0 - 14.0 * glow, (62.0 - 14.0 * glow) * open), [0.0, 0.01, 0.04]);
        im.line((885.0, 470.0), (885.0, 470.0), 34.0, 34.0, [1.0, 1.0, 1.0], 1.0, 0.0);
        im.line((1045.0, 620.0), (1045.0, 620.0), 14.0, 14.0, [1.0, 1.0, 1.0], 0.9, 0.0);
        for i in 0..30 { let (a, b) = (lid(i as f32 / 30.0, -250.0), lid((i + 1) as f32 / 30.0, -250.0)); let r = 10.0 + 22.0 * (i as f32 / 30.0 * 3.1416).sin(); im.line(a, b, r, r, [0.01, 0.01, 0.03], 1.0, 0.0); }
        for i in 0..9u32 { let x = 200.0 + i as f32 * 190.0 + h(i + 40) * 90.0; let sway = (t * 3.0 + i as f32).sin() * 18.0; im.poly(&[(x - 80.0, -100.0), (x + 70.0, -100.0), (x + 40.0 + sway, 190.0 + h(i + 60) * 280.0)], [0.008, 0.012, 0.035]); }
        for i in 0..4u32 { im.bolt((960.0, 550.0), (960.0 + (h(i + f / 2 * 9) - 0.5) * 1700.0, 100.0 + h(i * 5 + f / 2) * 900.0), 60.0, BLUE, 2.0 * glow, i * 13 + f / 2); }
    } else {
        let after = sm(2.4, 2.6, t);
        for i in 0..380u32 { let p = (h(i * 7) * 1920.0, h(i * 7 + 1) * 750.0); im.line(p, p, 1.5, 1.0, [0.8, 0.85, 1.0], 0.3 + 0.6 * h(i * 7 + 3), 0.0); }
        for i in 0..11u32 { let x = i as f32 * 190.0 + h(i) * 90.0 - 40.0; let top = 620.0 - h(i + 50) * (if (x - 960.0).abs() < 400.0 { 80.0 } else { 380.0 }); let hw = 22.0 + h(i + 9) * 26.0;
            im.poly(&[(x - hw, 900.0), (x - hw, top + 30.0), (x - hw * 0.3, top), (x + hw * 0.2, top + 26.0), (x + hw, top + 8.0), (x + hw, 900.0)], [0.05, 0.05, 0.13]); }
        im.poly(&[(-200.0, 860.0), (2120.0, 860.0), (2120.0, 1200.0), (-200.0, 1200.0)], [0.05, 0.055, 0.11]);
        if t < 2.4 {
            // dash: swordsman streaks left to right, afterimages behind
            let u = sm(1.3, 1.75, t); let x = 360.0 + 1360.0 * u;
            let red = track(t, &[(1.45, GUARD), (1.75, CHARGE), (1.82, CHARGE), (1.98, HURT), (2.4, KNEEL)]);
            fighter(&mut im, 1400.0 + 90.0 * sm(1.82, 2.2, t), -1.0, RED, true, t, breathe(red, t, 4.0));
            if u > 0.0 && u < 1.0 { for i in 1..7 { let o = x - i as f32 * 110.0; im.line((o, 520.0), (o - 150.0, 520.0), 5.0, 0.0, BLUE, 0.6, 14.0); im.line((o, 700.0), (o - 220.0, 700.0), 9.0, 0.0, BLUE, 0.5, 18.0); } }
            let blue = if t < 1.3 { track(t, &[(1.0, GUARD), (1.25, READY)]) }
                else if t < 1.7 { mix(READY, mix(RUN_A, RUN_B, 0.5 + 0.5 * (t * 26.0).sin()), sm(1.3, 1.38, t)) }
                else { track(t, &[(1.7, RUN_A), (1.76, READY), (1.86, CUT)]) };
            fighter(&mut im, x, 1.0, BLUE, false, t * 3.0, blue);
            if hit > 0.0 {
                let fade = 1.0 - sm(2.0, 2.4, t);
                im.line((-100.0, 800.0), (2020.0, 420.0), 2.0, 26.0 * fade, BLUE, 0.9, 40.0 * fade);
                im.line((-100.0, 800.0), (2020.0, 420.0), 2.0, 9.0 * fade, [1.0, 1.0, 1.0], 1.0, 5.0);
                for i in 0..90u32 { let a = h(i + 900) * 6.283; let r = (60.0 + h(i + 901) * 700.0) * (t - 1.78).max(0.0) * 2.0; let c = (1400.0 + a.cos() * r, 560.0 + a.sin() * r); im.line(c, (c.0 - a.cos() * 45.0, c.1 - a.sin() * 45.0), 6.0, 0.0, RED, 0.85 * fade, 6.0); }
            }
        } else {
            // aftermath: the cut hangs in the sky
            let (a, b) = ((-100.0, 520.0), (2020.0, 110.0));
            let pulse = 1.0 + 0.2 * (t * 7.0).sin();
            im.line(a, b, 14.0 * pulse, 14.0 * pulse, BLUE, 0.7, 45.0);
            im.line(a, b, 4.0, 4.0, [1.0, 1.0, 1.0], 1.0, 6.0);
            for i in 0..5u32 { let u = h(i + f / 3 * 11); let p = (a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u); im.bolt(p, (p.0 + (h(i + 5 + f / 3) - 0.5) * 420.0, p.1 + (h(i + 9 + f / 3) - 0.3) * 260.0), 35.0, BLUE, 2.0, i + f / 3 * 7); }
            im.line((960.0, 865.0), (960.0, 1100.0), 6.0, 30.0, BLUE, 0.5, 40.0);
            for i in 0..80u32 { let x = h(i * 11) * 1920.0; let y = (h(i * 11 + 1) * 1000.0 + (t - 2.4) * (20.0 + 70.0 * h(i * 11 + 2))) % 1000.0; let r = 3.0 + h(i * 11 + 3).powi(3) * 18.0; let q = t * (h(i * 11 + 4) - 0.5) * 4.0 + i as f32;
                let pts: Vec<(f32, f32)> = (0..3).map(|j| { let g = q + j as f32 * 2.09; (x + g.cos() * r, y + g.sin() * r) }).collect();
                im.poly(&pts, if i % 4 == 0 { [0.45, 0.04, 0.09] } else { [0.09, 0.09, 0.19] }); }
            let blue = track(t, &[(2.6, CUT), (3.4, CUT), (3.9, DOWN), (4.6, DOWN), (5.3, GUARD)]);
            fighter(&mut im, 1640.0, 1.0, BLUE, false, t * 0.7, breathe(blue, t, 4.0));
        }
        let _ = after;
    }
    // white flashes at the cuts, then fade out
    let flash = (1.0 - sm(0.0, 0.25, t)).max((-((t - 1.02) / 0.07).powi(2)).exp()).max((-((t - 1.82) / 0.07).powi(2)).exp()).max((-((t - 2.45) / 0.15).powi(2)).exp());
    let fade = 1.0 - sm(5.6, 6.0, t);
    let k = w as f32 / 1920.0;
    let mut out = vec![0u8; w * ht * 3];
    for y in 0..ht { for x in 0..w {
        let (u, v) = ((x as f32 / k - 960.0) / 960.0, (y as f32 / k - 540.0) / 960.0);
        let vig = 1.0 - 0.45 * (u * u + v * v).min(1.0);
        for i in 0..3 {
            let mut c = im.px[y * w + x][i];
            if c > 0.75 { c = 0.75 + 0.25 * (1.0 - (-(c - 0.75) * 2.0).exp()); }
            c *= vig; c += (1.0 - c) * flash.min(1.0); c *= fade;
            out[(y * w + x) * 3 + i] = (c.clamp(0.0, 1.0) * 255.0) as u8;
        }
    } }
    out
}

// ------------------------------------------------------------------ .film directives: `issen ...`

const POSES: [(&str, Pose); 9] = [("guard", GUARD), ("charge", CHARGE), ("thrust", THRUST), ("ready", READY), ("run", RUN_A), ("cut", CUT), ("down", DOWN), ("hurt", HURT), ("kneel", KNEEL)];

pub enum Fx {
    Neon { r: (usize, usize), sheet: std::sync::Arc<Sheet>, p: (f32, f32), size: f32, col: C, flip: bool },
    Aura { r: (usize, usize), p: (f32, f32), col: C },
    Beam { r: (usize, usize), a: (f32, f32), b: (f32, f32), col: C },
    Clash { r: (usize, usize), p: (f32, f32) },
    Ball { r: (usize, usize), p: (f32, f32), col: C },
    Slash { f: usize, a: (f32, f32), b: (f32, f32), col: C },
    Flash { f: usize },
    Shake { r: (usize, usize), amp: f32 },
    Move { who: String, face: f32, sword: Option<C>, keys: Vec<(usize, usize, f32)> },
    Do { r: (usize, usize), model: std::sync::Arc<Model>, name: String, native: f32, face: f32, scale: f32, what: String, a: (f32, f32), b: (f32, f32) },
    Actor { r: (usize, usize), model: std::sync::Arc<Model>, native: f32, face: f32, scale: f32, keys: Vec<(usize, usize, (f32, f32))> },
    Fighter { r: (usize, usize), col: C, d: f32, scale: f32, long: bool, keys: Vec<(usize, Option<usize>, (f32, f32))> },
}

/// Read every `issen ...` line. Frames are absolute film frames; x and y are fractions of the frame.
pub fn read_fx(path: &str) -> Result<Vec<Fx>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let t: Vec<&str> = line.split_whitespace().collect();
        if t.first() != Some(&"issen") { continue; }
        let at = format!("{path}:{}", n + 1);
        let num = |i: usize| t.get(i).and_then(|v| v.parse::<f32>().ok()).ok_or(format!("{at}: missing or bad number in field {i}"));
        let int = |i: usize| num(i).map(|v| v as usize);
        let col = |i: usize| match t.get(i).copied() { Some("blue") => Ok(BLUE), Some("red") => Ok(RED), Some("gold") => Ok([1.0, 0.65, 0.08]), Some("green") => Ok([0.1, 0.9, 0.35]), Some("purple") => Ok([0.6, 0.15, 1.0]), Some("pink") => Ok([1.0, 0.12, 0.62]), Some("teal") => Ok([0.05, 0.85, 0.8]), Some("white") => Ok([0.75, 0.82, 1.0]), o => Err(format!("{at}: colour {o:?} (blue, red, gold, green, purple, pink, teal, white)")) };
        out.push(match t.get(1).copied() {
            Some("aura") => Fx::Aura { r: (int(2)?, int(3)?), p: (num(4)?, num(5)?), col: col(6)? },
            Some("beam") => Fx::Beam { r: (int(2)?, int(3)?), a: (num(4)?, num(5)?), b: (num(6)?, num(7)?), col: col(8)? },
            Some("clash") => Fx::Clash { r: (int(2)?, int(3)?), p: (num(4)?, num(5)?) },
            Some("ball") => Fx::Ball { r: (int(2)?, int(3)?), p: (num(4)?, num(5)?), col: col(6)? },
            Some("slash") => Fx::Slash { f: int(2)?, a: (num(3)?, num(4)?), b: (num(5)?, num(6)?), col: col(7)? },
            Some("flash") => Fx::Flash { f: int(2)? },
            Some("fx") => {
                // issen fx <f0> <f1> <name> <x>,<y> <size> <colour> [left]
                let name = t.get(4).ok_or(format!("{at}: fx wants an effect name"))?;
                let (x, y) = t.get(5).and_then(|v| v.split_once(',')).and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?))).ok_or(format!("{at}: field 5 is not <x>,<y>"))?;
                let sheet = load_sheet(name).map_err(|e| format!("{at}: {e}"))?;
                Fx::Neon { r: (int(2)?, int(3)?), sheet, p: (x, y), size: num(6)?, col: col(7)?, flip: t.get(8) == Some(&"left") }
            }
            Some("do") => {
                // issen do <f0> <f1> <model> <right|left> <height> <movement> <x>,<y> [<x2>,<y2>]
                let name = t.get(4).ok_or(format!("{at}: do wants a model folder name"))?.to_string();
                let face = match t.get(5).copied() { Some("right") => 1.0, Some("left") => -1.0, _ => return Err(format!("{at}: facing is right or left")) };
                let what = t.get(7).ok_or(format!("{at}: do wants a movement"))?.to_string();
                if Chain::parse(&what, usize::MAX / 2).is_none() { return Err(format!("{at}: movement {what:?} is not one of {MOVES:?}, or a chain such as walk:48+wave")); }
                let xy = |i: usize| -> Result<(f32, f32), String> {
                    let bad = || format!("{at}: field {i} is not <x>,<y>");
                    let (x, y) = t.get(i).and_then(|v| v.split_once(',')).ok_or_else(bad)?;
                    Ok((x.parse().map_err(|_| bad())?, y.parse().map_err(|_| bad())?))
                };
                let a = xy(8)?;
                let b = if t.len() > 9 { xy(9)? } else { a };
                let model = load_model(&name).map_err(|e| format!("{at}: {e}"))?;
                Fx::Do { r: (int(2)?, int(3)?), model, native: if name.starts_with("red-duelist") { -1.0 } else { 1.0 }, name, face, scale: num(6)?, what, a, b }
            }
            Some("actor") => {
                // issen actor <f0> <f1> <model> <right|left> <height> <frame>:<pose>@<x>,<y> ...
                let name = t.get(4).ok_or(format!("{at}: actor wants a model folder name"))?.to_string();
                let face = match t.get(5).copied() { Some("right") => 1.0, Some("left") => -1.0, _ => return Err(format!("{at}: facing is right or left")) };
                let mut keys = Vec::new();
                for k in &t[7.min(t.len())..] {
                    let bad = || format!("{at}: key {k:?} is not <frame>:<pose>@<x>,<y>");
                    let (f, rest) = k.split_once(':').ok_or_else(bad)?;
                    let (pose, xy) = rest.split_once('@').ok_or_else(bad)?;
                    let (x, y) = xy.split_once(',').ok_or_else(bad)?;
                    let pose = DOLL.iter().position(|p| p.0 == pose).ok_or(format!("{at}: unknown pose {pose:?}"))?;
                    keys.push((f.parse().map_err(|_| bad())?, pose, (x.parse().map_err(|_| bad())?, y.parse().map_err(|_| bad())?)));
                }
                if keys.is_empty() { return Err(format!("{at}: actor needs at least one key")); }
                let model = load_model(&name).map_err(|e| format!("{at}: {e}"))?;
                Fx::Actor { r: (int(2)?, int(3)?), model, native: if name.starts_with("red-duelist") { -1.0 } else { 1.0 }, face, scale: num(6)?, keys }
            }
            Some("move") => {
                // issen move <name> <right|left> <none|colour> <frame>:<pose>@<x> ...
                let who = t.get(2).ok_or(format!("{at}: move wants a character name"))?.to_string();
                let face = match t.get(3).copied() { Some("right") => 1.0, Some("left") => -1.0, _ => return Err(format!("{at}: facing is right or left")) };
                let sword = if t.get(4) == Some(&"none") { None } else { Some(col(4)?) };
                let mut keys = Vec::new();
                for k in &t[5.min(t.len())..] {
                    let bad = || format!("{at}: key {k:?} is not <frame>:<pose>@<x>");
                    let (f, rest) = k.split_once(':').ok_or_else(bad)?;
                    let (name, x) = rest.split_once('@').ok_or_else(bad)?;
                    let pose = ACTS.iter().position(|p| p.0 == name).ok_or(format!("{at}: unknown pose {name:?}"))?;
                    keys.push((f.parse().map_err(|_| bad())?, pose, x.parse().map_err(|_| bad())?));
                }
                if keys.is_empty() { return Err(format!("{at}: move needs at least one key")); }
                Fx::Move { who, face, sword, keys }
            }
            Some("shake") => Fx::Shake { r: (int(2)?, int(3)?), amp: num(4)? },
            Some("fighter") => {
                // issen fighter <f0> <f1> <colour> <right|left> <scale> <short|long> <frame>:<pose>@<x>,<y> ...
                let d = match t.get(5).copied() { Some("right") => 1.0, Some("left") => -1.0, _ => return Err(format!("{at}: facing is right or left")) };
                let mut keys = Vec::new();
                for k in &t[8.min(t.len())..] {
                    let bad = || format!("{at}: key {k:?} is not <frame>:<pose>@<x>,<y>");
                    let (f, rest) = k.split_once(':').ok_or_else(bad)?;
                    let (name, xy) = rest.split_once('@').ok_or_else(bad)?;
                    let (x, y) = xy.split_once(',').ok_or_else(bad)?;
                    let pose = if name == "runloop" { None } else { Some(POSES.iter().position(|p| p.0 == name).ok_or(format!("{at}: unknown pose {name:?}"))?) };
                    keys.push((f.parse().map_err(|_| bad())?, pose, (x.parse().map_err(|_| bad())?, y.parse().map_err(|_| bad())?)));
                }
                if keys.is_empty() { return Err(format!("{at}: a fighter needs at least one key")); }
                Fx::Fighter { r: (int(2)?, int(3)?), col: col(4)?, d, scale: num(6)?, long: t.get(7) == Some(&"long"), keys }
            }
            o => return Err(format!("{at}: issen does not take {o:?}")),
        });
    }
    Ok(out)
}

/// Draw the directives that are live on film frame `f` over an rgb frame.
pub fn apply(list: &[Fx], blades: &[Blade], rgb: &mut [u8], w: usize, ht: usize, f: usize, fps: f32) {
    if list.is_empty() { return; }
    let unit = w.min(ht) as f32 / 1080.0;
    let t = f as f32 / fps;
    let live = |r: &(usize, usize)| f >= r.0 && f < r.1;
    let (mut dx, mut dy, mut flash) = (0.0f32, 0.0f32, 0.0f32);
    for e in list {
        match e {
            Fx::Shake { r, amp } if live(r) => { dx = (h(f as u32 * 3 + 1) - 0.5) * amp * unit; dy = (h(f as u32 * 3 + 2) - 0.5) * amp * unit; }
            Fx::Flash { f: at } if f >= *at => flash = flash.max(1.0 - (f - at) as f32 / (0.25 * fps)),
            Fx::Slash { f: at, .. } if f >= *at => flash = flash.max(0.8 - (f - at) as f32 / (0.15 * fps)),
            _ => {}
        }
    }
    // camera shake moves the whole picture, clamped at the edges
    let src = rgb.to_vec();
    let mut im = Img { w, h: ht, px: vec![[0.0; 3]; w * ht], z: 1.0, sx: 0.0, sy: 0.0, u: unit };
    for y in 0..ht { for x in 0..w {
        let (a, b) = ((x as f32 + dx).clamp(0.0, w as f32 - 1.0) as usize, (y as f32 + dy).clamp(0.0, ht as f32 - 1.0) as usize);
        for i in 0..3 { im.px[y * w + x][i] = src[(b * w + a) * 3 + i] as f32 / 255.0; }
    } }
    let world = |p: (f32, f32)| (p.0 * w as f32 / unit, p.1 * ht as f32 / unit);
    let tick = (f / 2) as u32;
    for e in list {
        match e {
            Fx::Neon { r, sheet, p, size, col, flip } if live(r) => {
                let u = (f - r.0) as f32 / (r.1 - r.0).max(1) as f32;
                draw_sheet(&mut im.px, w, ht, sheet, u, (p.0 * w as f32 - dx, p.1 * ht as f32 - dy), size * ht as f32, *col, *flip);
            }
            Fx::Aura { r, p, col } if live(r) => {
                let c = world(*p); let grow = sm(0.0, 1.0, (f - r.0) as f32 / fps);
                for i in 0..16u32 { let s = i + (f as u32 / 3) * 40 + (p.0 * 977.0) as u32;
                    let a = (c.0 + (h(s) - 0.5) * 190.0, c.1 + 260.0 - h(s + 1) * 320.0);
                    im.line(a, (a.0 + (h(s + 2) - 0.5) * 120.0, a.1 - (80.0 + h(s + 3) * 260.0) * grow), 17.0 * grow, 0.0, *col, 0.09, 22.0); }
                for i in 0..5u32 { let s = i * 50 + tick * 7 + (p.0 * 977.0) as u32;
                    let a = (c.0 + (h(s) - 0.5) * 90.0, c.1 + (h(s + 1) - 0.5) * 320.0);
                    im.bolt(a, (a.0 + (h(s + 2) - 0.5) * 420.0, a.1 + (h(s + 3) - 0.6) * 360.0), 36.0, *col, 2.4 * grow, s); }
            }
            Fx::Beam { r, a, b, col } if live(r) => {
                let (a, b) = (world(*a), world(*b)); let g = sm(0.0, 0.5, (f - r.0) as f32 / fps);
                let (vx, vy) = (b.0 - a.0, b.1 - a.1); let l = (vx * vx + vy * vy).sqrt().max(1.0); let (nx, ny) = (-vy / l, vx / l);
                for n in 0..9u32 {
                    let ph = h(n + 90) * 6.283; let fq = 1.5 + h(n + 110) * 2.5; let amp = if n < 3 { 10.0 + 6.0 * n as f32 } else { 20.0 + h(n + 130) * 55.0 };
                    let pt = |u: f32| { let env = (u * 3.1416).sin() * 0.75 + u * 0.25;
                        let wob = ((u * fq * 6.283 - t * 9.0 + ph).sin() + 0.45 * (u * fq * 15.0 - t * 15.0 + ph * 2.0).sin()) * amp * env * (1.0 - 0.6 * sm(0.85, 1.0, u));
                        (a.0 + vx * u * g + nx * wob, a.1 + vy * u * g + ny * wob) };
                    for i in 0..44 { let (u0, u1) = (i as f32 / 44.0, (i + 1) as f32 / 44.0); let rr = |u: f32| (1.0 + 9.0 * u * h(n + 150)) * g;
                        im.line(pt(u0), pt(u1), rr(u0), rr(u1), *col, 0.16, 10.0);
                        if n < 3 { im.line(pt(u0), pt(u1), rr(u0) * 0.3, rr(u1) * 0.3, [0.85, 0.92, 1.0], 0.75, 0.0); } }
                }
            }
            Fx::Clash { r, p } if live(r) => {
                let c = world(*p); let age = (f - r.0) as f32 / fps; let g = sm(0.0, 0.5, age);
                im.line(c, c, 50.0 * g, 50.0 * g, [0.9, 0.92, 1.0], 1.0, 45.0);
                for i in 0..44u32 { let q = h(i + f as u32 * 61) * 6.283; let rr = (150.0 + h(i * 3 + f as u32) * 420.0) * g; im.line(c, (c.0 + q.cos() * rr, c.1 + q.sin() * rr), 5.0, 0.0, if q.cos() < 0.0 { BLUE } else { RED }, 0.7, 4.0); }
                for (rad, late) in [(230.0f32, 0.0f32), (150.0, 0.35)] { let rr = rad * (0.4 + 0.6 * sm(late, late + 0.9, age)) + 6.0 * (t * 31.0).sin(); let ring = ell(c.0, c.1, rr, rr);
                    for i in 0..72 { im.line(ring[i], ring[(i + 1) % 72], 3.0, 3.0, [0.55, 0.75, 1.0], 0.35 * g, 5.0); } }
            }
            Fx::Ball { r, p, col } if live(r) => {
                // energy orb growing in the caster's hand, pulsing, sparks orbiting
                let c = world(*p); let age = (f - r.0) as f32 / fps;
                let g = sm(0.0, 0.9, age) * (1.0 + 0.12 * (t * 17.0).sin());
                im.line(c, c, 34.0 * g, 34.0 * g, *col, 0.85, 38.0);
                im.line(c, c, 15.0 * g, 15.0 * g, [1.0, 1.0, 1.0], 0.95, 10.0);
                for i in 0..10u32 { let q = t * 6.0 + i as f32 * 0.628; let rr = 62.0 * g;
                    im.line((c.0 + q.cos() * rr, c.1 + q.sin() * rr * 0.8), (c.0 + (q + 0.5).cos() * rr, c.1 + (q + 0.5).sin() * rr * 0.8), 3.0, 0.0, *col, 0.8, 6.0); }
            }
            Fx::Slash { f: at, a, b, col } if f >= *at => {
                let fade = 1.0 - sm(0.3, 0.9, (f - at) as f32 / fps);
                if fade > 0.0 { let (a, b) = (world(*a), world(*b));
                    im.line(a, b, 2.0, 26.0 * fade, *col, 0.9 * fade, 40.0 * fade);
                    im.line(a, b, 2.0, 9.0 * fade, [1.0, 1.0, 1.0], fade, 5.0); }
            }
            Fx::Do { r, model, name, native, face, scale, what, a, b } if live(r) => {
                let u = (f - r.0) as f32 / (r.1 - r.0).max(1) as f32;
                // ease out of the start and into the stop
                let u = u * 0.6 + sm(0.0, 1.0, u) * 0.4;
                // the same movement should not run in step for every model
                let off = name.bytes().fold(0u32, |s, c| s.wrapping_mul(31).wrapping_add(c as u32)) % 97;
                let t_local = (f - r.0) as f32 / fps + if what == "bow" { 0.0 } else { off as f32 * 0.02 };
                // a travelling move advances the clip by distance, so the planted foot stays put
                let d = travelled(*a, *b, u, *scale, w as f32, ht as f32);
                // one move, or a chain of them (`walk:48+wave:24`); a single move is one
                // segment with no crossfade, so today's films draw exactly as they did
                let span = (r.1 - r.0).max(1) as usize;
                let chain = Chain::parse(what, span).unwrap_or_else(|| Chain {
                    segs: vec![Segment { name: what.clone(), frames: span }], total: span, blend: 8,
                });
                let mut beat = chain.at((f - r.0) as usize);
                // the same movement should not run in step for every model: keep the per-model
                // offset the clock path carried, now applied to the beat's own time
                beat.t += if what == "bow" { 0.0 } else { off as f32 * 0.02 };
                if let Some((pi, pt, wgt)) = beat.prev {
                    beat.prev = Some((pi, pt + if what == "bow" { 0.0 } else { off as f32 * 0.02 }, wgt));
                }
                let (j, lift, turn, mut eyes, mouth) = movement_chain(&chain, &beat, &model.body, d, model.reach[3]);
                if (f + off as usize) % 70 < 3 { eyes = "eye_closed"; }
                let tall = scale * ht as f32;
                let p = ((a.0 + (b.0 - a.0) * u) * w as f32 - dx, (a.1 + (b.1 - a.1) * u) * ht as f32 - dy - lift * tall);
                let turn = if turn.abs() < 0.12 { 0.12f32.copysign(turn) } else { turn };
                let free = model.reach;
                // how much of the model's own loop is showing, faded with the chain
                let is_own = |i: usize| if chain.segs[i].name == "own" { 1.0f32 } else { 0.0 };
                let weight = match beat.prev { Some((pi, _, wg)) => is_own(pi) * (1.0 - wg) + is_own(beat.seg) * wg, None => is_own(beat.seg) };
                if weight > 0.0 {
                    let find = |n: &str, d: (f32, f32)| model.pivots.get(n).copied().unwrap_or(d);
                    let phase = off as f32 / 97.0 * std::f32::consts::TAU;
                    let a = f as f32 / fps / model.own.period * std::f32::consts::TAU + phase;
                    let cx = find("hips", (model.w / 2.0, 0.0)).0;
                    let far = (-1e6, -1e6);
                    WARP.set(Some(Warp { own: model.own, weight, a, cx, h: model.h, feet: model.feet,
                        neck: find("head", (cx, model.h * 0.18)), hands: [find("hand_left", far), find("hand_right", far)] }));
                }
                // the side view takes over while walking or running, if the model has one
                let now = &chain.segs[match beat.prev { Some((pi, _, wg)) if wg < 0.5 => pi, _ => beat.seg }].name;
                match &model.side {
                    Some(sd) if now == "walk" || now == "run" => {
                        // face the way it travels; standing on the spot keeps the line's facing
                        let way = if (b.0 - a.0).abs() > 1e-4 { (b.0 - a.0).signum() } else { *face };
                        draw_side(&mut im.px, w, ht, sd, now == "run", way, p, tall, d, t_local);
                    }
                    _ => actor_with(&mut im.px, w, ht, model, free, *native, *face * turn, p, tall, j, eyes, mouth, t_local),
                }
                WARP.set(None);
            }
            Fx::Actor { r, model, native, face, scale, keys } if live(r) => {
                let i = keys.iter().rposition(|k| k.0 <= f).unwrap_or(0);
                let (k0, k1) = (&keys[i], &keys[(i + 1).min(keys.len() - 1)]);
                let u = if k1.0 > k0.0 { sm(k0.0 as f32, k1.0 as f32, f as f32) } else { 0.0 };
                let mut j = [0.0f32; 11];
                // natural motion: arm overshoot, forearm/head lag, micro-sway, hand arc
                let ph = keys[0].2.0 * 17.0; let vel = (u * 3.1416).sin();
                let u_arm = (u + vel * 0.07).clamp(0.0, 1.08); let u_lag = (u - vel * 0.10).clamp(0.0, 1.0);
                for n in 0..11 { let uu = match n { 1 | 3 | 5 => u_lag, 2 | 4 | 10 => u_arm, _ => u }; j[n] = DOLL[k0.1].1[n] + (DOLL[k1.1].1[n] - DOLL[k0.1].1[n]) * uu; }
                j[5] += vel * 22.0; j[3] += vel * 12.0;
                j[0] += (t * 2.1 + ph).sin() * 1.4; j[1] += (t * 2.1 + ph - 0.6).sin() * 1.8;
                j[2] += (t * 2.7 + ph).sin() * 2.0; j[4] += (t * 2.7 + ph + 3.14).sin() * 2.0;
                let name = DOLL[if u < 0.5 { k0.1 } else { k1.1 }].0;
                if name == "run" { let s = (t * 15.0).sin(); j[6] = -26.0 * s; j[8] = 26.0 * s; j[7] = 10.0 + 40.0 * (t * 15.0).cos().max(0.0); j[9] = 10.0 + 40.0 * (-(t * 15.0).cos()).max(0.0); }
                let (mut eyes, mouth) = match name { "charge" | "thrust" | "ready" | "run" => ("eye_angry", "mouth_grit"), "cut" => ("eye_angry", "mouth_shout"), "hurt" | "kneel" => ("eye_closed", "mouth_grit"), _ => ("eye_open", "mouth_neutral") };
                if f % 70 < 3 { eyes = "eye_closed"; }
                let travel = (k1.2.0 - k0.2.0).abs();
                let arc = if travel > 0.05 { vel * travel * ht as f32 * 0.10 } else { 0.0 };
                let bob = if name == "run" { (t * 15.0).sin().abs() * ht as f32 * 0.012 } else { (t * 4.2 + ph).sin() * ht as f32 * 0.002 };
                let p = ((k0.2 .0 + (k1.2 .0 - k0.2 .0) * u) * w as f32 - dx, (k0.2 .1 + (k1.2 .1 - k0.2 .1) * u) * ht as f32 - dy - arc - bob);
                actor(&mut im.px, w, ht, model, *native, *face, p, scale * ht as f32, j, eyes, mouth, t);
            }
            Fx::Fighter { r, col, d, scale, long, keys } if live(r) => {
                let i = keys.iter().rposition(|k| k.0 <= f).unwrap_or(0);
                let (k0, k1) = (&keys[i], &keys[(i + 1).min(keys.len() - 1)]);
                let u = if k1.0 > k0.0 { sm(k0.0 as f32, k1.0 as f32, f as f32) } else { 0.0 };
                let pose = |k: Option<usize>| match k { Some(n) => POSES[n].1, None => mix(RUN_A, RUN_B, 0.5 + 0.5 * (t * 26.0).sin()) };
                let q = breathe(mix(pose(k0.1), pose(k1.1), u), t + keys[0].2 .0 * 7.0, 5.0);
                let at = (k0.2 .0 + (k1.2 .0 - k0.2 .0) * u, k0.2 .1 + (k1.2 .1 - k0.2 .1) * u);
                // feet (y 928 in pose space) stand on the given point
                let eff = unit * scale * 1.0;
                im.u = eff; im.sx = at.0 * w as f32 / eff; im.sy = at.1 * ht as f32 / eff - 928.0;
                fighter(&mut im, 0.0, *d, *col, *long, t, q);
                im.u = unit; im.sx = 0.0; im.sy = 0.0;
            }
            _ => {}
        }
    }
    for (a, b, col) in blades {
        let (a, b) = ((a.0 / unit, a.1 / unit), (b.0 / unit, b.1 / unit));
        im.line(a, b, 6.0, 1.0, *col, 0.75, 12.0);
        im.line(a, b, 3.5, 0.5, [0.93, 0.97, 1.0], 1.0, 0.0);
    }
    let flash = flash.clamp(0.0, 1.0);
    for (i, p) in im.px.iter().enumerate() { for j in 0..3 {
        let mut c = p[j];
        if c > 0.75 { c = 0.75 + 0.25 * (1.0 - (-(c - 0.75) * 2.0).exp()); }
        c += (1.0 - c) * flash;
        rgb[i * 3 + j] = (c.clamp(0.0, 1.0) * 255.0) as u8;
    } }
}

// ------------------------------------------------------------------ moving the drawn `char` figures

/// Degrees. Positive swings the limb toward the facing side; "back"/"front" are relative to it.
#[derive(Clone, Copy, Default)]
pub struct Act { pub elbow: [f32; 2], pub knee: [f32; 2], pub arm: [f32; 2], pub leg: [f32; 2], pub lean: f32, pub face: f32, pub sword: Option<[f32; 3]> }

// name, back arm, front arm, back leg, front leg, lean, back elbow, front elbow, back knee, front knee
const ACTS: [(&str, [f32; 9]); 10] = [
    ("guard", [-10., 16., -6., 6., 0., 20., 45., 6., 6.]), ("charge", [-45., 45., -20., 20., 0., 65., 65., 30., 30.]), ("thrust", [62., 95., -20., 22., 7., 22., 8., 12., 38.]),
    ("ready", [-40., 28., -26., 30., 12., 55., 85., 22., 52.]), ("run", [-55., 50., -24., 26., 15., 75., 85., 60., 35.]), ("cut", [-70., 122., -30., 36., 15., 18., 6., 8., 48.]),
    ("down", [-6., 26., -5., 5., 0., 12., 14., 4., 4.]), ("hurt", [-105., 100., -6., 22., -15., 40., 55., 18., 34.]), ("kneel", [8., 25., -18., 34., 18., 35., 55., 48., 62.]), ("raise", [-20., 160., -10., 10., -3., 40., 25., 8., 8.]),
];

thread_local! { static ACT: std::cell::Cell<Option<Act>> = std::cell::Cell::new(None); }
pub fn set_act(a: Option<Act>) { ACT.with(|c| c.set(a)); }
pub fn act() -> Option<Act> { ACT.with(|c| c.get()) }

thread_local! { static LIMB: std::cell::Cell<Option<(f32, bool)>> = std::cell::Cell::new(None); }
/// The limb being drawn (`side` is -1 or 1 on the drawing), so the pen can bend what it draws.
pub fn begin(side: f32, arm: bool) { LIMB.with(|c| c.set(Some((side, arm)))); }
pub fn end() { LIMB.with(|c| c.set(None)); }

/// One point of a limb: bent at the elbow or knee, then swung from the shoulder or hip.
fn joint(a: &Act, side: f32, arm: bool, hoodie: bool, x: f32, y: f32) -> (f32, f32) {
    use crate::canvas::Mat;
    let i = if side * a.face > 0.0 { 1 } else { 0 };
    // a limb hanging down turns toward +x for a negative canvas angle
    let turn = |jx: f32, jy: f32, deg: f32| Mat::translate(jx, jy).mul(Mat::rotate(-(deg * a.face).to_radians())).mul(Mat::translate(-jx, -jy));
    let (root, mid, swing, bend) = if arm { ((side * 0.70, 1.62), (side * if hoodie { 0.80 } else { 0.92 }, 2.90), a.arm[i], a.elbow[i]) }
        else { ((side * 0.255, 3.70), (side * 0.255, if hoodie { 5.30 } else { 5.42 }), a.leg[i], -a.knee[i]) };
    let w = sm(mid.1 - 0.22, mid.1 + 0.22, y);
    let (x, y) = turn(mid.0, mid.1, bend * w).apply(x, y);
    turn(root.0, root.1, swing).apply(x, y)
}
pub fn warp(p: &crate::canvas::Path, hoodie: bool) -> Option<crate::canvas::Path> {
    let (a, (side, arm)) = (act()?, LIMB.with(|c| c.get())?);
    Some(p.warped(0.08, |x, y| joint(&a, side, arm, hoodie, x, y)))
}
/// Whole-body lean about the feet.
pub fn lean() -> crate::canvas::Mat {
    use crate::canvas::Mat;
    let Some(a) = act() else { return Mat::IDENTITY };
    Mat::translate(0.0, 7.2).mul(Mat::rotate((a.lean * a.face).to_radians())).mul(Mat::translate(0.0, -7.2))
}

/// `issen move` for this character at frame `f`: where the feet are (fraction of width) and the joints.
pub fn move_at(list: &[Fx], name: &str, f: usize, fps: f32) -> Option<(f32, Act)> {
    let (face, sword, keys) = list.iter().rev().find_map(|e| match e {
        Fx::Move { who, face, sword, keys } if who == name && f >= keys[0].0 => Some((*face, *sword, keys)),
        _ => None,
    })?;
    let i = keys.iter().rposition(|k| k.0 <= f).unwrap_or(0);
    let (k0, k1) = (&keys[i], &keys[(i + 1).min(keys.len() - 1)]);
    let u = if k1.0 > k0.0 { sm(k0.0 as f32, k1.0 as f32, f as f32) } else { 0.0 };
    let t = f as f32 / fps;
    let joints = |n: usize| {
        let mut j = ACTS[n].1;
        if ACTS[n].0 == "run" { let s = (t * 15.0).sin(); j[0] += 25.0 * s; j[1] -= 25.0 * s; j[2] = -24.0 * s; j[3] = 26.0 * s; j[7] = 20.0 + 70.0 * (t * 15.0).cos().max(0.0); j[8] = 20.0 + 70.0 * (-(t * 15.0).cos()).max(0.0); }
        j
    };
    let (a, b) = (joints(k0.1), joints(k1.1));
    let mut j = [0.0f32; 9]; for n in 0..9 { j[n] = a[n] + (b[n] - a[n]) * u; }
    // breathing
    let br = (t * 4.0).sin() * 2.5; j[0] -= br; j[1] += br; j[4] += br * 0.2;
    Some((k0.2 + (k1.2 - k0.2) * u, Act { elbow: [j[5], j[6]], knee: [j[7], j[8]], arm: [j[0], j[1]], leg: [j[2], j[3]], lean: j[4], face, sword }))
}

/// A sword in screen pixels: hand, tip, colour. Drawn after the film's look so ink cannot blacken it.
pub type Blade = ((f32, f32), (f32, f32), C);

/// The front hand's blade in head units, for the act now set.
pub fn blade(hoodie: bool) -> Option<Blade> {
    let a = act()?;
    let col = a.sword?;
    let side = a.face;
    let (hx, hy) = (side * if hoodie { 0.90 } else { 1.02 }, 4.10);
    let at = |x: f32, y: f32| { let p = joint(&a, side, true, hoodie, x, y); lean().apply(p.0, p.1) };
    Some((at(hx, hy), at(hx + side * 1.35, hy + 2.0), col))
}

/// `bg issen_arena`: a full-frame night ruin with a floor, drawn in screen pixels behind the cast.
pub fn arena(c: &mut crate::canvas::Canvas, w: usize, h: usize) {
    use crate::canvas::{Paint, Path};
    let (w, h) = (w as f32, h as f32);
    let ground = h * 0.74;
    c.fill(&Path::rect(0.0, 0.0, w, h), &Paint::linear((0.0, 0.0), (0.0, ground), vec![[0.02, 0.025, 0.08, 1.0], [0.07, 0.07, 0.18, 1.0], [0.20, 0.13, 0.28, 1.0]]));
    for i in 0..140u32 { c.fill(&Path::circle(self::h(i * 3) * w, self::h(i * 3 + 1) * ground * 0.8, 1.0 + self::h(i * 3 + 2) * 1.5), &Paint::solid([0.85, 0.9, 1.0, 0.6])); }
    let n = (w / 160.0) as u32 + 2;
    for i in 0..n {
        let x = i as f32 * 160.0 + self::h(i + 7) * 70.0;
        let tall = if (x - w / 2.0).abs() < w * 0.18 { 0.14 } else { 0.30 + self::h(i + 70) * 0.35 };
        let (bw, top) = (36.0 + self::h(i + 9) * 40.0, ground - h * tall);
        c.fill(&Path::rect(x, top, bw, ground - top), &Paint::solid([0.045, 0.045, 0.11, 1.0]));
        c.fill(&Path::rect(x - 12.0, top + 30.0, bw + 24.0, 16.0), &Paint::solid([0.045, 0.045, 0.11, 1.0]));
    }
    c.fill(&Path::rect(0.0, ground, w, h - ground), &Paint::linear((0.0, ground), (0.0, h), vec![[0.13, 0.13, 0.25, 1.0], [0.04, 0.04, 0.09, 1.0]]));
    c.fill(&Path::rect(0.0, ground, w, 4.0), &Paint::solid([0.35, 0.38, 0.65, 1.0]));
    for i in 1..6 { c.fill(&Path::rect(0.0, ground + (i as f32).powf(1.7) * h * 0.011, w, 2.0), &Paint::solid([0.3, 0.32, 0.55, 0.5])); }
}

// ------------------------------------------------------------------ neon-model/1 puppets: `issen actor`

struct Spr { px: Vec<[u8; 4]>, w: usize, h: usize, off: (usize, usize), bbox: (usize, usize, usize, usize) }
struct Part { name: String, z: i32, pivot: (f32, f32), img: Spr }
pub struct Model { w: f32, h: f32, parts: Vec<Part>, faces: std::collections::HashMap<String, Spr>, feet: f32, motion: [f32; 4], reach: [f32; 4], pub body: String, skin: Option<Skin>, side: Option<Side>, own: Own, pivots: std::collections::HashMap<String, (f32, f32)> }

/// One continuous picture of the body, bent by its joints: a mesh whose points follow
/// the nearest bones, so nothing can come apart when a limb turns.
/// Arms are their own layers, so a raised arm does not drag the chest with it.
struct Skin { layers: Vec<Layer>, whole: bool }
struct Layer { wave: Option<(f32, f32)>, img: Spr, pts: Vec<(f32, f32)>, weight: Vec<[f32; 10]>, tris: Vec<[u32; 3]> }
type Bone = (usize, (f32, f32), (f32, f32), f32);

fn seg_dist(p: (f32, f32), a: (f32, f32), c: (f32, f32)) -> f32 {
    let (dx, dy) = (c.0 - a.0, c.1 - a.1);
    let u = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy).max(1.0)).clamp(0.0, 1.0);
    ((p.0 - a.0 - dx * u).powi(2) + (p.1 - a.1 - dy * u).powi(2)).sqrt()
}

fn shrink(m: &[bool], w: usize, h: usize, r: usize) -> Vec<bool> {
    let inv: Vec<bool> = m.iter().map(|v| !v).collect();
    grow(&inv, w, h, r).iter().map(|v| !v).collect()
}

/// A square dilation, one axis at a time.
fn grow(m: &[bool], w: usize, h: usize, r: usize) -> Vec<bool> {
    let mut a = vec![false; w * h];
    for y in 0..h { for x in 0..w { if m[y * w + x] { for k in x.saturating_sub(r)..(x + r + 1).min(w) { a[y * w + k] = true; } } } }
    let mut b = vec![false; w * h];
    for y in 0..h { for x in 0..w { if a[y * w + x] { for k in y.saturating_sub(r)..(y + r + 1).min(h) { b[k * w + x] = true; } } } }
    b
}

/// bones: 0 torso, 1 head, 2/3 upper arms (left, right), 4/5 forearms, 6/7 thighs, 8/9 shins
fn build_skin(dir: &std::path::Path, v: &serde_json::Value, w: f32, h: f32, body: &str, wear: &[Wear]) -> Option<Skin> {
    let mut img = spr(&dir.join("body.png")).ok()?;
    let piv = |n: &str| -> Option<(f32, f32)> {
        v["parts"].as_array()?.iter().find(|p| p["name"] == n).map(|p| (p["pivot"][0].as_f64().unwrap_or(0.5) as f32 * w, p["pivot"][1].as_f64().unwrap_or(0.5) as f32 * h))
    };
    let neck = piv("head").unwrap_or((w / 2.0, h * 0.18));
    let hips = piv("hips").unwrap_or((w / 2.0, h * 0.52));
    let shoulders = match (piv("upper_arm_left"), piv("upper_arm_right")) { (Some(a), Some(b)) => (b.0 - a.0).abs(), _ => w * 0.4 };
    // (bone, from, to, thickness)
    let mut bones: Vec<(usize, (f32, f32), (f32, f32), f32)> = vec![(0, neck, hips, (shoulders * 0.45).max(h * 0.05))];
    if body != "twins" { bones.push((1, neck, (neck.0, neck.1 - h * 0.11), h * 0.055)); }
    let limbs = !matches!(body, "twins" | "seated" | "crawl" | "support");
    // a redrawn model carries its trunk and arms as separate pictures: nothing has to be cut
    // Default: the picture moves as one piece, so nothing is ever cut out of it and no hole can
    // open. "rig": "layers" in model.json asks for the separate trunk and arm pictures instead.
    let layered = v["rig"] == "layers" && v["layered"] == true;
    if limbs || layered {
        for (i, side) in ["left", "right"].iter().enumerate() {
            if let (Some(s), Some(e), Some(wr)) = (piv(&format!("upper_arm_{side}")), piv(&format!("forearm_{side}")), piv(&format!("hand_{side}"))) {
                // in one piece a wider pull spreads the bend over the sleeve and coat beside it
                let thick = h * if layered { 0.022 } else { 0.042 };
                bones.push((2 + i, s, e, thick));
                bones.push((4 + i, e, (wr.0 + (wr.0 - e.0) * 0.5, wr.1 + (wr.1 - e.1) * 0.5), thick));
            }
            if limbs && body != "robe" {
                if let (Some(hp), Some(k), Some(a)) = (piv(&format!("thigh_{side}")), piv(&format!("shin_{side}")), piv(&format!("foot_{side}"))) {
                    bones.push((6 + i, hp, k, h * 0.032));
                    bones.push((8 + i, k, (a.0, a.1 + h * 0.05), h * 0.030));
                }
            }
        }
    }
    let ready: Vec<Spr> = if layered && wear.is_empty() { ["trunk", "arm_left", "arm_right"].iter().filter_map(|n| spr(&dir.join(format!("{n}.png"))).ok()).collect() } else { Vec::new() };
    let skirt = wear.iter().any(|g| matches!(g.kind, "dress" | "robe"));
    if !wear.is_empty() {
        if skirt { img = widen(img, (shoulders * 0.4) as usize); }
        dress(&mut img, v, w, h, body, None, wear);
    }
    // cut each arm out of the picture: pixels near its bones and outside the middle of the trunk
    let core = shoulders * 0.34;
    let mut trunk = Spr { px: img.px.clone(), w: img.w, h: img.h, off: img.off, bbox: img.bbox };
    let mut erased = vec![false; img.px.len()];
    let mut arms = Vec::new();
    // "arms": "joined" — the drawing's arms lie against the body, so cutting them out would tear it;
    // they stay one piece with the trunk and only sway.
    let joined = v["rig"] != "layers";
    let mut ready = ready.into_iter();
    let separate = ready.len() == 3;
    if separate {
        trunk = ready.next().unwrap();
        for (side, arm) in [2usize, 3].into_iter().zip(ready) {
            arms.push((arm, bones.iter().filter(|b| b.0 == side || b.0 == side + 2).cloned().collect::<Vec<Bone>>()));
        }
        erased = vec![false; trunk.px.len()];
    }
    for side in if joined || separate { &[][..] } else { &[2usize, 3][..] }.iter().copied() {
        let own: Vec<Bone> = bones.iter().filter(|b| b.0 == side || b.0 == side + 2).cloned().collect();
        if own.is_empty() { continue; }
        let mut arm = Spr { px: vec![[0; 4]; img.px.len()], w: img.w, h: img.h, off: img.off, bbox: img.bbox };
        let top = own.iter().map(|b| b.1 .1).fold(f32::MAX, f32::min);
        let radius = arm_radius(&img, own[own.len() - 1].1, own[own.len() - 1].2, h) * if v["arms"] == "free" { 1.3 } else { 1.0 };
        for y in 0..img.h { for x in 0..img.w {
            let p = (x as f32 + img.off.0 as f32, y as f32 + img.off.1 as f32);
            let near = own.iter().any(|b| seg_dist(p, b.1, b.2) < radius);
            // single-copy: arm-owned pixels subtracted from trunk everywhere, no core exemption (ghost hands)
            let fb = own[own.len() - 1];
            let wrist = (fb.1.0 + (fb.2.0 - fb.1.0) * 0.67, fb.1.1 + (fb.2.1 - fb.1.1) * 0.67);
            let near_hand = ((p.0 - wrist.0).powi(2) + (p.1 - wrist.1).powi(2)).sqrt() < h * 0.038;
            let _ = core;
            // everything on the far side of the arm from the body belongs to the arm: thick arms
            // are wider than the capsule and would otherwise leave their outline behind
            let out = (own[0].1 .0 - neck.0).signum();
            let outer = v["arms"] == "free" && own.iter().any(|b| seg_dist(p, b.1, b.2) < radius * 2.4 && (p.0 - (b.1 .0 + b.2 .0) * 0.5) * out > 0.0)
                && p.1 > top + h * 0.03;
            if (near || near_hand || outer) && p.1 > top - h * 0.012 {
                arm.px[y * img.w + x] = img.px[y * img.w + x];
                // a round cap stays on the trunk so the shoulder never opens when the arm lifts
                let cap = own.iter().any(|b| b.0 == side && ((p.0 - b.1 .0).powi(2) + (p.1 - b.1 .1).powi(2)).sqrt() < h * 0.048);
                if !cap { if trunk.px[y * img.w + x][3] > 4 { erased[y * img.w + x] = true; } trunk.px[y * img.w + x] = [0; 4]; }
            }
        } }
        arms.push((arm, own));
    }
    // Thin strips and crumbs of an arm's outline that the cut missed would hang in the air
    // when the arm lifts: whatever is left thin (or cut off) beside a hole goes with that arm.
    if !arms.is_empty() && !separate {
        let (tw, th) = (trunk.w, trunk.h);
        let solid: Vec<bool> = trunk.px.iter().map(|p| p[3] > 4).collect();
        let r = ((h * 0.008) as usize).max(2);
        let opened = grow(&shrink(&solid, tw, th, r), tw, th, r + 1);
        let near_hole = grow(&erased, tw, th, ((h * 0.022) as usize).max(4));
        let mut label = vec![0u32; tw * th];
        let (mut best, mut best_n, mut id) = (0u32, 0usize, 0u32);
        for start in 0..tw * th {
            if !solid[start] || label[start] != 0 { continue; }
            id += 1;
            let mut stack = vec![start];
            label[start] = id;
            let mut n = 0;
            while let Some(i) = stack.pop() {
                n += 1;
                let (x, y) = (i % tw, i / tw);
                for j in [(x > 0).then(|| i - 1), (x + 1 < tw).then(|| i + 1), (y > 0).then(|| i - tw), (y + 1 < th).then(|| i + tw)].into_iter().flatten() {
                    if solid[j] && label[j] == 0 { label[j] = id; stack.push(j); }
                }
            }
            if n > best_n { best = id; best_n = n; }
        }
        for i in 0..tw * th {
            if !solid[i] { continue; }
            let y = (i / tw) as f32 + trunk.off.1 as f32;
            if y < neck.1 || y > hips.1 + h * 0.2 { continue; }
            if !(label[i] != best || (near_hole[i] && !opened[i])) { continue; }
            let x = (i % tw) as f32 + trunk.off.0 as f32;
            let side = if x < neck.0 { 2 } else { 3 };
            if let Some(a) = arms.iter_mut().find(|a| a.1[0].0 == side) {
                a.0.px[i] = trunk.px[i];
                trunk.px[i] = [0; 4];
                erased[i] = true;
            }
        }
    }
    // Fill the hole each cut-out arm leaves in the trunk with the nearest surviving
    // trunk colour, so lifting an arm never opens a transparent wedge in the body.
    // (Breadth-first from every surviving pixel into the erased set.)
    {
        use std::collections::VecDeque;
        let (tw, th) = (trunk.w, trunk.h);
        let mut q: VecDeque<usize> = VecDeque::new();
        let mut seen = vec![false; tw * th];
        for i in 0..tw * th { if erased[i] { seen[i] = true; } else if trunk.px[i][3] > 4 { q.push_back(i); seen[i] = true; } }
        // seed only from surviving pixels that touch an erased one, to keep the queue small
        let mut frontier: VecDeque<usize> = VecDeque::new();
        while let Some(i) = q.pop_front() {
            let (x, y) = (i % tw, i / tw);
            let touches = (x > 0 && erased[i - 1]) || (x + 1 < tw && erased[i + 1]) || (y > 0 && erased[i - tw]) || (y + 1 < th && erased[i + tw]);
            if touches { frontier.push_back(i); }
        }
        let mut filled = vec![false; tw * th];
        while let Some(i) = frontier.pop_front() {
            let (x, y) = (i % tw, i / tw);
            for j in [x.checked_sub(1).map(|_| i - 1), if x + 1 < tw { Some(i + 1) } else { None },
                      y.checked_sub(1).map(|_| i - tw), if y + 1 < th { Some(i + tw) } else { None }].into_iter().flatten() {
                let x = (j % tw) as f32 + trunk.off.0 as f32;
                if erased[j] && !filled[j] && (x - neck.0).abs() < shoulders * 0.42 { trunk.px[j] = trunk.px[i]; filled[j] = true; frontier.push_back(j); }
            }
        }
    }
    let rest: Vec<Bone> = bones.iter().filter(|b| joined || !(2..6).contains(&b.0)).cloned().collect();
    let mut layers = vec![mesh(trunk, &rest)];
    for (arm, own) in arms { layers.push(mesh(arm, &own)); }
    // below the hips the legs own the picture: a leaning trunk must not drag the feet sideways
    if limbs && body != "robe" && !skirt {
        let top = &mut layers[0];
        for (p, wt) in top.pts.iter().zip(top.weight.iter_mut()) {
            let u = sm(hips.1, hips.1 + h * 0.12, p.1);
            let legs: f32 = wt[6..10].iter().sum();
            if u <= 0.0 || legs <= 0.0 { continue; }
            let moved = wt[0] * u;
            wt[0] -= moved;
            for b in 6..10 { wt[b] += moved * wt[b] / legs; }
        }
    }
    // a skirt hangs from the hips more than it follows each leg
    if skirt {
        let top = &mut layers[0];
        for (p, wt) in top.pts.iter().zip(top.weight.iter_mut()) {
            if p.1 > hips.1 && p.1 < h * 0.88 {
                for b in 6..10 { let moved = wt[b] * 0.55; wt[b] -= moved; wt[0] += moved; }
            }
        }
    }
    if let Some(c) = wear.iter().find(|g| g.kind == "coat").map(|g| g.col) {
        if !matches!(body, "seated" | "crawl" | "support" | "twins") {
            if let Some(tail) = coat_tails(v, w, h, c) {
                let (top, long) = (tail.off.1 as f32, tail.h as f32);
                let mut layer = mesh(tail, &[(0, neck, hips, h * 0.06)]);
                layer.wave = Some((top, long));
                layers.insert(0, layer);
            }
        }
    }
    Some(Skin { layers, whole: joined })
}

/// Half the thickness of the forearm, measured across the picture; a fixed guess when it
/// merges with the body and cannot be measured.
fn arm_radius(img: &Spr, a: (f32, f32), c: (f32, f32), h: f32) -> f32 {
    let mid = ((a.0 + c.0) / 2.0, (a.1 + c.1) / 2.0);
    let len = ((c.0 - a.0).powi(2) + (c.1 - a.1).powi(2)).sqrt().max(1.0);
    let n = (-(c.1 - a.1) / len, (c.0 - a.0) / len);
    let solid = |d: f32| { let (x, y) = (mid.0 + n.0 * d - img.off.0 as f32, mid.1 + n.1 * d - img.off.1 as f32);
        x >= 0.0 && y >= 0.0 && (x as usize) < img.w && (y as usize) < img.h && img.px[y as usize * img.w + x as usize][3] > 60 };
    let reach = |sign: f32| (0..(h * 0.1) as usize).take_while(|&d| solid(sign * d as f32)).count() as f32;
    let (up, down) = (reach(1.0), reach(-1.0));
    // the joint may sit off the middle of the arm, so cover the farther edge
    if (up + down) / 2.0 < h * 0.045 { (up.max(down) + 3.0).clamp(h * 0.022, h * 0.055) } else { h * 0.030 }
}

fn mesh(img: Spr, bones: &[Bone]) -> Layer {
    let joined_to_trunk = bones.iter().any(|b| b.0 == 0);
    const STEP: f32 = 7.0;
    let (ox, oy) = (img.off.0 as f32, img.off.1 as f32);
    let (nx, ny) = ((img.w as f32 / STEP).ceil() as usize, (img.h as f32 / STEP).ceil() as usize);
    let (mut pts, mut weight, mut tris) = (Vec::new(), Vec::new(), Vec::new());
    for j in 0..=ny { for i in 0..=nx {
        let p = (ox + (i as f32 * STEP).min(img.w as f32 - 1.0), oy + (j as f32 * STEP).min(img.h as f32 - 1.0));
        let mut wt = [0.0f32; 10];
        for &(b, a, c, r) in bones {
            let (dx, dy) = (c.0 - a.0, c.1 - a.1);
            let u = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy).max(1.0)).clamp(0.0, 1.0);
            let d = ((p.0 - a.0 - dx * u).powi(2) + (p.1 - a.1 - dy * u).powi(2)).sqrt() / r;
            wt[b] += 1.0 / (d.powi(6) + 0.02);
        if joined_to_trunk { wt[0] += 0.35; } // cloth anchor; a loose arm must not be tied to the trunk
        }
        let sum: f32 = wt.iter().sum();
        for x in wt.iter_mut() { *x /= sum.max(1e-9); }
        pts.push(p); weight.push(wt);
    } }
    for j in 0..ny { for i in 0..nx {
        let a = (j * (nx + 1) + i) as u32; let b = a + 1; let c = a + nx as u32 + 1; let d = c + 1;
        // skip squares with nothing painted in them
        let (x0, y0) = (i * STEP as usize, j * STEP as usize);
        let solid = (y0..(y0 + 8).min(img.h)).any(|y| (x0..(x0 + 8).min(img.w)).any(|x| img.px[y * img.w + x][3] > 4));
        if solid { tris.push([a, b, c]); tris.push([b, d, c]); }
    } }
    Layer { wave: None, img, pts, weight, tris }
}

fn draw_skin(px: &mut [[f32; 3]], w: usize, ht: usize, skin: &Skin, bone: &[crate::canvas::Mat; 10], t: f32) {
    for s in &skin.layers { draw_layer(px, w, ht, s, bone, t); }
}

fn draw_layer(px: &mut [[f32; 3]], w: usize, ht: usize, s: &Layer, bone: &[crate::canvas::Mat; 10], t: f32) {
    let moved: Vec<(f32, f32)> = s.pts.iter().zip(&s.weight).map(|(p0, wt)| {
        // loose cloth: the further below its seam, the more it swings
        let mut p = *p0;
        if let Some((top, long)) = s.wave {
            let u = ((p.1 - top) / long.max(1.0)).clamp(0.0, 1.0);
            p.0 += u * u * long * 0.09 * (t * 5.0 - u * 3.0 + p.0 * 0.01).sin();
        }
        if let Some(m) = WARP.get() { p = m.at(p); }
        let p = &p;
        let mut q = (0.0, 0.0);
        for b in 0..10 { if wt[b] > 0.001 { let r = bone[b].apply(p.0, p.1); q.0 += r.0 * wt[b]; q.1 += r.1 * wt[b]; } }
        let total: f32 = wt.iter().filter(|&&x| x > 0.001).sum();
        if total < 0.5 { return bone[0].apply(p.0, p.1); }
        (q.0 / total, q.1 / total)
    }).collect();
    let x0 = moved.iter().map(|p| p.0).fold(f32::MAX, f32::min).max(0.0) as usize;
    let y0 = moved.iter().map(|p| p.1).fold(f32::MAX, f32::min).max(0.0) as usize;
    let x1 = (moved.iter().map(|p| p.0).fold(0.0, f32::max) as usize + 2).min(w);
    let y1 = (moved.iter().map(|p| p.1).fold(0.0, f32::max) as usize + 2).min(ht);
    if x1 <= x0 || y1 <= y0 { return; }
    let (lw, lh) = (x1 - x0, y1 - y0);
    let mut layer = vec![[0.0f32; 4]; lw * lh];
    let (im, ox, oy) = (&s.img, s.img.off.0 as f32, s.img.off.1 as f32);
    for t in &s.tris {
        let v = [moved[t[0] as usize], moved[t[1] as usize], moved[t[2] as usize]];
        let uv = [s.pts[t[0] as usize], s.pts[t[1] as usize], s.pts[t[2] as usize]];
        let det = (v[1].1 - v[2].1) * (v[0].0 - v[2].0) + (v[2].0 - v[1].0) * (v[0].1 - v[2].1);
        if det.abs() < 1e-4 { continue; }
        let bx0 = v.iter().map(|p| p.0).fold(f32::MAX, f32::min).max(x0 as f32) as usize;
        let by0 = v.iter().map(|p| p.1).fold(f32::MAX, f32::min).max(y0 as f32) as usize;
        let bx1 = (v.iter().map(|p| p.0).fold(0.0, f32::max) as usize + 2).min(x1);
        let by1 = (v.iter().map(|p| p.1).fold(0.0, f32::max) as usize + 2).min(y1);
        for y in by0..by1 { for x in bx0..bx1 {
            let (qx, qy) = (x as f32 + 0.5, y as f32 + 0.5);
            let a = ((v[1].1 - v[2].1) * (qx - v[2].0) + (v[2].0 - v[1].0) * (qy - v[2].1)) / det;
            let b = ((v[2].1 - v[0].1) * (qx - v[2].0) + (v[0].0 - v[2].0) * (qy - v[2].1)) / det;
            let c = 1.0 - a - b;
            if a < -0.002 || b < -0.002 || c < -0.002 { continue; }
            let u = a * uv[0].0 + b * uv[1].0 + c * uv[2].0 - ox - 0.5;
            let vv = a * uv[0].1 + b * uv[1].1 + c * uv[2].1 - oy - 0.5;
            let u = u.clamp(0.0, (im.w - 2) as f32); let vv = vv.clamp(0.0, (im.h - 2) as f32);
            let (iu, iv) = (u as usize, vv as usize); let (fu, fv) = (u - iu as f32, vv - iv as f32);
            let at = |i: usize, j: usize, k: usize| im.px[j * im.w + i][k] as f32 / 255.0;
            let mix = |k: usize| (at(iu, iv, k) * (1.0 - fu) + at(iu + 1, iv, k) * fu) * (1.0 - fv) + (at(iu, iv + 1, k) * (1.0 - fu) + at(iu + 1, iv + 1, k) * fu) * fv;
            let al = mix(3);
            // an empty part of a square must not erase what another square painted
            if al <= 0.003 { continue; }
            layer[(y - y0) * lw + (x - x0)] = [mix(0), mix(1), mix(2), al];
        } }
    }
    for y in 0..lh { for x in 0..lw {
        let p = layer[y * lw + x];
        if p[3] <= 0.0 { continue; }
        let t = &mut px[(y + y0) * w + x + x0];
        for k in 0..3 { t[k] = p[k] + t[k] * (1.0 - p[3]); }
    } }
}

/// What each kind of body does: (speed, size of movement, bounce, side sway, forward stoop)
fn manner(body: &str) -> (f32, f32, f32, f32, f32) {
    match body {
        "heavy" => (0.75, 0.7, 0.7, 2.2, 0.0),
        "slim" => (1.05, 1.0, 1.0, 1.0, 0.0),
        "athletic" => (1.2, 1.2, 1.3, 0.8, 0.0),
        "child" => (1.5, 1.1, 1.8, 1.5, 0.0),
        "elder" => (0.55, 0.5, 0.4, 1.2, 7.0),
        "gentle" => (0.7, 0.6, 0.4, 1.6, -3.0),
        "robe" => (0.8, 0.7, 0.35, 1.0, 0.0),
        "dancer" => (1.1, 1.1, 1.6, 1.4, 0.0),
        "seated" => (0.9, 0.6, 0.0, 0.4, 0.0),
        "crawl" => (1.1, 0.5, 0.8, 1.0, 0.0),
        "twins" => (1.2, 0.8, 1.4, 1.2, 0.0),
        "support" => (0.5, 0.4, 0.3, 1.0, 3.0),
        _ => (1.1, 1.2, 1.2, 0.8, 0.0),
    }
}

pub const MOVES: [&str; 12] = ["idle", "walk", "run", "jump", "wave", "talk", "bow", "cheer", "sad", "attack", "dance", "own"];

// ----------------------------------------------------------- `own`: each model's designed loop
// A smooth displacement of the whole drawing: nothing is cut, and because neighbouring points
// move almost alike, nothing can tear.
#[derive(Clone, Copy)]
pub struct Own { period: f32, sway: f32, bounce: f32, breath: f32, nod: f32, arm: f32, flow: f32, lift: f32, mirror: bool }

impl Own {
    fn read(v: &serde_json::Value) -> Own {
        let o = &v["own"];
        let n = |k: &str, d: f32| o[k].as_f64().map(|x| x as f32).unwrap_or(d);
        Own { period: n("period", 3.2).max(0.3), sway: n("sway", 0.01), bounce: n("bounce", 0.008), breath: n("breath", 0.016),
              nod: n("nod", 2.5), arm: n("arm", 0.007), flow: n("flow", 0.006), lift: n("lift", 0.0), mirror: o["mirror"] == true }
    }
}

#[derive(Clone, Copy)]
struct Warp { own: Own, weight: f32, a: f32, cx: f32, h: f32, feet: f32, neck: (f32, f32), hands: [(f32, f32); 2] }

thread_local! { static WARP: std::cell::Cell<Option<Warp>> = const { std::cell::Cell::new(None) }; }

impl Warp {
    fn at(&self, p: (f32, f32)) -> (f32, f32) {
        let (o, a, h) = (self.own, self.a, self.h);
        let (mut x, mut y) = p;
        // head: turns about the neck, fading out just below it
        let head = 1.0 - sm(self.neck.1 - h * 0.02, self.neck.1 + h * 0.07, p.1);
        if head > 0.0 && !o.mirror {
            let r = (o.nod * (a - 0.7).sin() * head).to_radians();
            let (dx, dy) = (x - self.neck.0, y - self.neck.1);
            x = self.neck.0 + dx * r.cos() - dy * r.sin();
            y = self.neck.1 + dx * r.sin() + dy * r.cos();
        }
        // chest
        let chest = (-((p.1 - (self.feet - h * 0.68)) / (h * 0.11)).powi(2)).exp();
        x += (p.0 - self.cx) * o.breath * (a * 2.0).sin() * chest;
        // hands and forearms swing a little
        for (k, hand) in self.hands.iter().enumerate() {
            let g = (-((p.0 - hand.0).powi(2) + (p.1 - hand.1).powi(2)) / (2.0 * (h * 0.075).powi(2))).exp();
            let q = a + k as f32 * 2.4;
            x += o.arm * h * q.sin() * g;
            y += o.arm * h * 0.7 * q.cos() * g;
        }
        // loose hair and cloth: whatever is far from the middle ripples
        let side = sm(h * 0.07, h * 0.24, (p.0 - self.cx).abs());
        x += o.flow * h * side * (a * 2.0 - p.1 / h * 7.0 + if p.0 < self.cx { 2.0 } else { 0.0 }).sin();
        // body: the feet stay, everything above moves more the higher it is
        let up = ((self.feet - p.1) / self.feet.max(1.0)).clamp(0.0, 1.0);
        let turn = if o.mirror { ((p.0 - self.cx) / (h * 0.08)).clamp(-1.0, 1.0) } else { 1.0 };
        x += o.sway * h * a.sin() * up.powf(1.5) * turn;
        y += (self.feet - p.1) * o.bounce * (0.5 - 0.5 * (a * 2.0).cos());
        y -= o.lift * h * (0.5 - 0.5 * a.cos());
        (p.0 + (x - p.0) * self.weight, p.1 + (y - p.1) * self.weight)
    }
}

/// One recorded clip: the two views, and, for a locomotion clip, the two numbers that let
/// the engine play it by distance instead of by the clock. Both are optional so a clip
/// written before 29 Dec 2026 parses unchanged and plays exactly as it does today.
pub struct Clip {
    pub front: Vec<Vec<f32>>,
    pub side: Vec<Vec<f32>>,
    /// Distance the character travels in one loop of the clip, in body heights.
    pub stride: Option<f32>,
    /// Hip height, in body heights. stride / hip is the stride in leg lengths, which is
    /// the number the drawing should be advanced by: a planted foot only stays put if the
    /// phase moves with the character's own leg length, not its total height.
    pub hip: Option<f32>,
}

impl Clip {
    fn rows(&self, body: &str) -> &Vec<Vec<f32>> { if body == "fighter" { &self.side } else { &self.front } }
}

/// Recorded human movement (CMU motion capture), turned into joint angles by tools/bvh2d.py.
fn recorded(name: &str) -> Option<&'static Clip> {
    static CLIPS: std::sync::OnceLock<std::collections::HashMap<&'static str, Clip>> = std::sync::OnceLock::new();
    CLIPS.get_or_init(|| {
        [("walk", include_str!("../assets2d/motions/walk.json")), ("run", include_str!("../assets2d/motions/run.json")),
         ("jump", include_str!("../assets2d/motions/jump.json")), ("wave", include_str!("../assets2d/motions/wave.json")),
         ("attack", include_str!("../assets2d/motions/attack.json")), ("dance", include_str!("../assets2d/motions/dance.json")),
         // motion pack batch 1 (29 Dec 2026): 14 CMU clips, each carrying its own stride and hip
         // so a locomotion clip can play by distance. Embedded like the six above, so a new clip
         // still costs a rebuild; a clip pack read at run time is the later change. A clip is only
         // reachable once its name is in MOVES, which is also what the film line is validated
         // against, so adding a name there widens the grammar a film may use.
         ("idle-111-28", include_str!("../assets2d/motions/idle-111-28.json")),
         ("idle-140-06", include_str!("../assets2d/motions/idle-140-06.json")),
         ("idle-77-02", include_str!("../assets2d/motions/idle-77-02.json")),
         ("run-09-01", include_str!("../assets2d/motions/run-09-01.json")),
         ("run-09-05", include_str!("../assets2d/motions/run-09-05.json")),
         ("run-09-08", include_str!("../assets2d/motions/run-09-08.json")),
         ("turn-run-left-16-51", include_str!("../assets2d/motions/turn-run-left-16-51.json")),
         ("turn-walk-left-16-17", include_str!("../assets2d/motions/turn-walk-left-16-17.json")),
         ("turn-walk-right-16-19", include_str!("../assets2d/motions/turn-walk-right-16-19.json")),
         ("walk-02-01", include_str!("../assets2d/motions/walk-02-01.json")),
         ("walk-07-01", include_str!("../assets2d/motions/walk-07-01.json")),
         ("walk-08-01", include_str!("../assets2d/motions/walk-08-01.json")),
         ("walk-slow-08-04", include_str!("../assets2d/motions/walk-slow-08-04.json")),
         ("walk-stride-08-07", include_str!("../assets2d/motions/walk-stride-08-07.json"))]
            .into_iter().map(|(n, text)| {
                let v: serde_json::Value = serde_json::from_str(text).expect("motion clip");
                let view = |k: &str| v[k].as_array().expect("motion view").iter()
                    .map(|r| r.as_array().expect("motion row").iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect()).collect();
                // absent or zero means "no stride": play it by the clock, as before
                let num = |k: &str| v[k].as_f64().map(|x| x as f32).filter(|x| *x > 0.0);
                (n, Clip { front: view("front"), side: view("side"), stride: num("stride"), hip: num("hip") })
            }).collect()
    }).get(name)
}

/// A movement at time `t`, with the loose ends trailing the body as they do in drawn animation:
/// forearms arrive a moment after the upper arms, and the head settles after the trunk.
fn movement(name: &str, body: &str, t: f32) -> ([f32; 11], f32, f32, &'static str, &'static str) {
    movement_at(name, body, t, None, 1.0)
}

/// The same, but with how far the character has travelled along the shot's path, in body
/// heights, and the model's own leg scale (`motion[3]`). A clip that carries a stride is
/// then advanced by distance, so the planted foot stays planted at any walking speed; a
/// clip without one, or a shot that does not travel, keeps the clock exactly as before.
fn movement_at(name: &str, body: &str, t: f32, travelled: Option<f32>, legs: f32) -> ([f32; 11], f32, f32, &'static str, &'static str) {
    if name == "own" { return ([0.0; 11], 0.0, 1.0, "eye_open", "mouth_neutral"); }
    let mut now = posed(name, body, t, travelled, legs);
    let late = posed(name, body, (t - 0.085).max(0.0), travelled, legs);
    now.0[3] = late.0[3];
    now.0[5] = late.0[5];
    now.0[1] += (late.0[0] - now.0[0]) * 0.8;
    now
}

/// The recorded clip where there is one, fitted to this kind of body; the drawn-by-hand movement otherwise.
fn posed(name: &str, body: &str, t: f32, travelled: Option<f32>, legs: f32) -> ([f32; 11], f32, f32, &'static str, &'static str) {
    let mut out = keyed(name, body, t);
    let Some(clip) = recorded(name) else { return out; };
    let (speed, amp, bounce, _, stoop) = manner(body);
    let size = if matches!(name, "walk" | "run") { amp.min(1.15) } else { amp.min(1.0) };
    let rows = clip.rows(body);
    // The foot's travel depends on how far the legs swing, so a stride that will be used to
    // drive the phase has to carry the same scale the angles are about to be multiplied by.
    // Without this a "heavy" body (amp 0.7) would slide by thirty percent of its stride.
    let stride = clip.stride.map(|s| s * size * legs);
    let x = match (stride, travelled) {
        (Some(stride), Some(d)) if stride > 1e-5 && d > 0.0 => d / stride * rows.len() as f32,
        _ => t * 24.0 * (speed / 1.1),
    };
    let (i, f) = (x as usize % rows.len(), x.fract());
    let next = (i + 1) % rows.len();
    let at = |k: usize| rows[i][k] * (1.0 - f) + rows[next][k] * f;
    for k in 0..10 { out.0[k] = at(k) * size; }
    out.0[0] += stoop;
    // planted feet already give the rise and fall of a step; only leaving the floor needs a lift
    out.1 = match name { "jump" | "run" | "dance" => at(11).max(0.0) * bounce.min(1.3), _ => 0.0 };
    if matches!(body, "seated" | "support" | "crawl") { out.1 = out.1.clamp(-0.01, 0.004); }
    out
}

/// How far along a move's path the character is, in body heights, for `posed`. `None` when
/// the shot does not travel: an in-place gesture, or a line with one point. `u` is the
/// fraction of the move that has elapsed, `tall` the drawn height of the character.
/// `tall` is the character's drawn height as a fraction of the frame, `w`/`h` the frame in
/// pixels, so the distance comes out in the unit the clip's `stride` is in: body heights,
/// measured on the projected axis the joint angles are measured on.
///
/// Do NOT go back to putting the two fractions in one Euclidean distance without converting
/// them: at 720x1280 that treats 0.1 of the width (72 px) as equal to 0.1 of the height
/// (128 px), so a horizontal walk advanced about 0.56x too slowly and the planted foot slid
/// forward, which is the defect this change exists to remove.
pub fn travelled(p0: (f32, f32), p1: (f32, f32), u: f32, tall: f32, w: f32, h: f32) -> Option<f32> {
    let dx = (p1.0 - p0.0) * w;
    let dy = (p1.1 - p0.1) * h;
    let d = ((dx * dx + dy * dy) as f64).sqrt() as f32 * u / (tall * h).max(1.0);
    if d > 1e-4 { Some(d) } else { None }
}

// ===== blending: one move, or several chained on one line (2026-12-29) =========
// A shot that changes movement now crossfades instead of popping, and one film line can
// carry a sequence of moves. A single move with no chain behaves exactly as it does today:
// segment 0, local t = frame/24, no crossfade, so nothing that renders now changes.

pub struct Segment { pub name: String, pub frames: usize }

/// A shot's movement. `walk` is one segment; `walk:48+wave:24` is two, chained.
pub struct Chain { pub segs: Vec<Segment>, pub total: usize, pub blend: usize }

/// Where a frame lands in a chain, and, inside a crossfade, the segment it is coming from.
pub struct Beat { pub seg: usize, pub t: f32, pub prev: Option<(usize, f32, f32)> }

impl Chain {
    /// `spec` is the film line's move argument. Each segment may carry its length in frames
    /// (`name:frames`); segments without one share what is left over. Returns None for an
    /// unknown move name, which the caller refuses with the message it uses today.
    pub fn parse(spec: &str, frames: usize) -> Option<Chain> {
        let mut segs: Vec<Segment> = Vec::new();
        let (mut fixed, mut open) = (0usize, 0usize);
        for part in spec.split('+') {
            let part = part.trim();
            let (name, n) = match part.split_once(':') {
                Some((a, b)) => (a.trim(), Some(b.trim().parse::<usize>().ok()?)),
                None => (part, None),
            };
            if !MOVES.contains(&name) { return None; }
            segs.push(Segment { name: name.to_string(), frames: n.unwrap_or(0) });
            match n { Some(n) if n > 0 => fixed += n, _ => open += 1 }
        }
        if segs.is_empty() || fixed > frames.max(1) { return None; }
        let left = frames.saturating_sub(fixed);
        for s in segs.iter_mut() {
            if s.frames == 0 { s.frames = if open > 0 { (left / open).max(1) } else { 1 }; }
        }
        // the last segment takes the remainder, so the chain covers the shot exactly
        let used: usize = segs.iter().map(|s| s.frames).sum();
        if used < frames { if let Some(last) = segs.last_mut() { last.frames += frames - used; } }
        let total = segs.iter().map(|s| s.frames).sum();
        Some(Chain { segs, total, blend: 8 })
    }

    pub fn at(&self, frame: usize) -> Beat {
        let f = frame.min(self.total.saturating_sub(1));
        let mut acc = 0usize;
        for (i, s) in self.segs.iter().enumerate() {
            let last = i + 1 == self.segs.len();
            if f < acc + s.frames || last {
                let local = f.saturating_sub(acc);
                // a short segment cannot afford a long fade; two frames minimum
                let b = self.blend.min(s.frames / 3).max(2);
                let prev = if i > 0 && local < b {
                    let p = &self.segs[i - 1];
                    // the outgoing move is held at its last frame and released over the fade
                    Some((i - 1, (p.frames.saturating_sub(1)) as f32 / 24.0, (local as f32 + 1.0) / (b as f32 + 1.0)))
                } else { None };
                return Beat { seg: i, t: local as f32 / 24.0, prev };
            }
            acc += s.frames;
        }
        Beat { seg: 0, t: 0.0, prev: None }
    }
}

fn wrap180(d: f32) -> f32 { (d + 180.0).rem_euclid(360.0) - 180.0 }

/// The chain's movement at one frame. The incoming move's angles are mixed along the short
/// way round, so a limb that is at +170 degrees and one at -170 degrees blend through 180
/// and not back through zero; the eyes and mouth cannot be half mixed, so they switch at the
/// midpoint of the fade, when the face is least read.
pub fn movement_chain(ch: &Chain, beat: &Beat, body: &str, travelled: Option<f32>, legs: f32)
    -> ([f32; 11], f32, f32, &'static str, &'static str) {
    let now = movement_at(&ch.segs[beat.seg].name, body, beat.t, travelled, legs);
    let Some((pi, pt, w)) = beat.prev else { return now };
    let prev = movement_at(&ch.segs[pi].name, body, pt, travelled, legs);
    let mut j = [0.0f32; 11];
    for k in 0..11 { j[k] = prev.0[k] + wrap180(now.0[k] - prev.0[k]) * w; }
    (j, prev.1 + (now.1 - prev.1) * w, prev.2 + (now.2 - prev.2) * w,
     if w < 0.5 { prev.3 } else { now.3 }, if w < 0.5 { prev.4 } else { now.4 })
}

/// Joint angles, lift (in body heights), turn (-1..1), eyes and mouth for a named movement at time `t`.
fn keyed(name: &str, body: &str, t: f32) -> ([f32; 11], f32, f32, &'static str, &'static str) {
    let (speed, amp, bounce, sway, stoop) = manner(body);
    let mut j = [0.0f32; 11];
    let (mut lift, mut turn, mut eyes, mut mouth) = (0.0f32, 1.0f32, "eye_open", "mouth_neutral");
    let breath = (t * 2.2 * speed).sin();
    // indices: 0 lean, 1 head, 2 back arm, 3 back elbow, 4 front arm, 5 front elbow, 6 back leg, 7 back knee, 8 front leg, 9 front knee
    // for a drawing seen from the front, a front arm opens with + and a back arm with -
    match name {
        "walk" | "run" => {
            let run = name == "run";
            let phase = t * if run { 10.0 } else { 5.5 } * speed;
            let (s, c) = (phase.sin(), phase.cos());
            let leg = if run { 22.0 } else { 12.0 } * amp;
            let knee = if run { 34.0 } else { 16.0 } * amp;
            j[8] = leg * s; j[6] = -leg * s; j[9] = knee * c.max(0.0); j[7] = knee * (-c).max(0.0);
            j[4] = 9.0 * amp * (1.0 - s) * if run { 1.8 } else { 1.0 }; j[2] = -9.0 * amp * (1.0 + s) * if run { 1.8 } else { 1.0 };
            if run { j[5] = 28.0 * amp; j[3] = -28.0 * amp; mouth = "mouth_grit"; }
            j[0] = sway * 2.0 * s + if run { 6.0 } else { 0.0 };
            lift = c.abs() * bounce * if run { 0.035 } else { 0.012 };
        }
        "jump" => {
            let p = (t * 1.1 * speed).fract();
            if p < 0.25 { let k = (p / 0.25 * 3.1416).sin(); j[9] = 26.0 * k * amp; j[7] = -26.0 * k * amp; lift = -0.025 * k; }
            else { let k = ((p - 0.25) / 0.75 * 3.1416).sin(); lift = 0.16 * k * bounce; j[4] = 55.0 * k * amp; j[2] = -55.0 * k * amp; j[8] = 8.0 * k; j[6] = -8.0 * k; mouth = "mouth_smile"; }
        }
        "wave" => { j[4] = 80.0 * amp.min(1.0); j[5] = 40.0 + 28.0 * (t * 9.0 * speed).sin(); j[1] = -5.0; j[0] = 1.5 * breath; mouth = "mouth_smile"; }
        "talk" => {
            j[1] = 5.0 * (t * 6.0 * speed).sin(); j[0] = 2.0 * (t * 2.1).sin() * sway;
            j[4] = 14.0 + 10.0 * (t * 3.0).sin() * amp; j[5] = 30.0 + 22.0 * (t * 4.3).sin() * amp; j[2] = -5.0 - 4.0 * breath;
            if (t * 9.0) as i32 % 2 == 0 { mouth = "mouth_shout"; }
        }
        "bow" => { let k = sm(0.0, 1.0, (t / 0.9).min(1.0)); j[0] = 22.0 * k; j[1] = 14.0 * k; lift = -0.03 * k; eyes = "eye_closed"; }
        "cheer" => {
            let s = (t * 8.0 * speed).sin();
            j[4] = 85.0 * amp.min(1.0) + 10.0 * s; j[2] = -85.0 * amp.min(1.0) + 10.0 * s; j[5] = 25.0; j[3] = -25.0;
            lift = s.abs() * 0.04 * bounce; mouth = "mouth_smile";
        }
        "sad" => { j[0] = 5.0 + 1.0 * breath; j[1] = 16.0; j[4] = -3.0; j[2] = 3.0; lift = -0.012; eyes = "eye_closed"; }
        "attack" => {
            let p = (t * 1.3 * speed).fract();
            let k = if p < 0.4 { -sm(0.0, 0.4, p) * 0.35 } else if p < 0.55 { sm(0.4, 0.55, p) * 1.35 - 0.35 } else { 1.0 - sm(0.55, 1.0, p) };
            j[4] = 75.0 * k * amp; j[5] = 20.0 * k; j[2] = -20.0 * k.abs(); j[0] = 12.0 * k; j[8] = 14.0 * k.max(0.0); j[6] = -12.0 * k.max(0.0);
            eyes = "eye_angry"; mouth = "mouth_shout";
        }
        "dance" => {
            let s = (t * 5.0 * speed).sin();
            j[0] = 9.0 * s * sway; j[1] = -8.0 * s; j[4] = 45.0 + 35.0 * s * amp; j[2] = -45.0 + 35.0 * s * amp;
            j[8] = 10.0 * s.max(0.0) * amp; j[6] = -10.0 * (-s).max(0.0) * amp;
            lift = (t * 10.0 * speed).sin().abs() * 0.02 * bounce; mouth = "mouth_smile";
            if body == "dancer" { turn = (t * 4.0).cos(); }
        }
        _ => { j[0] = 1.2 * breath * sway; j[1] = 1.5 * (t * 1.3).sin(); j[4] = 2.0 + 2.0 * breath; j[2] = -2.0 - 2.0 * breath; lift = 0.003 * breath; }
    }
    j[0] += stoop;
    if matches!(body, "seated" | "support") { lift = lift.min(0.004).max(-0.01); }
    (j, lift, turn, eyes, mouth)
}

/// Load a part (the packaged models are already half size), premultiplied, and remember where its pixels are.
fn spr(path: &std::path::Path) -> Result<Spr, String> {
    let mut im = image::open(path).map_err(|e| format!("{}: {e}", path.display()))?.to_rgba8();
    for p in im.pixels_mut() { let a = p.0[3] as u32; for i in 0..3 { p.0[i] = (p.0[i] as u32 * a / 255) as u8; } }
    let (w, h) = (im.width(), im.height());
    let (mut x0, mut y0, mut x1, mut y1) = (w as usize, h as usize, 0usize, 0usize);
    for (x, y, p) in im.enumerate_pixels() { if p.0[3] > 4 { x0 = x0.min(x as usize); y0 = y0.min(y as usize); x1 = x1.max(x as usize + 1); y1 = y1.max(y as usize + 1); } }
    let (w, h) = (w as usize, h as usize);
    let bbox = if x1 > x0 { (x0, y0, x1, y1) } else { (0, 0, 0, 0) };
    // one transparent pixel of margin so bilinear sampling fades at the edge
    let (ox, oy) = (bbox.0.saturating_sub(1), bbox.1.saturating_sub(1));
    let (cw, ch) = ((bbox.2 + 1).min(w) - ox, (bbox.3 + 1).min(h) - oy);
    let px = (0..ch).flat_map(|y| (0..cw).map(move |x| (x, y))).map(|(x, y)| im.get_pixel((ox + x) as u32, (oy + y) as u32).0).collect();
    Ok(Spr { px, w: cw, h: ch, off: (ox, oy), bbox })
}

// ------------------------------------------------------------- side view: real walk and run
// A model that has side/torso.png, side/leg.png and side/arm.png (same canvas, facing RIGHT,
// each limb drawn whole) walks and runs from the side on its own. One leg and one arm are
// enough: the far pair is the same drawing, darker.
struct Side { torso: Layer, leg: [Layer; 2], arm: Option<[Layer; 2]>, hip: (f32, f32), knee: (f32, f32), ankle: (f32, f32), shoulder: (f32, f32), elbow: (f32, f32), feet: f32, h: f32, of_front: f32 }

/// Centre of what is painted in the rows around `at` (0 = top of the drawing, 1 = bottom).
fn middle_at(s: &Spr, at: f32) -> (f32, f32) {
    let (top, bottom) = (s.bbox.1, s.bbox.3);
    let tall = (bottom - top) as f32;
    let row = top as f32 + tall * at;
    let (mut sum, mut n) = (0.0f32, 0.0f32);
    for y in 0..s.h {
        if ((y + s.off.1) as f32 - row).abs() > tall * 0.03 { continue; }
        for x in 0..s.w { if s.px[y * s.w + x][3] > 60 { sum += (x + s.off.0) as f32; n += 1.0; } }
    }
    (if n > 0.0 { sum / n } else { (s.bbox.0 + s.bbox.2) as f32 / 2.0 }, row)
}

fn dimmed(s: &Spr) -> Spr {
    let mut px = s.px.clone();
    for p in px.iter_mut() { for k in 0..3 { p[k] = (p[k] as u16 * 55 / 100) as u8; } }
    Spr { px, w: s.w, h: s.h, off: s.off, bbox: s.bbox }
}

/// A limb in two bones, the bend spread over a short band at the joint.
fn limb(img: Spr, upper: usize, joint: f32, band: f32) -> Layer {
    let mut l = mesh(img, &[(upper, (0.0, 0.0), (0.0, 1.0), 1.0)]);
    for (p, w) in l.pts.iter().zip(l.weight.iter_mut()) {
        let u = sm(joint - band, joint + band, p.1);
        *w = [0.0; 10];
        w[upper] = 1.0 - u;
        w[upper + 1] = u;
    }
    l
}

fn load_side(dir: &std::path::Path) -> Result<Option<Side>, String> {
    let name = dir.file_name().and_then(|n| n.to_str()).unwrap_or("");
    // these do not walk on two free legs, so they keep their front movement
    if ["wheelchair", "crawling", "walker-elder", "crutches", "twins"].iter().any(|k| name.ends_with(k)) { return Ok(None); }
    let mut d = dir.join("side");
    if !d.join("torso.png").exists() {
        if let Some(up) = dir.parent().and_then(|p| p.parent()) { d = up.join("side-parts").join(name).join("side"); }
    }
    if !d.join("torso.png").exists() { return Ok(None); }
    let torso = spr(&d.join("torso.png"))?;
    let leg = spr(&d.join("leg.png"))?;
    let arm = if d.join("arm.png").exists() { Some(spr(&d.join("arm.png"))?) } else { None };
    // side.json may give any joint as [x, y] in pixels of the drawings; the rest are measured
    let v: serde_json::Value = std::fs::read_to_string(d.join("side.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let joint = |k: &str, found: (f32, f32)| match (v[k][0].as_f64(), v[k][1].as_f64()) { (Some(x), Some(y)) => (x as f32, y as f32), _ => found };
    let hip = joint("hip", middle_at(&leg, 0.07));
    let knee = joint("knee", middle_at(&leg, 0.50));
    let ankle = joint("ankle", middle_at(&leg, 0.90));
    let (shoulder, elbow) = match &arm {
        Some(a) => (joint("shoulder", middle_at(a, 0.08)), joint("elbow", middle_at(a, 0.50))),
        None => ((0.0, 0.0), (0.0, 0.0)),
    };
    let feet = leg.bbox.3 as f32;
    let h = feet - torso.bbox.1 as f32;
    let body = mesh(torso, &[(4, hip, (hip.0, hip.1 - h * 0.3), h * 0.1)]);
    let band = h * 0.035;
    let legs = [limb(dimmed(&leg), 0, knee.1, band), limb(leg, 2, knee.1, band)];
    let arms = arm.map(|a| [limb(dimmed(&a), 5, elbow.1, band), limb(a, 7, elbow.1, band)]);
    Ok(Some(Side { torso: body, leg: legs, arm: arms, hip, knee, ankle, shoulder, elbow, feet, h, of_front: 1.0 }))
}

/// One frame of a walk or run. `travelled` is in body heights, so planted feet do not slide.
#[allow(clippy::too_many_arguments)]
fn draw_side(px: &mut [[f32; 3]], w: usize, ht: usize, sd: &Side, run: bool, face: f32, at: (f32, f32), tall: f32, travelled: Option<f32>, t: f32) {
    use crate::canvas::Mat;
    let (swing, bend, arm_swing, lean) = if run { (38.0f32, 85.0, 40.0, 10.0f32) } else { (23.0, 52.0, 20.0, 3.0) };
    // one cycle is two steps, each as long as the legs can reach
    let stride = 4.0 * (sd.ankle.1 - sd.hip.1) * swing.to_radians().sin() / sd.h;
    let cycle = match travelled { Some(d) => d / stride.max(0.05), None => t * if run { 1.5 } else { 0.95 } };
    let phase = cycle * std::f32::consts::TAU;
    let k = tall * sd.of_front / sd.h;
    let root = Mat::translate(at.0, at.1).mul(Mat::scale(k * face, k)).mul(Mat::translate(-sd.hip.0, -sd.feet));
    let angles = |p: f32| {
        let hip = swing * p.sin();
        // the knee folds while the leg swings forward, and barely bends while it carries weight
        let knee = 4.0 + bend * p.cos().max(0.0).powf(1.5);
        (hip, knee)
    };
    let leg = |p: f32| { let (h, n) = angles(p); let thigh = about(root, sd.hip, h); (thigh, about(thigh, sd.knee, -n)) };
    let (far, near) = (leg(phase + std::f32::consts::PI), leg(phase));
    // keep the lower foot on the floor; a run also leaves it between steps
    let foot = |m: Mat| m.apply(sd.ankle.0, sd.ankle.1).1;
    let rest = root.apply(sd.ankle.0, sd.ankle.1).1;
    let mut drop = rest - foot(far.1).max(foot(near.1));
    if run { drop -= tall * 0.035 * phase.cos().abs(); }
    let lift = Mat::translate(0.0, drop);
    let body = lift.mul(about(root, sd.hip, lean));
    let arm = |p: f32| {
        // each arm goes against the leg on its own side
        let a = -arm_swing * p.sin();
        let upper = about(body, sd.shoulder, a);
        (upper, about(upper, sd.elbow, if run { 75.0 } else { 14.0 + 10.0 * (-p.sin()).max(0.0) }))
    };
    let (far_arm, near_arm) = (arm(phase + std::f32::consts::PI), arm(phase));
    let bones = [lift.mul(far.0), lift.mul(far.1), lift.mul(near.0), lift.mul(near.1), body, far_arm.0, far_arm.1, near_arm.0, near_arm.1, body];
    if let Some(a) = &sd.arm { draw_layer(px, w, ht, &a[0], &bones, t); }
    draw_layer(px, w, ht, &sd.leg[0], &bones, t);
    draw_layer(px, w, ht, &sd.leg[1], &bones, t);
    draw_layer(px, w, ht, &sd.torso, &bones, t);
    if let Some(a) = &sd.arm { draw_layer(px, w, ht, &a[1], &bones, t); }
}

pub fn load_model(name: &str) -> Result<std::sync::Arc<Model>, String> {
    thread_local! { static CACHE: std::cell::RefCell<std::collections::HashMap<String, std::sync::Arc<Model>>> = Default::default(); }
    if let Some(m) = CACHE.with(|c| c.borrow().get(name).cloned()) { return Ok(m); }
    let m = read_model(name)?;
    CACHE.with(|c| c.borrow_mut().insert(name.to_string(), m.clone()));
    Ok(m)
}
fn read_model(full: &str) -> Result<std::sync::Arc<Model>, String> {
    let mut bits = full.split('+');
    let name = bits.next().unwrap_or(full);
    let wear = parse_wear(&bits.collect::<Vec<_>>())?;
    let root = std::env::var("CUTE3D_MODELS").unwrap_or_else(|_| "assets2d/models".into());
    let dir = std::path::Path::new(&root).join(name);
    let text = std::fs::read_to_string(dir.join("model.json")).map_err(|e| format!("model {name:?}: {}: {e}", dir.display()))?;
    let v: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{name}: {e}"))?;
    let w = v["canvas"]["width"].as_f64().ok_or("model.json: no canvas")? as f32;
    let h = v["canvas"]["height"].as_f64().ok_or("model.json: no canvas")? as f32;
    let mut parts = Vec::new();
    let mut feet = 0.0f32;
    for p in v["parts"].as_array().ok_or("model.json: no parts")? {
        if p["empty"].as_bool() == Some(true) { continue; }
        let n = p["name"].as_str().unwrap_or("").to_string();
        let mut img = spr(&dir.join(p["file"].as_str().unwrap_or("")))?;
        // a model with a body.png is dressed there; one made of parts is dressed part by part
        if !wear.is_empty() && !dir.join("body.png").exists() {
            if n == "cloth" && wear.iter().any(|w| w.kind != "pants") { continue; }
            dress(&mut img, &v, w, h, v["body"].as_str().unwrap_or("slim"), Some(&n), &wear);
        }
        if n.starts_with("foot") || n.starts_with("shin") { feet = feet.max(img.bbox.3 as f32); }
        parts.push(Part { z: p["z"].as_i64().unwrap_or(0) as i32, pivot: (p["pivot"][0].as_f64().unwrap_or(0.5) as f32 * w, p["pivot"][1].as_f64().unwrap_or(0.5) as f32 * h), name: n, img });
    }
    parts.sort_by_key(|p| p.z);
    let arms: Vec<usize> = (0..parts.len()).filter(|&i| parts[i].name.starts_with("forearm") || parts[i].name.starts_with("upper_arm") || parts[i].name.starts_with("hand")).collect();
    if let Some(ti) = parts.iter().position(|p| p.name == "torso") {
        let (tw, th, off) = (parts[ti].img.w, parts[ti].img.h, parts[ti].img.off);
        for y in 0..th {
            let solid: Vec<usize> = (0..tw).filter(|&x| parts[ti].img.px[y * tw + x][3] > 230).collect();
            if solid.len() < 2 { continue; }
            let mut last = solid[0];
            for x in solid[0]..solid[solid.len() - 1] {
                if parts[ti].img.px[y * tw + x][3] > 230 { last = x; continue; }
                let (cx, cy) = (x + off.0, y + off.1);
                let covered = arms.iter().any(|&i| { let a = &parts[i].img; cx >= a.off.0 && cy >= a.off.1 && cx < a.off.0 + a.w && cy < a.off.1 + a.h && a.px[(cy - a.off.1) * a.w + cx - a.off.0][3] > 76 });
                if covered { let c = parts[ti].img.px[y * tw + last.saturating_sub(2).max(solid[0])]; parts[ti].img.px[y * tw + x] = c; }
            }
        }
    }
    let mut faces = std::collections::HashMap::new();
    for f in ["eye_open", "eye_closed", "eye_angry", "mouth_neutral", "mouth_shout", "mouth_grit", "mouth_smile", "original"] {
        if let Ok(s) = spr(&dir.join("faces").join(format!("{f}.png"))) { faces.insert(f.to_string(), s); }
    }
    // "motion": how far [body, head, arms, legs] may follow a pose; 1 = fully
    let mut motion = [1.0f32; 4];
    if let Some(a) = v["motion"].as_array() { for (i, x) in a.iter().take(4).enumerate() { motion[i] = x.as_f64().unwrap_or(1.0) as f32; } }
    // "reach": the same, for the ready-made movements of `issen do`
    let mut reach = [1.0f32; 4];
    if let Some(a) = v["reach"].as_array() { for (i, x) in a.iter().take(4).enumerate() { reach[i] = x.as_f64().unwrap_or(1.0) as f32; } }
    // a front-view picture tears if its legs swing far
    if v["arms"] == "joined" { motion[3] = motion[3].min(0.35); reach[3] = reach[3].min(0.4); }
    let body = v["body"].as_str().unwrap_or("slim").to_string();
    let mut pivots = std::collections::HashMap::new();
    for p in v["parts"].as_array().into_iter().flatten() {
        if let (Some(n), Some(x), Some(y)) = (p["name"].as_str(), p["pivot"][0].as_f64(), p["pivot"][1].as_f64()) { pivots.insert(n.to_string(), (x as f32 * w, y as f32 * h)); }
    }
    let skin = build_skin(&dir, &v, w, h, &body, &wear);
    let foot_of_skin = skin.as_ref().and_then(|s| s.layers.first()).map(|l| l.img.bbox.3 as f32).unwrap_or(h);
    // a recut body.png can reach lower than the old leg parts: stand on what is actually drawn
    if dir.join("body.png").exists() && foot_of_skin > feet + 0.04 * h { feet = foot_of_skin; }
    let mut side = load_side(&dir).map_err(|e| format!("{name}: {e}"))?;
    if let Some(sd) = side.as_mut() {
        let top = skin.as_ref().and_then(|s| s.layers.first()).map(|l| l.img.bbox.1 as f32).unwrap_or(0.0);
        sd.of_front = ((if feet > 0.0 { feet } else { foot_of_skin } - top) / h).clamp(0.3, 1.0);
    }
    Ok(std::sync::Arc::new(Model { side, own: Own::read(&v), reach, pivots, body, skin, motion, w, h, parts, faces, feet: if feet > 0.0 { feet } else { foot_of_skin } }))
}

// pose: lean, head, back arm, back elbow, front arm, front elbow, back leg, back knee, front leg, front knee
// degrees away from the drawn stance, positive = toward where the character faces
const DOLL: [(&str, [f32; 11]); 12] = [
    ("guard", [0.; 11]), ("charge", [6., 6., -18., 14., -14., 12., -8., 12., 8., 14., 18.]), ("thrust", [8., 0., 34., 10., 48., -22., -10., 4., 8., 16., 120.]),
    ("ready", [14., -6., -20., 20., -26., 26., -12., 14., 14., 24., -16.]), ("run", [17., -8., -30., 35., 14., 18., -22., 30., 24., 22., -8.]),
    ("cut", [12., 0., -40., 6., 62., -20., -14., 4., 18., 22., 150.]), ("down", [-3., 4., -6., 4., 10., -8., 0., 0., 0., 0., 14.]),
    ("hurt", [-18., -16., -45., 18., 40., 20., -4., 14., 10., 20., -35.]), ("kneel", [20., 14., 6., 20., 10., 20., -24., 52., 36., 60., -22.]),
    ("cast", [10., -4., 52., -38., 72., -48., -14., 16., 16., 26., 40.]), ("windup", [-8., 6., -42., 30., -34., 36., -18., 24., 10., 30., -30.]), ("guardup", [6., -2., 24., -34., 34., -44., -12., 18., 14., 24., 55.]),
];

/// screen = m * model pixel. `deg` positive turns a hanging limb toward +x (counter-clockwise).
fn about(m: crate::canvas::Mat, p: (f32, f32), deg: f32) -> crate::canvas::Mat {
    use crate::canvas::Mat;
    m.mul(Mat::translate(p.0, p.1)).mul(Mat::rotate(-deg.to_radians())).mul(Mat::translate(-p.0, -p.1))
}

fn blit(px: &mut [[f32; 3]], w: usize, ht: usize, s: &Spr, m: crate::canvas::Mat) {
    if s.bbox.2 <= s.bbox.0 || s.w < 2 || s.h < 2 { return; }
    let m = m.mul(crate::canvas::Mat::translate(s.off.0 as f32, s.off.1 as f32));
    let (bx0, by0, bx1, by1) = (0, 0, s.w, s.h);
    let o = m.apply(0.0, 0.0); let ax = m.apply(1.0, 0.0); let ay = m.apply(0.0, 1.0);
    let (a, b, c, d) = (ax.0 - o.0, ax.1 - o.1, ay.0 - o.0, ay.1 - o.1);
    let det = a * d - b * c;
    if det.abs() < 1e-6 { return; }
    let cs = [m.apply(bx0 as f32, by0 as f32), m.apply(bx1 as f32, by0 as f32), m.apply(bx0 as f32, by1 as f32), m.apply(bx1 as f32, by1 as f32)];
    let x0 = cs.iter().map(|p| p.0).fold(f32::MAX, f32::min).max(0.0) as usize;
    let y0 = cs.iter().map(|p| p.1).fold(f32::MAX, f32::min).max(0.0) as usize;
    let x1 = (cs.iter().map(|p| p.0).fold(f32::MIN, f32::max).max(0.0) as usize + 2).min(w);
    let y1 = (cs.iter().map(|p| p.1).fold(f32::MIN, f32::max).max(0.0) as usize + 2).min(ht);
    for y in y0..y1 { for x in x0..x1 {
        let (dx, dy) = (x as f32 + 0.5 - o.0, y as f32 + 0.5 - o.1);
        let (u, v) = ((d * dx - c * dy) / det - 0.5, (a * dy - b * dx) / det - 0.5);
        if u < 0.0 || v < 0.0 || u >= (s.w - 1) as f32 || v >= (s.h - 1) as f32 { continue; }
        let (iu, iv) = (u as usize, v as usize); let (fu, fv) = (u - iu as f32, v - iv as f32);
        let at = |i: usize, j: usize| { let p = s.px[j * s.w + i]; [p[0] as f32 / 255.0, p[1] as f32 / 255.0, p[2] as f32 / 255.0, p[3] as f32 / 255.0] };
        let (p00, p10, p01, p11) = (at(iu, iv), at(iu + 1, iv), at(iu, iv + 1), at(iu + 1, iv + 1));
        let mix = |k: usize| (p00[k] * (1.0 - fu) + p10[k] * fu) * (1.0 - fv) + (p01[k] * (1.0 - fu) + p11[k] * fu) * fv;
        let al = mix(3);
        if al <= 0.003 { continue; }
        let t = &mut px[y * w + x];
        for k in 0..3 { t[k] = mix(k) + t[k] * (1.0 - al); }
    } }
}

/// One actor, feet on `at` (screen pixels), `tall` screen pixels high.
#[allow(clippy::too_many_arguments)]
fn actor(px: &mut [[f32; 3]], w: usize, ht: usize, md: &Model, native: f32, face: f32, at: (f32, f32), tall: f32, j: [f32; 11], eyes: &str, mouth: &str, t: f32) {
    actor_with(px, w, ht, md, md.motion, native, face, at, tall, j, eyes, mouth, t)
}

#[allow(clippy::too_many_arguments)]
fn actor_with(px: &mut [[f32; 3]], w: usize, ht: usize, md: &Model, motion: [f32; 4], native: f32, face: f32, at: (f32, f32), tall: f32, j: [f32; 11], eyes: &str, mouth: &str, t: f32) {
    use crate::canvas::Mat;
    let k = tall / md.h;
    let flip = face * native;
    let find = |n: &str| md.pivots.get(n).copied().unwrap_or((md.w / 2.0, md.h / 2.0));
    let cx = find("hips").0;
    let root = Mat::translate(at.0, at.1).mul(Mat::scale(k * flip, k)).mul(Mat::translate(-cx, -md.feet));
    // angles are in "facing" terms; the drawing's own facing turns them into canvas turns
    let d = |v: f32| v * native;
    let mut j = j;
    for (i, x) in j.iter_mut().enumerate().take(10) { *x *= motion[match i { 0 => 0, 1 => 1, 2..=5 => 2, _ => 3 }]; }
    let br = (t * 4.0).sin();
    let body = about(root, find("hips"), -d(j[0]));
    let head = about(body, find("head"), -d(j[1] + br * 1.2));
    // "right" and "left" parts are screen sides; the one on the facing side is the front limb
    let side = |front: bool| if front == (native > 0.0) { "right" } else { "left" };
    let mats = |front: bool| {
        let (s, a) = (side(front), if front { 4 } else { 2 });
        let up = about(body, find(&format!("upper_arm_{s}")), d(j[a] + if front { br } else { -br }));
        let fore = about(up, find(&format!("forearm_{s}")), d(j[a + 1]));
        let l = if front { 8 } else { 6 };
        let thigh = about(root, find(&format!("thigh_{s}")), d(j[l]));
        let shin = about(thigh, find(&format!("shin_{s}")), -d(j[l + 1]));
        (up, fore, thigh, shin)
    };
    let (front, back) = (mats(true), mats(false));
    let face_z = md.parts.iter().find(|p| p.name == "head").map(|p| p.z).unwrap_or(0);
    if let Some(sk) = &md.skin {
        // one-piece drawing: arms bend only as far as the picture can stretch without smearing.
        // The limit is soft (tanh), so a big swing eases into it instead of stopping dead.
        let (front, back) = if sk.whole {
            let lim = |v: f32, max: f32| { let a = (v + 180.0).rem_euclid(360.0) - 180.0; max * (a / max).tanh() };
            for (a, max) in [(2usize, 5.0f32), (3, 6.0), (4, 5.0), (5, 6.0)] { j[a] = lim(j[a], max); }
            let limbs = |front: bool| {
                let (s, a) = (side(front), if front { 4 } else { 2 });
                let up = about(body, find(&format!("upper_arm_{s}")), d(j[a] + if front { br } else { -br }));
                let fore = about(up, find(&format!("forearm_{s}")), d(j[a + 1]));
                let l = if front { 8 } else { 6 };
                let thigh = about(root, find(&format!("thigh_{s}")), d(j[l]));
                let shin = about(thigh, find(&format!("shin_{s}")), -d(j[l + 1]));
                (up, fore, thigh, shin)
            };
            (limbs(true), limbs(false))
        } else { (front, back) };
        // left and right are screen sides of the drawing
        let (l, r) = if native > 0.0 { (&back, &front) } else { (&front, &back) };
        let mut bones = [body, head, l.0, r.0, l.1, r.1, l.2, r.2, l.3, r.3];
        // keep the lower foot on the floor: bent legs lower the body instead of sinking or hovering
        let mut drop = 0.0;
        if !matches!(md.body.as_str(), "seated" | "crawl" | "support" | "twins" | "robe") {
            if let (Some(&a), Some(&b)) = (md.pivots.get("foot_left"), md.pivots.get("foot_right")) {
                let rest = root.apply(a.0, a.1).1.max(root.apply(b.0, b.1).1);
                drop = rest - bones[8].apply(a.0, a.1).1.max(bones[9].apply(b.0, b.1).1);
            }
        }
        for m in bones.iter_mut() { *m = Mat::translate(0.0, drop).mul(*m); }
        let head = bones[1];
        draw_skin(px, w, ht, sk, &bones, t);
        if let Some(wp) = md.parts.iter().find(|p| p.name == "weapon") { let wm = Mat::translate(0.0, drop).mul(about(front.1, find("hand_right"), -d(j[10]))); blit(px, w, ht, &wp.img, wm); }
        for f in [eyes, mouth] { if let Some(s) = md.faces.get(f) { blit(px, w, ht, s, head); } }
        return;
    }
    let mut faced = false;
    // the face cut from the design sheet wins over the drawn swap sprites when a model has it
    let mut draw_face = |px: &mut [[f32; 3]]| match md.faces.get("original") {
        Some(s) => blit(px, w, ht, s, head),
        None => for f in [eyes, mouth] { if let Some(s) = md.faces.get(f) { blit(px, w, ht, s, head); } },
    };
    for p in &md.parts {
        if !faced && p.z > face_z && p.name != "hair_front" && !md.faces.contains_key("original") { draw_face(px); faced = true; }
        let n = p.name.as_str();
        let limb = if n.ends_with(side(true)) { &front } else { &back };
        let m = if n == "weapon" { about(front.1, find("hand_right"), -d(j[10])) }
            else if n.starts_with("head") || n.starts_with("hair") { head }
            else if n.starts_with("upper_arm") { limb.0 }
            else if n.starts_with("forearm") || n.starts_with("hand") { limb.1 }
            else if n.starts_with("thigh") { limb.2 }
            else if n.starts_with("shin") || n.starts_with("foot") { limb.3 }
            else if n == "cloth" { about(body, find("cloth"), (t * 7.0).sin() * 2.5) }
            else if n == "torso" { body } else { root };
        blit(px, w, ht, &p.img, m);
        if !faced && n == "hair_front" && md.faces.contains_key("original") { draw_face(px); faced = true; }
    }
    if !faced { draw_face(px); }
}

include!("wear.inc.rs");

include!("fx.inc.rs");
