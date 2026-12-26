# CSG props (csgrs)

csgrs =0.15.1 (MIT, pinned; API breaks often - do not bump blindly), behind
feature `csg-props`, CPU only, no GPU. Module: `src/props_csg.rs`.

Build: `cargo build --release --features csg-props`
Make a prop: `./target/release/cute3d-render make-prop <crate|chair|car> <out.glb>`

Primitives (cube/cylinder), booleans (difference: crate hollow, car nose
notch; union available), extrude (car cabin from a 2D side profile),
per-polygon colour metadata -> own GLB writer (one material per colour,
Y-up conversion from csgrs Z-up).

Note: parts are concatenated, not boolean-unioned - csgrs union on
merely-touching faces eats geometry (found in proof render, chair back /
car wheels vanished). Overlapping solids render correctly as-is.
