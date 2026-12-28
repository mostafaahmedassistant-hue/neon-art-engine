# The pre-render gates, as subcommands of the renderer

`check.py`, `visibility_gate.py` and `style_gate.py` used to run in a browser: they had
no renderer, so they inferred the frame from the DOM (hide an object, screenshot the
canvas twice, diff, read `getBoundingClientRect`). The renderer now measures the frame
it actually produced. Same rules, same thresholds where a threshold existed; the
measurements are pixel counts, world-space gaps and rendered colours.

    cute3d-render <out.png> gate [suites] [--checks PATH] [--json] [--t S] [--out DIR] [--inject NAME]
    cute3d-render <out.png> gate selftest

    suites: visibility occlusion ground loop style text   (default and `check` = all)
    --checks  a story dir (checks.json + check_config.json) or a checks.json path
    --out     writes gate_beauty.png, gate_frame.png, gate_ids.png (the actor-ID buffer)
    --inject  off-frame | floating | sunk | occluder | motion  (deliberate breakage)

Exit status 0 when no error-severity rule failed, 1 otherwise. `--json` prints the whole
report as one object: `{pass, rules:[{suite,rule,subject,pass,severity,detail}], approximate, notes}`.

## How it renders

The gates own a second renderer instance in `src/gates.rs`: the same `WGSL`, the same
mesh generators, the same `orient()` winding fix and the same light values as `main()`
(mirrored, because `main()` keeps them in local scope). Three passes:

* **beauty** — the production frame, and the same scene rendered without one actor.
* **actor/node ID buffer** — every node a flat unique colour, no lighting, no shadow,
  depth-tested: the front-most node per pixel. This is what gives per-actor pixel
  counts, screen bounding boxes, the face zone, and the difference between *off-frame*
  (no pixels even alone), *hidden behind another actor* (pixels alone, none visible)
  and *partly covered* (visible vs unoccluded counts).
* **overlay** — `cute3d_text` rebuilt from the same inputs `main()` gives it, composited
  the same way.

**Self-check.** The gate's frame is compared with the frame `main()` wrote. On every
harness scene it differs in **0 of 921600 pixels** (`frame_match`), and the rebuilt
overlay ink matches what production painted at **IoU 1.000** (`overlay_iou`). If either
drifts, the gate says so rather than measuring the wrong frame.

## Rules

| rule | what it measures | pass | source |
| --- | --- | --- | --- |
| `visibility` | percent of frame that changes when the actor is hidden (PIL-601 luma of the RGB difference > 12, the Python metric) | >= `min` (default 0.5%) | check.py / visibility_gate.py |
| `face_zone` | percent of the face zone that changes when the actor is hidden | >= 35% | check.py |
| `occluder` | pixels of the face zone where another actor is *in front* (ID buffer + the actor's unoccluded buffer), and the frame diff against the same frame rendered without that occluder | < 25% | new (stricter than testing colours in a rect) |
| `caption` | overlay ink over the face zone | <= 25% | check.py (rect overlap -> pixels) |
| `ground` | lowest mesh vertex transformed to world space, reported in **mm** from the ground plane | within `groundTol` (0.35 world units, the Python tolerance) | check.py |
| `interpenetration` | bbox overlap volume / smaller volume, among gated actors | <= 45% unless declared `touch` | check.py |
| `loop` | percent of frame differing between t=0 and t=duration | <= `loopMaxDiff` (6%) only when `loop: true`; else INFO | check.py |
| `palette` | each node's rendered pixels vs its declared colour: hue for saturated colours, saturation for near-greys, exact RGB for unlit nodes in blocky mode | hue delta <= 25 deg (error above 60), saturation < 0.40 for greys | replaces style_gate.py's source-contract palette check |
| `proportions` | per-actor screen bbox from the ID buffer: height/width as a fraction of frame, head band vs body width | reported; fails only against a declared `heightFrac` range | style_gate.py, reinterpreted |
| `text` clip/overflow/overlap/safe_zone | the text crate's own metrics (`cute3d_text::evaluate`) | as the crate defines | check.py text rules |
| `contrast` | mean luminance of the pixels **actually behind** each glyph run, fill and outline measured apart | >= 3.0:1 (error below 2.0) | new: the DOM version cannot see this |
| `frame_match`, `overlay_iou` | the gate's frame vs the production frame | identical / IoU >= 0.9 | new |

The hook is white text with a 3 px blue stroke, so its fill contrast is ~1.7:1 and its
outline ~4.3:1; the rule reports both and passes on the outline, which is what a viewer
reads. That is a measured number, not a pass/fail guess.

## Parity with the Python gate, same scene, same failure

Headless Chrome (`/usr/bin/google-chrome`), the engine's own `check.py`, a harness
`scene.js` given `window.__actors`/`window.__stage`, against the Rust gate on the
blocky1 scene:

| case | Python | Rust |
| --- | --- | --- |
| clean scene | CHECK PASS; visibility 21.16%, face 79% uncovered, ground y=0.00, loop 0.0% | CHECK PASS; visibility 23.55%, face 78% uncovered, ground +0 mm, loop 0.0% |
| character moved off-frame (x=12) | FAIL visibility 0.00% | FAIL visibility 0.00% (ID buffer: no pixels even alone) |
| character raised 1.5 | FAIL ground "bottom y=1.50 floating 1.50 above ground" | FAIL ground "+1500 mm from the ground plane (floating)" |

Same failures, same thresholds. The residual 21.16 vs 23.55 and 79 vs 78 are rasteriser
differences (swiftshader in the browser vs llvmpipe here) and the browser's canvas
screenshot vs the readback.

## Harness scenes (blocky1..8, paper1, chibi)

    CUTE3D_BLOCKY=1                     CHECK PASS (25 rules)
    CUTE3D_BLOCKY=1 CUTE3D_BLOCKY2=1    CHECK PASS (27)
    CUTE3D_BLOCKY=1 CUTE3D_WALK=0.35    CHECK PASS (25)
    CUTE3D_BLOCKY=1 CUTE3D_CAM=1        CHECK PASS (25)
    CUTE3D_BLOCKY=1 CUTE3D_WORDS=1 T=.5 CHECK PASS (29)
    CUTE3D_PAPER=1                      CHECK PASS (42)
    chibi (default)                     CHECK PASS (74)
    CUTE3D_BLOCKY=1 CUTE3D_SIT=1        FAIL ground: subject lowest vertex y=0.7500 -> +750 mm (the sit pose has no seat)
    CUTE3D_BLOCKY=1 CUTE3D_SET=1        FAIL visibility: actor2 (the tree, placed at x=4.0) has no pixels at all

Both failures are real and visible in the frames: the sitting character floats with its
shadow far below, and the set scene crops the house at the left edge and the character
at the right while the tree is entirely out of frame. Neither is a port regression: the
port's set frame matches the engine's own `refs/blocky5.png` at 0.88 mean abs diff.

`gate selftest` breaks the scene six ways and checks each rule fires (off-frame,
floating, sunk, occluder, motion->loop, and a clean baseline that must stay clean):
PASS on chibi, paper and blocky.

## What is approximate, and says so in its own output

* **Actors are inferred** from the scene graph (nodes whose world bounds touch), because
  a Rust scene declares none: the Python gate reads `window.__actors`. A house or a
  table therefore has no face zone; only the subject (and any actor named in
  `faceActors`) gets the occlusion rules. The clean fix is an actor map on `Scene`, which
  is a `main.rs` change outside this slice.
* **GLB props are not covered**: their geometry lives in `props.rs`, so on `CUTE3D_PROPS`
  scenes the gate runs the text rules only and says so.
* **`checks.json` names** (`theo`, `lina`) cannot be matched against inferred names; only
  `subject`, `ground` and `actor<N>` resolve.
* **Loop** compares t=0 with t=duration through the scene builders' own time inputs; a
  scene whose builders ignore time reports a 0.0% diff that says nothing about the film.
* **Palette** judges hue (saturated) and saturation (near-grey) on mid-luminance pixels,
  not absolute RGB, because lighting and tone mapping move brightness legitimately.
* **Not ported**: `turntable_sheet.jpg` and `action_sheet.jpg` from `check.py`. They are
  eye-check artifacts, not pass/fail rules. `style_gate.py`'s source-contract checks
  (imports, importmap, `CAM_PRESETS` lens pairs, `.fountain` `[[SHOT:]]` notes) have no
  analogue in a Rust scene and are dropped; the palette and proportions rules replace
  them.

## Reproducing

    export PATH=/workspace/rust/cargo/bin:$PATH CARGO_HOME=/workspace/rust/cargo RUSTUP_HOME=/workspace/rust/rustup
    cd cute3d-render && CARGO_TARGET_DIR=/tmp/cr cargo build --release
    CUTE3D_BLOCKY=1 /tmp/cr/release/cute3d-render /tmp/out.png gate check
    CUTE3D_BLOCKY=1 /tmp/cr/release/cute3d-render /tmp/out.png gate selftest
    CUTE3D_BLOCKY=1 /tmp/cr/release/cute3d-render /tmp/out.png gate check --json
## Flicker gate (2026-12-28, Bounceville v1 color shimmer)

`python3 tools/flicker_gate.py --source <scene.js> [--frames <frames/>]` must print
`FLICKER GATE PASS` before render/delivery. It fail-stops on: camera jitter/handheld
sin terms, pixelRatio < 1, JPEG quality < 90, shadow map < 1024, antialias off
(source or CAPTURE_* env), and frame-diff oscillation > 0.2% of pixels flipping
brightness direction >=3 times. Speed settings below these floors are not a
render option. Tests: `tools/test_flicker_gate.py`.
