//! physics-bake: the solver, and nothing else.
//!
//! Rapier runs HERE, in the bake, and the film gets a table of positions. The two reasons are the
//! TypeScript engine's (`docs/PHYSICS.md` in the 0.18.0 source, `tools/physics-bake.mjs`):
//!
//!   1. The contract is that frame N is a pure function of N. A world stepped inside a draw would
//!      depend on which frame was drawn first: the gates draw forward and then reversed, and a seek
//!      must land on the same picture. Baking moves the state out of the render.
//!   2. The solver never enters a render. A build without `--features physics` still renders every
//!      film, because the table is committed and `src/phys.rs` only reads it.
//!
//! Determinism, the whole point, and every rule is a line in this file:
//!   - ONE fixed step, 1/hz (120 by default), never the frame interval and never a clock;
//!   - every initial condition comes from the seeded mulberry32 below, never from Rapier's own RNG;
//!   - the table records the solver version it was baked with, and Cargo.lock pins rapier3d-f64 to
//!     one exact version, so "the same build" is a fact about the lock file;
//!   - `enhanced-determinism` is on in Cargo.toml (simba's libm plus parry's deterministic
//!     ordering), which is what makes a bake on another machine give the same numbers.
//!
//! 2D or 3D: this is rapier3d-f64, the version csgrs already pins, with every body's z translation
//! and x/y rotation locked off. A planar scene then moves exactly as it would in a 2D solver, and
//! the build gains no second copy of the engine. See PHYSICS.md for what that costs.
//!
//!   cute3d-render physics-bake phys-proof            # bake films/physics/phys-proof.scene
//!   cute3d-render physics-bake phys-proof --check    # bake twice, compare, print the verdict

use rapier3d_f64::prelude::*;

/// One body the scene asks for.
#[derive(Clone, Debug)]
pub enum Kind { Ball { r: f64 }, Box { hx: f64, hy: f64 } }

#[derive(Clone, Debug)]
pub struct Spec {
    pub name: String,
    pub kind: Kind,
    pub at: (f64, f64),
    pub vel: (f64, f64),
    pub angle: f64,
    pub restitution: f64,
    pub friction: f64,
    pub density: f64,
    pub fixed: bool,
}

#[derive(Clone, Debug)]
pub struct Scene {
    pub name: String,
    pub hz: f64,
    pub seconds: f64,
    pub seed: u32,
    pub px_per_m: f64,
    pub gravity: (f64, f64),
    pub bodies: Vec<Spec>,
}

/// The bake's own generator: mulberry32, the same one the TypeScript bake uses, so a seed means the
/// same thing in both engines. Where it puts a body is the scene's business, not the generator's.
struct Rng(u32);

impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(1 | t);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        ((t ^ (t >> 14)) as f64) / 4294967296.0
    }
    fn in_range(&mut self, a: f64, b: f64) -> f64 { a + (b - a) * self.next() }
}

fn fnv(text: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

impl Scene {
    pub fn parse(text: &str, name: &str) -> Result<Scene, String> {
        let mut s = Scene {
            name: name.to_string(),
            hz: 120.0, seconds: 3.0, seed: 20261215, px_per_m: 380.0,
            gravity: (0.0, -9.81), bodies: Vec::new(),
        };
        // PASS 1, the header. The seed may be written after the scatter it governs, so the whole
        // header is read before a single body is placed: the table must not depend on line order.
        for (n, raw) in text.lines().enumerate() {
            let l = raw.trim();
            if l.is_empty() || l.starts_with('#') { continue; }
            let at = format!("{name}:{}", n + 1);
            let t: Vec<&str> = l.split_whitespace().collect();
            let num = |i: usize| -> Result<f64, String> {
                t.get(i).and_then(|v| v.parse::<f64>().ok())
                    .ok_or_else(|| format!("{at}: field {i} of {:?} is not a number", t[0]))
            };
            match t[0] {
                "hz" => { s.hz = num(1)?; if !(s.hz >= 24.0 && s.hz <= 480.0) { return Err(format!("{at}: hz {} is outside 24..480", s.hz)); } }
                "seconds" => { s.seconds = num(1)?; if !(s.seconds > 0.0 && s.seconds <= 600.0) { return Err(format!("{at}: seconds {} is outside 0..600", s.seconds)); } }
                "seed" => { s.seed = num(1)? as u32; }
                "pxperm" => { s.px_per_m = num(1)?; if !(s.px_per_m > 0.0) { return Err(format!("{at}: pxperm {} is not a size", s.px_per_m)); } }
                "gravity" => { s.gravity = (num(1)?, num(2)?); }
                "ball" | "box" | "scatter" => {}
                other => return Err(format!("{at}: {other:?} is not a physics scene line (hz, seconds, seed, pxperm, gravity, ball, box, scatter)")),
            }
        }
        // PASS 2, the bodies, in file order, out of the generator seeded above.
        let mut rng = Rng(s.seed);
        for (n, raw) in text.lines().enumerate() {
            let l = raw.trim();
            if l.is_empty() || l.starts_with('#') { continue; }
            let at = format!("{name}:{}", n + 1);
            let t: Vec<&str> = l.split_whitespace().collect();
            let num = |i: usize| -> Result<f64, String> {
                t.get(i).and_then(|v| v.parse::<f64>().ok())
                    .ok_or_else(|| format!("{at}: field {i} of {:?} is not a number", t[0]))
            };
            match t[0] {
                // ball <name> radius <r> at <x> <y> [vel <x> <y>] [angle <a>] [restitution <r>]
                // box  <name> hx <hx> hy <hy> at <x> <y> ...     [friction <f>] [density <d>] [fixed]
                "ball" | "box" => {
                    let bname = t.get(1).ok_or_else(|| format!("{at}: {} wants a body name", t[0]))?.to_string();
                    let mut sp = Spec { name: bname, kind: Kind::Ball { r: 0.0 }, at: (0.0, 0.0), vel: (0.0, 0.0),
                        angle: 0.0, restitution: 0.4, friction: 0.5, density: 1.0, fixed: false };
                    let mut i = 2;
                    while i < t.len() {
                        match t[i] {
                            "radius" => { sp.kind = Kind::Ball { r: num(i + 1)? }; i += 2; }
                            "hx" => {
                                let hx = num(i + 1)?;
                                if t.get(i + 2) != Some(&"hy") { return Err(format!("{at}: hx wants `hy <half height>` after it")); }
                                sp.kind = Kind::Box { hx, hy: num(i + 3)? };
                                i += 4;
                            }
                            "at" => { sp.at = (num(i + 1)?, num(i + 2)?); i += 3; }
                            "vel" => { sp.vel = (num(i + 1)?, num(i + 2)?); i += 3; }
                            "angle" => { sp.angle = num(i + 1)?; i += 2; }
                            "restitution" => { sp.restitution = num(i + 1)?; i += 2; }
                            "friction" => { sp.friction = num(i + 1)?; i += 2; }
                            "density" => { sp.density = num(i + 1)?; i += 2; }
                            "fixed" => { sp.fixed = true; i += 1; }
                            other => return Err(format!("{at}: {} does not take {other:?} (radius, hx/hy, at, vel, angle, restitution, friction, density, fixed)", t[0])),
                        }
                    }
                    match sp.kind {
                        Kind::Ball { r } if r <= 0.0 => return Err(format!("{at}: {} {:?} has no radius", t[0], sp.name)),
                        Kind::Box { hx, hy } if hx <= 0.0 || hy <= 0.0 => return Err(format!("{at}: {} {:?} has no half extents", t[0], sp.name)),
                        _ => {}
                    }
                    s.bodies.push(sp);
                }
                // scatter <n> <prefix> <ball|box> [radius <a> <b>] [x <a> <b>] [y <a> <b>]
                //         [velx <a> <b>] [vely <a> <b>] [restitution <r>]
                "scatter" => {
                    let n: usize = num(1)? as usize;
                    let prefix = t.get(2).ok_or_else(|| format!("{at}: scatter wants <count> <prefix> <ball|box>"))?.to_string();
                    let shape = t.get(3).copied().unwrap_or("");
                    if shape != "ball" && shape != "box" { return Err(format!("{at}: scatter is ball or box, not {shape:?}")); }
                    let (mut r0, mut r1) = (0.05, 0.10);
                    let (mut x0, mut x1) = (0.2, 2.6);
                    let (mut y0, mut y1) = (1.4, 2.2);
                    let (mut vx0, mut vx1) = (-1.6, 1.6);
                    let (mut vy0, mut vy1) = (1.4, 3.0);
                    let mut rest = 0.55;
                    let mut i = 4;
                    while i < t.len() {
                        match t[i] {
                            "radius" => { r0 = num(i + 1)?; r1 = num(i + 2)?; i += 3; }
                            "x" => { x0 = num(i + 1)?; x1 = num(i + 2)?; i += 3; }
                            "y" => { y0 = num(i + 1)?; y1 = num(i + 2)?; i += 3; }
                            "velx" => { vx0 = num(i + 1)?; vx1 = num(i + 2)?; i += 3; }
                            "vely" => { vy0 = num(i + 1)?; vy1 = num(i + 2)?; i += 3; }
                            "restitution" => { rest = num(i + 1)?; i += 2; }
                            other => return Err(format!("{at}: scatter does not take {other:?} (radius, x, y, velx, vely, restitution)")),
                        }
                    }
                    for k in 0..n {
                        // ONE fixed order of draws per body - x, y, radius, vx, vy - so a different
                        // order is a different table, and this line is the contract
                        let x = rng.in_range(x0, x1);
                        let y = rng.in_range(y0, y1);
                        let r = rng.in_range(r0, r1);
                        let vx = rng.in_range(vx0, vx1);
                        let vy = rng.in_range(vy0, vy1);
                        s.bodies.push(Spec {
                            name: format!("{prefix}{k}"),
                            kind: if shape == "ball" { Kind::Ball { r } } else { Kind::Box { hx: r, hy: r } },
                            at: (x, y), vel: (vx, vy), angle: 0.0,
                            restitution: rest, friction: 0.4, density: 1.0, fixed: false,
                        });
                    }
                }
                _ => {}
            }
        }
        if s.bodies.is_empty() { return Err(format!("{name}: the scene has no bodies")); }
        Ok(s)
    }
}

/// Bake the scene and return the table as JSON text. Pure: the same scene gives the same bytes.
pub fn bake(s: &Scene) -> String {
    let mut pipeline = PhysicsPipeline::new();
    let mut ip = IntegrationParameters::default();
    ip.dt = 1.0 / s.hz;
    let mut islands = IslandManager::new();
    let mut broad = BroadPhaseMultiSap::new();
    let mut narrow = NarrowPhase::new();
    let mut bodies = RigidBodySet::new();
    let mut colliders = ColliderSet::new();
    let mut ij = ImpulseJointSet::new();
    let mut mj = MultibodyJointSet::new();
    let mut ccd = CCDSolver::new();
    let gravity = Vector::new(s.gravity.0, s.gravity.1, 0.0);

    let mut handles: Vec<RigidBodyHandle> = Vec::with_capacity(s.bodies.len());
    for b in &s.bodies {
        // the builder is taken apart into named steps on purpose: a method call written directly on
        // an `if` or a `match` needs brackets around it, and this reads better than the brackets do
        let mut rb = if b.fixed { RigidBodyBuilder::fixed() } else { RigidBodyBuilder::dynamic() };
        rb = rb
            .translation(Vector::new(b.at.0, b.at.1, 0.0))
            .rotation(Vector::new(0.0, 0.0, b.angle))
            .linvel(Vector::new(b.vel.0, b.vel.1, 0.0))
            .angvel(Vector::new(0.0, 0.0, 0.0));
        if !b.fixed {
            // planar: no z translation, no x or y rotation, so a 3D solver gives a 2D trajectory
            rb = rb.enabled_translations(true, true, false).enabled_rotations(false, false, true);
        }
        let h = bodies.insert(rb);
        let mut col = match b.kind {
            Kind::Ball { r } => ColliderBuilder::ball(r),
            // the z half extent only has to be big enough that nothing slips past in z, which it
            // cannot, because every body's z is locked
            Kind::Box { hx, hy } => ColliderBuilder::cuboid(hx, hy, 0.5),
        };
        col = col.restitution(b.restitution).friction(b.friction).density(b.density);
        colliders.insert_with_parent(col, h, &mut bodies);
        handles.push(h);
    }

    let total = (s.seconds * s.hz).round().max(1.0) as usize;
    let mut rows: Vec<Vec<[f64; 3]>> = Vec::with_capacity(total + 1);
    for step in 0..=total {
        if step > 0 {
            pipeline.step(
                &gravity, &ip, &mut islands, &mut broad, &mut narrow,
                &mut bodies, &mut colliders, &mut ij, &mut mj, &mut ccd,
                None, &(), &(),
            );
        }
        let mut row = Vec::with_capacity(handles.len());
        for h in &handles {
            let rb = bodies.get(*h).expect("a body the bake inserted");
            let t = rb.translation();
            // the turn about +z, which is the only rotation a planar body can have
            let a = rb.rotation().euler_angles().2;
            row.push([t.x, t.y, a]);
        }
        rows.push(row);
    }
    to_json(s, &rows)
}

fn to_json(s: &Scene, rows: &[Vec<[f64; 3]>]) -> String {
    use std::fmt::Write as _;
    let mut o = String::with_capacity(rows.len() * s.bodies.len() * 32 + 512);
    o.push_str("{\n");
    o.push_str("  \"version\": 1,\n");
    o.push_str("  \"engine\": \"cute3d-render physics-bake\",\n");
    // a literal, because a dependency's version is not readable at runtime without a build script;
    // Cargo.toml pins the same version, and the two are checked by eye when the pin moves
    o.push_str("  \"rapier\": \"rapier3d-f64 0.23.1\",\n");
    let _ = writeln!(o, "  \"scene\": \"{}\",", s.name);
    let _ = writeln!(o, "  \"hz\": {},", s.hz);
    let _ = writeln!(o, "  \"seconds\": {},", s.seconds);
    let _ = writeln!(o, "  \"seed\": {},", s.seed);
    let _ = writeln!(o, "  \"pxPerM\": {},", s.px_per_m);
    let _ = writeln!(o, "  \"gravity\": [{:.5}, {:.5}],", s.gravity.0, s.gravity.1);
    o.push_str("  \"bodies\": [\n");
    for (i, b) in s.bodies.iter().enumerate() {
        let shape = match b.kind {
            Kind::Ball { r } => format!("\"kind\": \"ball\", \"radius\": {r:.5}"),
            Kind::Box { hx, hy } => format!("\"kind\": \"box\", \"hx\": {hx:.5}, \"hy\": {hy:.5}"),
        };
        let _ = writeln!(o, "    {{{}, \"name\": \"{}\", \"fixed\": {}, \"restitution\": {:.3}, \"friction\": {:.3}}}{}",
            shape, b.name, b.fixed, b.restitution, b.friction,
            if i + 1 == s.bodies.len() { "" } else { "," });
    }
    o.push_str("  ],\n");
    o.push_str("  \"steps\": [\n");
    for (i, row) in rows.iter().enumerate() {
        let mut line = String::with_capacity(row.len() * 28);
        line.push('[');
        for (j, p) in row.iter().enumerate() {
            if j > 0 { line.push_str(", "); }
            let _ = write!(line, "[{:.5}, {:.5}, {:.5}]", p[0], p[1], p[2]);
        }
        line.push(']');
        let _ = writeln!(o, "    {}{}", line, if i + 1 == rows.len() { "" } else { "," });
    }
    o.push_str("  ]\n}\n");
    o
}

fn scene_path(name: &str) -> String {
    if name.contains('/') || name.ends_with(".scene") { name.to_string() }
    else { format!("films/physics/{name}.scene") }
}

fn table_path(name: &str) -> String {
    if name.contains('/') || name.ends_with(".json") { name.to_string() }
    else { format!("films/physics/{name}.table.json") }
}

pub fn run(args: &[String]) -> i32 {
    let mut scene = String::new();
    let mut out: Option<String> = None;
    let mut check = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--out" => { out = args.get(i + 1).cloned(); i += 2; }
            "--check" => { check = true; i += 1; }
            "--help" | "-h" => {
                println!("physics-bake <scene> [--out PATH] [--check]\n\n  <scene>  a name under films/physics/, or a path\n  --out    where the table goes (default films/physics/<scene>.table.json)\n  --check  bake twice and compare the two tables byte for byte");
                return 0;
            }
            a if !a.starts_with('-') => { scene = a.to_string(); i += 1; }
            a => { eprintln!("physics-bake: unknown flag {a:?}"); return 2; }
        }
    }
    if scene.is_empty() { eprintln!("physics-bake: name a scene (physics-bake <scene> [--out PATH] [--check])"); return 2; }
    let src = scene_path(&scene);
    let text = match std::fs::read_to_string(&src) {
        Ok(v) => v,
        Err(e) => { eprintln!("physics-bake: {src}: {e}"); return 2; }
    };
    let s = match Scene::parse(&text, &scene) {
        Ok(v) => v,
        Err(e) => { eprintln!("physics-bake: {e}"); return 2; }
    };
    let dst = out.unwrap_or_else(|| table_path(&scene));
    let a = bake(&s);
    let moving = s.bodies.iter().filter(|b| !b.fixed).count();
    if check {
        // a second bake of the same scene, in the same process: a solver that leaks state between
        // runs shows up here as two different tables
        let b = bake(&s);
        println!("bake 1 fnv {:016x}\nbake 2 fnv {:016x}", fnv(&a), fnv(&b));
        if a != b {
            eprintln!("NOT DETERMINISTIC: the two bakes differ, so a frame is not a function of its number");
            return 1;
        }
        println!("DETERMINISTIC: two bakes are byte-identical");
    }
    if let Err(e) = std::fs::write(&dst, &a) {
        eprintln!("physics-bake: {dst}: {e}");
        return 2;
    }
    let steps = (s.seconds * s.hz).round().max(1.0) as usize + 1;
    println!("physics-bake {scene}: {} bodies ({moving} moving), {steps} steps at {} Hz ({} s)",
        s.bodies.len(), s.hz, s.seconds);
    println!("wrote {dst} ({} bytes, fnv {:016x})", a.len(), fnv(&a));
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCENE: &str = "\
hz 120
seconds 1.5
seed 7
pxperm 380
box slab hx 1.0 hy 0.1 at 1.0 0.0 fixed restitution 0.2
ball drop radius 0.15 at 1.0 1.2 restitution 0.4
scatter 2 flake ball radius 0.05 0.06 x 0.4 1.6 y 1.4 1.6 velx -0.5 0.5 vely 1.0 1.5
";

    fn scene() -> Scene { Scene::parse(SCENE, "test").expect("the scene parses") }

    #[test]
    fn two_bakes_of_one_scene_are_byte_identical() {
        let s = scene();
        assert_eq!(bake(&s), bake(&s), "a second bake must not differ from the first");
    }

    #[test]
    fn a_bake_does_not_depend_on_what_was_baked_before_it() {
        let s = scene();
        let other = Scene::parse(&SCENE.replace("1.2", "1.7"), "test").expect("the other scene parses");
        let a = bake(&s);
        let _ = bake(&other);
        let b = bake(&s);
        assert_eq!(a, b, "baking another scene in between must not move this one");
    }

    #[test]
    fn the_seed_is_load_bearing() {
        let a = bake(&scene());
        let b = bake(&Scene::parse(&SCENE.replace("seed 7", "seed 8"), "test").expect("parses"));
        assert_ne!(a, b, "a different seed must place the scatter differently");
    }

    #[test]
    fn the_dropped_ball_falls_and_then_rests_on_the_slab() {
        let text = bake(&scene());
        let v: serde_json::Value = serde_json::from_str(&text).expect("the bake is JSON");
        let steps = v["steps"].as_array().expect("steps");
        let ys: Vec<f64> = steps.iter().map(|r| r[1][1].as_f64().unwrap()).collect();
        assert!(ys[0] > ys[1], "the ball starts above the slab and moves down: {} then {}", ys[0], ys[1]);
        let last = *ys.last().unwrap();
        // the slab's top face is y = 0.1, so a 0.15 ball at rest sits at 0.25. This is a resting
        // height, not a penetration test: the solver's slop moves it by a few millimetres.
        assert!(last > 0.18 && last < 0.45, "the ball ends up on the slab at {last}, wants about 0.25");
    }

    #[test]
    fn a_scene_line_that_does_not_exist_is_refused_with_its_line_number() {
        let e = Scene::parse("ball a radius 0.1\nwobble 3\n", "test").unwrap_err();
        assert!(e.contains("test:2"), "the error names the line: {e}");
    }
}
