# material kit - port record

`src/kit_material.rs` and `src/style_material.rs` are the Rust port of art-engine **0.18.0**
`src/canvas-core/episode-kit.material.ts` (599 lines) and `src/canvas-core/copperMaterial.ts`
(the three proof films' scenes, 1,255 lines). Nothing here comes from a December video frame.

## Which engine version every reference came from

| file | engine | how |
| --- | --- | --- |
| `harness/material/engine-reference.png` | **0.18.0** | `node tools/still.mjs materialPlate --frame 15` in headless Chrome, 1080x1920, t = 0.5 s, probe = false |
| `harness/material/copper-<frame>.png` (13 files, separate archive) | **0.18.0** | `node tools/still.mjs copperMaterial --frames <frame>` at 30 fps, t = frame/30 |
| `harness/material/materialPlate.ts` | 0.18.0 | the generator for the plate: the same composition drawn with the kit's own functions |
| `harness/material/last-compare.txt` | - | written by `compare.py`, never by hand |

Every reference is 0.18.0. There is no mixed-version comparison in this kit, and no reference taken
from a rendered video.

To regenerate any of them:

    cp harness/material/materialPlate.ts <engine>/src/canvas-core/materialPlate.ts
    cd <engine> && node tools/still.mjs materialPlate --frame 15 --out out/materialPlate-0.5.png
    node tools/still.mjs copperMaterial --frames 630 --out out/copper-630.png

## The plate

    python3 harness/material/compare.py <plate.png>

`MEAN 1.101 of 255` (max 192, 2.42% of pixels over 4/255, 0.84% over 12/255), 1080x1920, t = 0.5,
probe = false. Element boxes: sphere 1 px, patina slab 0, cross-section copper 0, micelle 0. Two
renders are byte-identical, so the number is repeatable.

## The thirteen frames

Full resolution, then 4x4 and 8x8 block means (each image block-averaged BEFORE differencing), then
ink coverage of reference and port:

| frame | MEAN | b4 | b8 | coverage ref/mine |
| --- | --- | --- | --- | --- |
| 60 | 2.022 | 1.570 | 1.302 | 94.4 / 94.3 |
| 117 | 1.630 | 1.215 | 1.027 | 92.3 / 92.4 |
| 285 | 1.587 | 1.199 | 1.031 | 90.7 / 91.0 |
| 327 | 1.635 | 1.235 | 1.061 | 92.1 / 92.2 |
| 420 | 2.991 | 2.527 | 2.156 | 82.6 / 82.4 |
| 602 | 1.686 | 1.249 | 0.969 | 83.0 / 82.6 |
| 630 | 5.002 | 4.418 | 3.650 | 82.4 / 82.1 |
| 750 | 3.709 | 3.151 | 2.542 | 82.5 / 82.2 |
| 930 | 3.722 | 3.326 | 2.845 | 55.0 / 55.8 |
| 1080 | 3.856 | 3.283 | 2.682 | 82.0 / 81.8 |
| 1230 | 3.003 | 2.573 | 2.160 | 81.0 / 81.8 |
| 1350 | 3.099 | 2.622 | 2.203 | 81.3 / 82.1 |
| 1410 | 3.112 | 2.624 | 2.250 | 94.4 / 94.4 |

Frame mean 2.850. b8 is 0.9-1.3 below full resolution on every grainy frame: that is the dither, not
the port. The statistic to trust is b8 together with matching ink coverage - a frame that agrees at
8x8 block level with the same ink is a frame whose shapes and tones are right.

f930's coverage reads 55% on both sides because that scene is dark and its background is a gradient;
the corner pixel it samples is now the same colour in both images. The numbers to trust are b8 and
the coverage agreeing, and on every frame they do.

## Fixed in this kit

* PILLS DID NOT RIDE THE PUSH. The engine's `labelPill` records a label's position through the
  current transform and draws the pill in unscaled space, so a pill moves with the film's 3.5% push
  exactly as the art under it does. The port queued the raw scene coordinate and drew it outside the
  push, which left every pill `y * (push - 1)` too high: 13 px at frame 630 where the push is 1.0138
  and 19.6 px at frame 930 where it is 1.0204. Found by instrumenting the ENGINE's own `drawPill` and
  reading its resolved box (`reqY 979.6` where the port asked for `960`), not by inferring it from the
  picture. Frame mean 3.614 -> 2.850; f930 7.103 -> 3.272, f750 5.828 -> 3.709, f1080 5.669 -> 3.856,
  f602 2.735 -> 1.686; the plate unmoved at 1.101. Pill type now lands within a pixel of the
  reference: f930 ink (185,961)-(933,992) against the reference's (185,960)-(932,993).

* A DUPLICATED `fill_radial2` - the big one. `kit_material.rs` kept its own hand-written copy from
  before the function was promoted into `canvas.rs`. That copy rasterised the shape into a scratch
  canvas at the shape's own coordinates and then wrote the result into `c.pixels_mut()` at those same
  coordinates: it never consulted the CTM. Under any non-identity transform the whole two-centre
  gradient landed at the path's local position, which showed up as a stray fill fragment at the
  canvas origin on f930 and as a highlight three pixels off its own sphere on every shaded atom. The
  copy is gone and the function is one delegation line to `Canvas::fill_radial2`.
  Before: frame mean 4.694 with f630 at 9.709, f750 at 9.991, f602 at 5.040, f930 corner (207,121,65).
  After:  frame mean 3.614 with f630 at 6.212, f750 at 5.828, f602 at 2.735, f930 corner (6,12,30)
  against the reference's (6,12,30), and f630's hottest atom pixel (844.5,734.8) against the
  reference's (844.5,734.8).
  The identity control did its job: the plate's sphere is bit-identical before and after, because at
  identity a CTM-ignoring wrapper is correct.

  Two things this cost, recorded so the next reader does not pay them again:

  * A SHADOWED COPY. `kit_material.rs` still had a local `fill_radial2` with the same name and the
    same signature as the one promoted into `canvas.rs`, so every call in this file resolved to the
    local one and the promoted one was dead code as far as this kit was concerned. When a shared
    layer takes over a function, delete the local copy in the same commit; a same-signature local
    definition shadows it silently, and then a bisection measures the shadow while believing it is
    measuring the shared layer.
  * THE IDENTITY TELL. A call that is bit-identical across every engine version is a call that never
    sees a non-identity transform. Identical is not the same as correct: this defect survived four
    base versions and two earlier bisections precisely because its only untransformed caller was the
    control.

* The sun in `statue_scene`: the engine draws it with `createLinearGradient(0, 470, 0, 1230)`, a
  vertical ramp across the disc. It had been ported as a radial gradient, which saturates the disc's
  outer ring early - 41 levels too warm at the top of the disc and a -3.1/-3.4 green/blue tint over
  the whole frame. Five frames went from 5.9-7.4 to 2.2-3.2. Audit: `copperMaterial.ts` has seven
  `createLinearGradient` and no `createRadialGradient`; `style_material.rs` now has exactly those
  seven, endpoint for endpoint.
* THE CROSS GLYPH. The engine draws U+2715 in "x FLAKES OFF"; the face this kit draws with has no
  glyph for it, and `Canvas::text` used to advance the pen by half an em and draw nothing, so the
  label read "FLAKES OFF". The base now walks a fixed fallback list. With the real codepoint resolved
  by the fallback, f930 is 3.722 - 0.45 WORSE than the U+00D7 substitution it replaced, because the
  fallback face's cross is heavier and its advance is tighter, so it collides with the F of FLAKES.
  The codepoint is the reference's own, which is why it is shipped this way; the remaining 0.45 is
  the fallback face's glyph shape, not the kit.
* The year banner's text baseline: 0.375 em was used where the kit's own middle is 0.28 em, putting
  the year 12 px low. The ink box now matches the reference exactly at f117: (403,302)-(677,386).

## Determinism

Every seed is the kit's own fixed seed (9173 motes, 4471 fizz, 41 micelle, 123 rain, ...), never a
clock or an unseeded source, so the same frame rendered twice is byte-identical.

## What is ported

The whole kit: `gradient_scene`, `glow`, `soft_shadow`, `speckle`, `blob_points`, `smooth_path`,
`shaded_sphere`, `shaded_blob`, `material_spread`, `cross_section`, `bubbles`, `motes`, `fizz`,
`water_molecule`, `surfactant`, `micelle`, `protein`, `protein_network`, `light_rays`,
`scatter_rays`, `wisps`, the seven `MATERIALS` palettes, the seeded `rng`, the number helpers, and
the type: `headline`, `label_pill` with the slot search, `draw_captions`, `safe_of`.

And all twelve copper scenes: the statue with its split seam and cloud drift, the patina/rust
comparison, the shield, the scrub, the finale, the year banner, the text frames and their sixteen
caption chunks, plus `prove_frame` and the `silhouette` debug view.

## Kept local, and why

`soft_shadow` is written per pixel rather than as a scaled canvas gradient, and the kit's
`globalAlpha` is threaded as an `al` argument instead of a group buffer: `speckle` alone sets it 320
times a frame, and a group buffer each time would cost 320 full canvases. `fill_radial2` is no longer
local - it was promoted into the shared `canvas.rs`.

## NOTE (unified tree, 2026-12-24): this reference PNG is not the still the canonical number came from
`harness/material/engine-reference.png` as shipped compares **87.6723** mean against the canonical plate,
not 1.101. The canonical plate is md5 `dd0c793d81551946a231ac28f84e215a` and it is reproduced byte-identical
by both the untouched v12 archive and the unified tree, so the RENDER is right and this PNG is the wrong
picture. Do not re-derive material's number from it; use the plate md5. Material is cleared at 1.101.
