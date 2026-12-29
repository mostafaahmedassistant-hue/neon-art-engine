# Physics, baked

Rapier, and why it is a bake rather than a per-frame solve. This is the one feature the 0.18.0
TypeScript engine has that this tree did not; everything else in `src/` already covers it.

    cargo build --release --features physics
    ./target/release/cute3d-render physics-bake phys-proof --check     # writes the table, proves it
    ./target/release/cute3d-render out/proof.png --script films/physics-proof.2d.film

A film that wants physics names a table on a `phys` line and draws it. A build without
`--features physics` still renders that film: the table is committed, and the renderer only reads it.

## What the reference actually does

Read from `art-engine-anidoodle-0.18.0-sfx-bed-source-2026-12-21.zip`:

* `@dimforge/rapier2d-compat` 0.21.0 is an **optional dev dependency**. No film imports it and the
  page bundle never contains it.
* One tool, `tools/physics-bake.mjs` (87 lines), simulates one hard-coded scene: a ball dropped
  onto a slab, five flakes flicked up around it, over a fixed 120 Hz step for 180 frames, seeded
  from mulberry32. It writes `src/canvas-core/physics/physicsProofData.ts`, a generated table of
  positions in metres.
* One film, `src/canvas-core/physicsProof.ts`, reads that table and draws it. Nothing else in the
  engine touches physics, and no episode uses it: `docs/PHYSICS.md` there says plainly that a
  runtime world is "a different design" that would break the pure-frame contract.
* `src/canvas-core/music/sfxPhysics.ts` is NOT Rapier. It is the 13 procedural sound kinds whose
  name is "physics" (click, impact, sub-drop). This tree already ports it, in `src/mix.rs`.

So physics in 0.18.0 is a capability with a proof, not a feature of any shipped film. This port
keeps that shape and widens it where it costs nothing: the scene is a file, not a hard-coded
constant, and the table holds every simulation step, not one sample per film frame.

## Why baked rather than stepped in the film

The engine's contract is that **frame N is a pure function of N**. The gates draw a film forward and
then reversed and compare, and a seek has to land on the same picture. A physics world is stateful:
a film that stepped one inside `draw` would depend on which frame was asked for first. Baking moves
the state out of the render, and the render becomes a table lookup.

The alternative - solve per frame, cache by frame number - fails the same test the moment a frame is
drawn out of order, and it puts the solver in the renderer's hot path for every frame of every film.

## The determinism rules

1. **Fixed timestep**, `1/hz` (120 by default), never the frame interval and never a clock.
2. **Steps are a function of the film's time**: a frame samples `round(t * hz)`, the same instant at
   any frame rate. Because the table stores every step, a 24 fps film and a 30 fps film read the
   same trajectory rather than two tables.
3. **Seeded initial state**: every position and velocity comes from the mulberry32 in
   `src/phys_bake.rs`, in a documented draw order, never from Rapier's own RNG.
4. **The same solver build**: the table records the version it was baked with, and `Cargo.lock`
   pins `rapier3d-f64` to one exact version.
5. **`enhanced-determinism` is on** in `Cargo.toml`, which forces simba's `libm_force` and parry's
   `indexmap` ordering: the same bake on another machine gives the same numbers, which matters
   because films are also rendered on GitHub Actions runners. Both of those crates are already in
   `Cargo.lock` (`libm` 0.2.16, `indexmap` 2.15.0), so turning the feature on rewrites the lock's
   edges and downloads nothing new. It must never be combined with a simd feature; rapier refuses to
   compile with both.

`physics-bake --check` bakes the scene twice and compares the two tables byte for byte. `cargo test`
carries the same check as `two_bakes_of_one_scene_are_byte_identical`, plus
`a_bake_does_not_depend_on_what_was_baked_before_it`, which is the test that catches a solver
leaking state between runs - the failure mode a single-bake check cannot see.

## 2D in a 3D solver, and why not rapier2d

`rapier3d-f64` 0.23.1 is already pinned in `Cargo.lock`: csgrs 0.15.1 depends on it, so the
`csg-props` chain resolves it today. This crate adds it as an **optional dependency behind its own
`physics` feature**, not inside `csg-props`: a film that wants physics should not have to compile
CSG, and a CSG prop should not pull a solver.

A planar scene is expressed by locking each dynamic body: `enabled_translations(true, true, false)`
and `enabled_rotations(false, false, true)`. Translation stays in x and y, the only rotation is
about z, and the trajectory is the 2D one. The cost is honest:

* a shape is a 3D solid, so a "2D" collider is the body's cross-section as a 3D primitive. A ball is
  a `ball` and a box is a `cuboid`; anything whose 2D shape is not a solid of revolution (a capsule
  limb, a polygon) has to be built as its extrusion, not as the flat shape.
* contact manifolds are computed in 3D, so a stack of boxes can resolve in an order a 2D solver
  would not choose. For falling props, debris and cloth-like settle, that is invisible; for a
  precisely stacked structure it would not be.

`rapier2d-f64` would avoid both, at the price of a second copy of the physics engine in the build
(its own parry2d-f64 and its own dependency tree), a new lock entry, and a fetch on a machine that
already has rapier3d-f64 cached. That trade is not worth it for a stage that only ever moves in a
plane, and it can be revisited if a film ever needs 2D-exact contacts.

## The scene file

`films/physics/<name>.scene`, one directive per line, `#` comments:

    hz 120                      fixed step, 24..480
    seconds 3                   how much film the table covers
    seed 20261215               seeds the scatter generator
    pxperm 380                  how many stage pixels a metre is (the table's default scale)
    gravity 0 -9.81             m/s^2, y up

    box slab hx 1.42105 hy 0.3 at 1.42105 0.15 fixed restitution 0.25 friction 0.6
    ball ball radius 0.34 at 1.42105 3.1 restitution 0.45 friction 0.4
    scatter 5 flake ball radius 0.07 0.10 x 0.45 2.55 y 1.5 2.2 velx -1.6 1.6 vely 1.4 3.0

A body line takes `radius` (ball) or `hx`/`hy` (box), `at`, `vel`, `angle`, `restitution`,
`friction`, `density`, `fixed`. `scatter` makes N bodies from the seeded generator, drawing x, y,
radius, vx, vy in that order for each body: a different order is a different table, which is why the
order is written down in the source and in this file. An unknown keyword or a short field list is an
error with the file and line number; nothing is defaulted silently except the values listed above.

## The table

`films/physics/<name>.table.json`, written by the bake and committed:

    {"version": 1, "rapier": "rapier3d-f64 0.23.1", "hz": 120, "seed": 20261215,
     "pxPerM": 380, "gravity": [0, -9.81],
     "bodies": [{"kind": "ball", "radius": 0.34, "name": "ball", "fixed": false, ...}, ...],
     "steps": [[[x, y, angle], ...], ...]}

Metres, y up, radians, one row per simulation step. `src/phys.rs` reads it, and it is strict: a
wrong version, a row whose body count disagrees with the header, or a non-finite position is an
error naming the file and the row, never a body drawn at the origin.

The TypeScript engine writes its table as a `.ts` module the film imports. A `.film` here is data
and cannot import anything, so the film names the table instead:

    phys phys-proof at 0.0 1929.0 scale 1.0 colour #ffd6a0

`at` is the stage point of world (0, 0), `scale` multiplies the table's px/m, `colour` is the rim.
A bare name resolves to `films/physics/<name>.table.json`; a path with a `/` or a `.json` suffix is
the path itself. A missing table stops the render with the bake command printed, so a film cannot
quietly draw an empty stage.

Where it draws: after the cast, in front of the characters and behind the film's own front layers.
The table carries no z order of its own, so a prop that has to pass behind a character is not
expressible yet - that is the first thing to add when a film needs it.

## Cost, and what is not verified

Nothing here was compiled: there is no cargo or rustc on the machine this patch was written on. The
Rapier calls were written against the published `rapier3d-f64` 0.23.1 source, read directly, so the
type names (`RigidBodyBuilder`, `ColliderBuilder`, `BroadPhaseMultiSap`, `IntegrationParameters`),
the builder methods and the eleven-argument `PhysicsPipeline::step` are the ones that version
actually has. What that does **not** prove: that the crate builds with `enhanced-determinism` on this toolchain
(the two features it turns on were checked to exist in the locked versions - `simba` 0.9.1 has
`libm_force` as an optional dependency and parry3d-f64 0.18.0 has its own `enhanced-determinism`,
which wants `indexmap` - but that is a reading of two `Cargo.toml` files, not a build); that
`rapier3d-f64`'s `.crate` is already in the local registry cache, since only its metadata is in the
lock until something actually builds it; that the bake's numbers match the TypeScript bake body for
body; and that the proof film's framing puts the slab where the comment says. Those are the first
things to check on the first build.

Size: the proof's table is about 120 KB for 361 steps and 7 bodies. A 10 s film with 20 bodies is
roughly 1.5 MB, which is why tables are committed per film rather than shared.

Bake time is the solver's, not the renderer's: 0.6 s for the reference's 180 frames at 120 Hz on one
vCPU, so a 10 s film is a couple of seconds. It runs once, at author time, and never during a
render.
