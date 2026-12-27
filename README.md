# Neon Art Engine

A code-drawn 2D/3D short-film art engine in Rust (`cute3d-render`, wgpu), with a neon
character system: 60 faceless character models, fitted recolorable clothes, neon
backgrounds, ISSEN effects, and CSG 3D props.

## Build & run

```bash
cargo build --release
cargo test --release
```

Linux note: rendering needs Mesa/OpenGL or Vulkan drivers installed.

### CSG props (optional feature)

```bash
cargo build --release --features csg-props
./target/release/cute3d-render make-prop <crate|chair|car> <out.glb>
```

`csgrs` (MIT, pinned `=0.15.1`) is CPU-only, no GPU. See `CSG-PROPS.md`.

## What's inside

- `src/` — engine: cute3d 3D style, 2D anime style (`style_2d.rs`, `art2d_*.rs`),
  ISSEN effects (aura/beam/clash/slash/fighter), captions, film checks, props.
- `assets2d/models/` — 60 neon character models, **faceless**, transparent PNG parts
  with `model.json` (z-order, pivots, bbox). Parts are completed under covering parts
  so nothing is missing during movement.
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

`HANDOFF-NOTES.md`, `ISSEN-USAGE.md`, `MODELS.md`, `WARDROBE.md`, `CSG-PROPS.md`,
`ANIME-STACK.md`, `GATES.md`, `STATE.md`.

## License / credits

Backgrounds are CC0 (credited above). Clothes templates are original, MIT.
Engine code and generated neon art: see repository owner for terms before
commercial use.
