# Neon Art Engine

A code-drawn 2D/3D short-film art engine in Rust (`cute3d-render`, wgpu), with a neon
character system: 60 faceless character models, fitted recolorable clothes, neon
backgrounds, ISSEN effects, and CSG 3D props.

This is the **2026-12-29 patched copy**: the one-build patch plus baked physics
(Rapier, feature `physics`), with the 60 solo-generated neon models and the
preferred models-sheet background. See `PHYSICS.md` and `MODELS.md`.

## Build & run

Run everything from the repository root — asset paths are relative to it.
`ffmpeg`/`ffprobe` on PATH are needed for encode/check/mix steps; drawing
frames does not need them.

```bash
cargo build --release --features physics
cargo test --release --features physics
```

Linux note: rendering needs Mesa/OpenGL or Vulkan drivers installed
(`tools/install-mesa.sh` in the workspace reinstalls Mesa after a VM swap;
on a fresh machine install your distro's Mesa/OpenGL or Vulkan drivers).

### Baked physics

Physics is baked once into a table; the renderer only reads the table, so a
build without `--features physics` still renders physics films.

```bash
cargo build --release --features physics
./target/release/cute3d-render physics-bake phys-proof --check
./target/release/cute3d-render out/proof.png --script films/physics-proof.2d.film
```

`physics-bake --check` bakes twice and compares the tables byte for byte
(deterministic). Proof films: `films/physics-proof.2d.film`,
`films/walk-probe.2d.film`, `films/models-sheet.2d.film`,
`films/solo-empty-proof.2d.film`. Details in `PHYSICS.md`.

### CSG props (optional feature)

```bash
cargo build --release --features csg-props
./target/release/cute3d-render make-prop <crate|chair|car> <out.glb>
```

`csgrs` (MIT, pinned `=0.15.1`) is CPU-only, no GPU. See `CSG-PROPS.md`.

## What's inside

- `src/` — engine: cute3d 3D style, 2D anime style (`style_2d.rs`, `art2d_*.rs`),
  ISSEN effects (aura/beam/clash/slash/fighter), captions, film checks, props.
- `assets2d/models/` — 60 faceless neon models, each generated solo (one
  character per image on a plain white empty background, 2026-12-29) and
  flood-cut to clean alpha by `tools/cut_solo_models.py`; pivots come from
  each silhouette, arms are capsule-cut layers. `bg empty` renders models
  on a truly empty background (no sky/city/street/foreground).
- `assets2d/backgrounds/models-sheet.jpg` — the preferred 60-model sheet,
  usable in any 2D film as `bg models_sheet` (shown whole, undistorted).
  Proof film: `films/models-sheet.2d.film`.
- `assets2d/backgrounds/` — 6 neon-stylized backgrounds. Source:
  open-era/OpenAssets, **CC0 1.0** (see `assets2d/CREDITS.md` and the license file
  in `assets2d/backgrounds/`). Modifiable size/crop/tint.
- `assets2d/clothes/` + `wardrobe-all/` — all clothes in one place: duelist outfits
  extracted from the original red/blue art as **black base** (recolor any color),
  6 parametric SVG templates (hoodie, jacket, dress, robe, armor, suit), fitted
  garment layers, and every model's cloth part. Fitted clothes are worn ON the
  character: garment from torso/hips extents, sleeves follow arm pivots.
  See `WARDROBE.md` and `wardrobe-all/README.md`.
- `tools/` — wardrobe renderer, anime helpers (character color-consistency check,
  frame smoothing, line-art palette coloring; see `ANIME-STACK.md`), checks.
- `films/`, `styles/`, `examples/` — sample `.film` scenes and styles.

## Docs

`HANDOFF-NOTES.md`, `ISSEN-USAGE.md`, `MODELS.md`, `PHYSICS.md`, `WARDROBE.md`,
`CSG-PROPS.md`, `ANIME-STACK.md`, `GATES.md`, `STATE.md`.

## License / credits

Backgrounds are CC0 (credited above). Clothes templates are original, MIT.
Engine code and generated neon art: see repository owner for terms before
commercial use.
