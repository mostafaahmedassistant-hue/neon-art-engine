//! Baked physics: a table of positions, and the pass that draws it.
//!
//! The solver is NOT here. It lives in `physics-bake` (feature `physics`, src/phys_bake.rs), which
//! simulates a scene once and writes a table, and the table is committed beside the film that reads
//! it. Frame N is then a pure function of N: this module indexes a table, it never steps a world.
//!
//! That is the same split the TypeScript engine makes (`tools/physics-bake.mjs` writes a table,
//! `src/canvas-core/physicsProof.ts` draws it), and it is the only split this renderer allows: the
//! gates draw a film forward and then reversed and compare, and a seek has to land on the same
//! picture, which a stateful world cannot promise. The one difference: that engine writes the table
//! as a `.ts` module its film imports, and a `.film` here is data and cannot import anything, so the
//! table is a JSON file the film NAMES (`phys <name> at <x> <y>`).
//!
//! Units: the table is world metres with y up, the stage is pixels with y down, and `pxPerM` (times
//! the film's `scale`) converts. A film places the table by giving the stage point of world (0, 0).

use crate::canvas::{Canvas, Paint, Path};
use crate::style_2d::hex;

/// One simulated body. `kind` is the shape the bake used, which is what the draw pass needs: a ball
/// is a disc, a box is a rotated rectangle.
#[derive(Clone, Debug)]
pub struct Body {
    pub name: String,
    pub kind: String,
    pub radius: f32,
    pub hx: f32,
    pub hy: f32,
    pub fixed: bool,
}

/// A baked table: `steps[i][b] = [x, y, angle]` for body b at simulation step i, in metres and
/// radians. Every step is stored, not one sample per film frame, so a 24 fps film and a 30 fps film
/// read the same trajectory instead of two tables.
#[derive(Clone, Debug)]
pub struct Table {
    pub path: String,
    pub hz: f64,
    pub px_per_m: f32,
    pub bodies: Vec<Body>,
    pub steps: Vec<Vec<[f32; 3]>>,
}

/// Where a `phys` line's table lives: a bare name is a file under `films/physics/`, and anything
/// with a path separator or a `.json` suffix is the path itself.
pub fn table_path(name: &str) -> String {
    if name.contains('/') || name.ends_with(".json") { name.to_string() }
    else { format!("films/physics/{name}.table.json") }
}

impl Table {
    pub fn load(path: &str) -> Result<Table, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        Table::parse(&text, path)
    }

    pub fn parse(text: &str, path: &str) -> Result<Table, String> {
        let v: serde_json::Value = serde_json::from_str(text)
            .map_err(|e| format!("{path}: not a physics table: {e}"))?;
        let ver = v.get("version").and_then(|x| x.as_u64()).unwrap_or(0);
        if ver != 1 {
            return Err(format!("{path}: physics table version {ver}; this renderer reads version 1"));
        }
        let hz = v.get("hz").and_then(|x| x.as_f64()).ok_or_else(|| format!("{path}: table has no hz"))?;
        if !(hz > 0.0) { return Err(format!("{path}: hz {hz} is not a positive step rate")); }
        let px_per_m = v.get("pxPerM").and_then(|x| x.as_f64()).unwrap_or(380.0) as f32;
        if !(px_per_m > 0.0) { return Err(format!("{path}: pxPerM {px_per_m} is not a size")); }
        let mut bodies: Vec<Body> = Vec::new();
        for b in v.get("bodies").and_then(|x| x.as_array()).ok_or_else(|| format!("{path}: table has no bodies"))? {
            let f = |k: &str| b.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0) as f32;
            let kind = b.get("kind").and_then(|x| x.as_str()).unwrap_or("").to_string();
            if kind != "ball" && kind != "box" {
                return Err(format!("{path}: body {:?} has kind {kind:?} (ball, box)",
                    b.get("name").and_then(|x| x.as_str()).unwrap_or("")));
            }
            bodies.push(Body {
                name: b.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                kind,
                radius: f("radius"),
                hx: f("hx"),
                hy: f("hy"),
                fixed: b.get("fixed").and_then(|x| x.as_bool()).unwrap_or(false),
            });
        }
        if bodies.is_empty() { return Err(format!("{path}: table has no bodies")); }
        let mut steps: Vec<Vec<[f32; 3]>> = Vec::new();
        let rows = v.get("steps").and_then(|x| x.as_array()).ok_or_else(|| format!("{path}: table has no steps"))?;
        for (i, row) in rows.iter().enumerate() {
            let row = row.as_array().ok_or_else(|| format!("{path}: step {i} is not a list"))?;
            if row.len() != bodies.len() {
                return Err(format!("{path}: step {i} carries {} bodies, the table declares {}",
                    row.len(), bodies.len()));
            }
            let mut s: Vec<[f32; 3]> = Vec::with_capacity(row.len());
            for (j, p) in row.iter().enumerate() {
                let a = p.as_array().ok_or_else(|| format!("{path}: step {i} body {j} is not [x, y, angle]"))?;
                if a.len() != 3 {
                    return Err(format!("{path}: step {i} body {j} carries {} numbers, wants [x, y, angle]", a.len()));
                }
                let g = |k: usize| a[k].as_f64().unwrap_or(f64::NAN) as f32;
                let t = [g(0), g(1), g(2)];
                if !t.iter().all(|v| v.is_finite()) {
                    return Err(format!("{path}: step {i} body {j} is not a finite position"));
                }
                s.push(t);
            }
            steps.push(s);
        }
        if steps.is_empty() { return Err(format!("{path}: table has no steps")); }
        Ok(Table { path: path.to_string(), hz, px_per_m, bodies, steps })
    }

    /// The sample a shot's own clock lands on. `round(t * hz)` is the rule the bake uses to decide
    /// how many steps belong to an instant (docs/PHYSICS.md), so the renderer picks the instant the
    /// solver recorded. The last sample holds past the end rather than wrapping, and a frame before
    /// the table's start reads the first sample: both are clamped, never extrapolated.
    pub fn index(&self, t: f64) -> usize {
        if !(t > 0.0) { return 0; }
        let i = (t * self.hz).round();
        if !i.is_finite() || i < 0.0 { return 0; }
        (i as usize).min(self.steps.len() - 1)
    }
}

/// Draw the table at the shot's time. Stage coordinates: the caller has already applied the camera,
/// so all this does is map metres to stage pixels and paint.
pub fn draw(c: &mut Canvas, table: &Table, t: f64, at: (f32, f32), scale: f32, colour: &str) {
    let i = table.index(t);
    let k = table.px_per_m * scale;
    let base = hex(if colour.is_empty() { "#8ef0c8" } else { colour }, 1.0);
    let core = [0.030, 0.050, 0.090, 1.0];
    let glow = [base[0], base[1], base[2], 0.16];
    for (b, p) in table.bodies.iter().zip(table.steps[i].iter()) {
        let (x, y) = (at.0 + p[0] * k, at.1 - p[1] * k);
        // the solver's angle is a turn about +z, and the stage's y points down, so the sign flips
        let a = -p[2];
        c.save();
        c.translate(x, y);
        c.rotate(a);
        match b.kind.as_str() {
            "box" => {
                let (w, h) = (b.hx * k, b.hy * k);
                let path = Path::rrect(-w, -h, w * 2.0, h * 2.0, (w.min(h) * 0.18).max(1.0));
                c.fill(&path, &Paint::solid(core));
                // the halo, then the rim: two strokes, which is how the neon layer reads, and the rim
                // is the edge the eye follows when the body spins
                c.stroke(&path, (k * 0.030).max(2.0), &Paint::solid(glow));
                c.stroke(&path, (k * 0.011).max(1.0), &Paint::solid(base));
            }
            _ => {
                let r = b.radius * k;
                let path = Path::circle(0.0, 0.0, r);
                c.fill(&path, &Paint::solid(core));
                c.stroke(&path, (r * 0.10).max(2.0), &Paint::solid(glow));
                c.stroke(&path, (r * 0.038).max(1.0), &Paint::solid(base));
                // one spoke, so a rolling ball's spin is visible: a disc with no mark reads as a body
                // that never turns, which is the same mistake as a foot that never lands
                if !b.fixed && r > 3.0 {
                    let mut spoke = Path::new();
                    spoke.move_to(-r * 0.62, 0.0);
                    spoke.line_to(r * 0.62, 0.0);
                    c.stroke(&spoke, (r * 0.030).max(1.0), &Paint::solid([base[0], base[1], base[2], 0.55]));
                }
            }
        }
        c.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Table {
        // three steps, one ball moving 10 px a step in +x, one fixed box
        let text = r#"{
          "version": 1, "hz": 120, "pxPerM": 380, "seconds": 0.0166, "seed": 1,
          "bodies": [
            {"name": "ball", "kind": "ball", "radius": 0.1, "fixed": false},
            {"name": "slab", "kind": "box", "hx": 1.0, "hy": 0.1, "fixed": true}
          ],
          "steps": [
            [[0.0, 2.0, 0.0], [1.0, 0.0, 0.0]],
            [[0.026316, 1.99, 0.1], [1.0, 0.0, 0.0]],
            [[0.052632, 1.98, 0.2], [1.0, 0.0, 0.0]]
          ]
        }"#;
        Table::parse(text, "test").expect("the table parses")
    }

    #[test]
    fn the_sample_is_a_pure_function_of_the_time() {
        let t = table();
        let forward: Vec<usize> = (0..=10).map(|i| t.index(i as f64 / 480.0)).collect();
        let mut backward: Vec<usize> = (0..=10).rev().map(|i| t.index(i as f64 / 480.0)).collect();
        backward.reverse();
        assert_eq!(forward, backward, "reading the table backwards must give the same samples");
        // and a second read of the same instant gives the same sample, whatever was read before it
        assert_eq!(t.index(0.01), t.index(0.01));
        // before the start and past the end clamp to the ends instead of wrapping
        assert_eq!(t.index(-5.0), 0);
        assert_eq!(t.index(99.0), t.steps.len() - 1);
    }

    #[test]
    fn the_same_frame_drawn_twice_gives_the_same_pixels() {
        // draw() takes the table by reference, so it cannot carry state between frames; this is the
        // regression guard for that, and it is the render-side half of the determinism claim: a
        // reversed render has to land on the same picture, and the picture comes from here.
        let t = table();
        let paint = |time: f64| {
            let mut c = Canvas::new(320, 240);
            c.clear([0.0, 0.0, 0.0, 1.0]);
            draw(&mut c, &t, time, (100.0, 200.0), 1.0, "#ffd6a0");
            c
        };
        let a = paint(1.0 / 120.0);
        let b = paint(1.0 / 120.0);
        assert_eq!(a.pixels(), b.pixels(), "the same frame drawn twice must be the same bytes");
        // and two different instants must not be the same picture, or the test above proves nothing
        let c = paint(0.0);
        assert_ne!(a.pixels(), c.pixels(), "two different samples must differ");
    }

    #[test]
    fn a_table_that_does_not_match_its_own_body_count_is_refused() {
        let text = r#"{"version": 1, "hz": 120, "bodies": [{"name": "a", "kind": "ball", "radius": 0.1}],
                       "steps": [[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]]]}"#;
        let e = Table::parse(text, "test").unwrap_err();
        assert!(e.contains("carries 2 bodies"), "the error names the mismatch: {e}");
    }

    #[test]
    fn a_bare_name_resolves_under_films_physics() {
        assert_eq!(table_path("phys-proof"), "films/physics/phys-proof.table.json");
        assert_eq!(table_path("out/x.json"), "out/x.json");
    }
}
