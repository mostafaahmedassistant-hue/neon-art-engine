// ISOMETRIC KIT, ported from art-engine 0.18.0 src/canvas-core/isometricKit.ts (54 lines).
// True 2:1 isometric (dimetric) projection and the pen-tool marks of a flat vector iso illustration:
// planes with three face tones per material, crisp edges, no blur.
//
// World: x runs to screen lower-right, y to screen lower-left, z up. One unit of x or y moves
// (u, u/2) on screen; one unit of z moves ZK*u up, so a cube reads as a cube. The visible faces of
// an axis box are its top (+z), its +y face (left) and its +x face (right).
//
// No divergence: the TypeScript binds to a bare Ctx (no Gfx), so every mark here is a direct
// Canvas fill or stroke with the same numbers.
use crate::canvas::{Canvas, Paint, Path, Rgba};
use crate::gallery::hex;

pub const KIT: &str = "isometric";
pub fn plates() -> usize { 1 }
pub fn manifest() -> &'static [(&'static str, &'static str)] {
    &[("p", "world point -> screen"), ("poly", "flat plane"), ("line", "crisp edge"),
      ("face", "plane from world points"), ("boxFaces", "the three visible faces of a box"),
      ("make", "a plane being made: outline traced, fill swept down")]
}

pub const ZK: f64 = 1.2247;

fn rgba(c: &str, alpha: f64) -> Rgba {
    let v = hex(c);
    [v[0] as f32 / 255.0, v[1] as f32 / 255.0, v[2] as f32 / 255.0, alpha as f32]
}

pub struct Mat { pub top: String, pub left: String, pub right: String }
pub struct Face { pub pts: Vec<[f64; 2]>, pub fill: String }

pub struct Iso<'a> { pub c: &'a mut Canvas, pub u: f64, pub ox: f64, pub oy: f64 }

impl<'a> Iso<'a> {
    pub fn new(c: &'a mut Canvas, u: f64, ox: f64, oy: f64) -> Self { Iso { c, u, ox, oy } }

    pub fn p(&self, x: f64, y: f64, z: f64) -> [f64; 2] {
        [self.ox + (x - y) * self.u, self.oy + ((x + y) * self.u) / 2.0 - z * ZK * self.u]
    }

    pub fn poly(&mut self, pts: &[[f64; 2]], fill: &str, alpha: f64) {
        if pts.len() < 3 { return; }
        let p = crate::gallery::trace(pts, true);
        self.c.fill(&p, &Paint::solid(rgba(fill, alpha)));
    }

    pub fn line(&mut self, a: [f64; 2], b: [f64; 2], color: &str, w: f64, alpha: f64) {
        let mut p = Path::new();
        p.move_to(a[0] as f32, a[1] as f32);
        p.line_to(b[0] as f32, b[1] as f32);
        self.c.stroke(&p, w as f32, &Paint::solid(rgba(color, alpha)));
    }

    pub fn face(&mut self, pts: &[[f64; 3]], fill: &str, alpha: f64) {
        let s: Vec<[f64; 2]> = pts.iter().map(|q| self.p(q[0], q[1], q[2])).collect();
        self.poly(&s, fill, alpha);
    }

    pub fn box_faces(&self, x0: f64, y0: f64, z0: f64, x1: f64, y1: f64, z1: f64, m: &Mat) -> Vec<Face> {
        let p = |x: f64, y: f64, z: f64| self.p(x, y, z);
        vec![
            Face { pts: vec![p(x0, y1, z0), p(x1, y1, z0), p(x1, y1, z1), p(x0, y1, z1)], fill: m.left.clone() },
            Face { pts: vec![p(x1, y0, z0), p(x1, y1, z0), p(x1, y1, z1), p(x1, y0, z1)], fill: m.right.clone() },
            Face { pts: vec![p(x0, y0, z1), p(x1, y0, z1), p(x1, y1, z1), p(x0, y1, z1)], fill: m.top.clone() },
        ]
    }

    pub fn make(&mut self, faces: &[Face], p: f64, edge: &str) {
        if p <= 0.0 { return; }
        if p >= 1.0 { for f in faces { self.poly(&f.pts, &f.fill, 1.0); } return; }
        let pe = (p / 0.45f64).min(1.0);
        let pf = ((p - 0.45) / 0.55f64).max(0.0);
        for f in faces {
            let y0 = f.pts.iter().map(|q| q[1]).fold(f64::INFINITY, f64::min);
            let y1 = f.pts.iter().map(|q| q[1]).fold(f64::NEG_INFINITY, f64::max);
            if pf > 0.0 {
                self.c.save();
                let clip = Path::rect(-1e4, (y0 - 1.0) as f32, 2e4, ((y1 - y0 + 2.0) * pf) as f32);
                self.c.clip_path(&clip);
                self.poly(&f.pts, &f.fill, 1.0);
                self.c.restore();
            }
            self.c.save();
            let outline = crate::gallery::trace(&f.pts, true);
            self.c.clip_path(&outline);
            let n = f.pts.len();
            let segs: Vec<([f64; 2], [f64; 2])> = (0..n).map(|i| (f.pts[i], f.pts[(i + 1) % n])).collect();
            let l: f64 = segs.iter().map(|(a, b)| (b[0] - a[0]).hypot(b[1] - a[1])).sum();
            let mut left = l * pe;
            let mut path = Path::new();
            for (a, b) in &segs {
                if left <= 0.0 { break; }
                let li = (b[0] - a[0]).hypot(b[1] - a[1]);
                // A degenerate edge (two coincident corners) has no direction to walk along. State it
                // here instead of leaning on the `left <= 0.0` break above: that break is a property of
                // the surrounding loop, and this guard has to survive the loop being reordered. Without
                // it the divisor is zero and left/0 is +inf, whose .min(1.0) is 1.0 - a picture that is
                // right for a reason nobody can see.
                if li <= 0.0 { continue; }
                let t = (left / li).min(1.0);
                path.move_to(a[0] as f32, a[1] as f32);
                path.line_to((a[0] + (b[0] - a[0]) * t) as f32, (a[1] + (b[1] - a[1]) * t) as f32);
                left -= li;
            }
            self.c.stroke(&path, 3.0, &Paint::solid(rgba(edge, 1.0)));
            self.c.restore();
        }
    }
}

pub fn clamp01(t: f64) -> f64 { if t <= 0.0 { 0.0 } else if t >= 1.0 { 1.0 } else { t } }
pub fn ease(t: f64) -> f64 { let t = clamp01(t); if t >= 1.0 { 1.0 } else { 1.0 - (1.0 - t).powi(2) } }
pub fn span(f: f64, a: f64, b: f64) -> f64 { if f >= b { 1.0 } else if f <= a { 0.0 } else { (f - a) / (b - a) } }

/// THE DRIVER PLATE: the same composition as harness/isometric/plate.ts. 720x1280.
pub fn plate(w: usize, h: usize, t: f32, probe: bool) -> Vec<u8> {
    let s = w as f64 / 720.0;
    let mut c = Canvas::new(w, h);
    c.scale(s as f32, s as f32);
    let ground = Path::rect(0.0, 0.0, 720.0, 1280.0);
    c.fill(&ground, &Paint::solid(rgba("#f3f0e8", 1.0)));
    {
        let mut iso = Iso::new(&mut c, 108.0, 330.0, 700.0);
        let a = Mat { top: "#dfe7ef".into(), left: "#a9bed2".into(), right: "#7f9ab4".into() };
        let b = Mat { top: "#f0d9b5".into(), left: "#d4b184".into(), right: "#b08a5e".into() };
        let d = Mat { top: "#d9e8d2".into(), left: "#a9c8a0".into(), right: "#7fa176".into() };
        let p0 = iso.p(-0.6, 1.2, 0.0);
        let p1 = iso.p(4.2, 1.2, 0.0);
        iso.line(p0, p1, "#5c6a76", 1.6, 0.55);
        let f = iso.box_faces(0.0, 0.0, 0.0, 2.0, 2.0, 1.0, &a);
        iso.make(&f, 1.0, "#ffffff");
        let f = iso.box_faces(0.25, 0.25, 1.0, 1.25, 1.25, 2.6, &b);
        iso.make(&f, 1.0, "#ffffff");
        let f = iso.box_faces(2.0, 0.0, 0.0, 3.0, 1.6, 1.4, &d);
        iso.make(&f, 1.0, "#ffffff");
        iso.face(&[[3.2, 0.4, 0.0], [4.0, 0.4, 0.0], [4.0, 1.2, 0.0], [3.2, 1.2, 0.0]], "#cfd8e0", 0.9);
        let edges = [([0.0, 0.0, 1.0], [2.0, 0.0, 1.0]), ([2.0, 0.0, 1.0], [2.0, 2.0, 1.0]), ([0.25, 0.25, 2.6], [1.25, 0.25, 2.6])];
        for (a, b) in edges {
            let pa = iso.p(a[0], a[1], a[2]);
            let pb = iso.p(b[0], b[1], b[2]);
            iso.line(pa, pb, "#4c5b68", 1.2, 1.0);
        }
        let _ = t;
    }
    let _ = probe;
    let mut rgb = vec![255u8; w * h * 3];
    c.compose_into(&mut rgb);
    rgb
}
