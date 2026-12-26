# Kit references: where each still came from

Every reference in this folder was rendered **on 2026-12-24 from the engine's own 0.18.0
TypeScript**, not taken from a December still or a video frame. The December stills and videos on
the Drive were rendered 7-14 December, before the engine moved to 0.18.0 on 21 December, so a number
measured against one of them measures the wrong picture.

Engine source: `art-engine-anidoodle-0.18.0-sfx-bed-source-2026-12-21.zip`
(Drive id `1UcQRpSrsQY-RrB7EfuqGb7Xjza2wZthf`), the `src/canvas-core` tree inside it.

| kit | reference | engine version | drawn by | size | t | probe |
| --- | --- | --- | --- | --- | --- | --- |
| charcoal | `charcoal/engine-reference.png` | 0.18.0 (2026-12-21 zip) | `charcoal/plate.ts` -> `charcoalErasureKit.ts` | 720x1280 | 0.5 | off |
| colouredpencil | `colouredpencil/engine-reference.png` | 0.18.0 | `colouredpencil/plate.ts` -> `colouredPencilKit.ts` via its own `replay` | 720x1280 | 0.5 | off |
| scratchboard | `scratchboard/engine-reference.png` | 0.18.0 | `scratchboard/plate.ts` -> `scratchboardKit.ts` fields, cut by the plate | 720x1280 | 0.5 | off |
| woodcut | `woodcut/engine-reference.png` | 0.18.0 | `woodcut/plate.ts` -> `woodcutKit.ts` | 720x1280 | 0.5 | off |
| stipple | `stipple/engine-reference.png` | 0.18.0 | `stipple/plate.ts` -> `stippleKit.ts` tone raster, cut by the plate | 720x1280 | 0.5 | off |
| sumieE | `sumieE/engine-reference.png` | 0.18.0 | `sumieE/plate.ts` -> `sumiEKit.ts` brush() | 720x1280 | 0.5 | off |
| dreamglaze | `dreamglaze/engine-reference.png` | 0.18.0 | `dreamglaze/plate.ts` -> `dreamGlazeKit.ts` raise/paintForms/sunlight/surface | 720x1280 | 0.5 | off |

## How to rebuild one

    ESBUILD_BIN=<esbuild> node harness/build-reference.mjs <kit> <path to 0.18.0 src/canvas-core>
    <renderer> --kit <kit> --size 720x1280 --t 0.5 out.png
    python3 harness/measure.py harness/<kit>/engine-reference.png out.png

`build-reference.mjs` copies the engine files the plate imports next to the plate in
`.tmp/ref/<kit>/`, bundles with esbuild, and shoots the page in headless Chrome at 720x1280 with
`--force-device-scale-factor=1`. The plate source in this folder is the composition both sides
draw: it is what makes the number mean "the port matches the kit" instead of "two pictures differ".

## What the number is

`harness/measure.py` prints the mean absolute difference per channel over 0..255, the max, and how
much of the frame is more than 2/255 off. The comparison point is the generator's: PLATE_T = 0.5,
PLATE_PROBE = false, 720x1280, and each plate is rendered twice and must come out byte-identical.


## Numbers

Measured on the v7 base (`art-engine-kits-2026-12-24-v7`), 720x1280, t = 0.5, probe off, against the
0.18.0 references above. `last-compare.txt` in each kit folder is written by `measure.py` at the
moment of measurement and names the tree; do not edit it by hand.

| kit | mean | max | b8 | ink ref / plate |
| --- | --- | --- | --- | --- |
| charcoal | 0.259 | 176 | 0.208 | 95.3 / 95.3% |
| colouredpencil | 0.192 | 127 | 0.096 | 49.2 / 49.0% |
| scratchboard | 1.047 | 46 | 0.470 | 36.9 / 35.3% |
| stipple | 0.385 | 48 | 0.101 | 6.6 / 6.1% |
| sumieE | 0.129 | 43 | 0.076 | 8.7 / 8.8% |
| woodcut | 0.247 | 39 | 0.169 | 83.1 / 83.0% |
| dreamglaze | 0.932 | 8 | 0.826 | 99.3 / 99.5% |

The reference and the plate must cover the same size, the same time and the same plan. A number taken
across two different frame ranges is incomparable rather than wrong, and an incomparable number sends
you hunting a defect that does not exist.
