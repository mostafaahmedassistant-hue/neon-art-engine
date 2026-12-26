# cute3d Rust port — state

Two crates, both under git, plus one vendored module:

- `cute3d-capture` — headless frame capture, ported and proven. `git log` for the proof.
- `cute3d-render` — the renderer. This file describes its state.
- `cute3d-text` — the text overlay module, written by another agent, taken as a path dependency.

## Build and run

    export PATH=/workspace/rust/cargo/bin:$PATH CARGO_HOME=/workspace/rust/cargo RUSTUP_HOME=/workspace/rust/rustup
    cd /workspace/cute3d-render && CARGO_TARGET_DIR=/tmp/cr cargo build --release
    /tmp/cr/release/cute3d-render /tmp/out.png          # chibi scene
    CUTE3D_PAPER=1  /tmp/cr/release/cute3d-render /tmp/out.png
    CUTE3D_BLOCKY=1 /tmp/cr/release/cute3d-render /tmp/out.png
    CUTE3D_HOOK_LINE2=1   # second hook line takes .line2 yellow (scene has an explicit line2 element)
    CUTE3D_NO_OVERLAY=1   # skip the text overlay
    CUTE3D_TORUS_TEST=1   # diagnostic: one torus + one box
    CUTE3D_NO_DECALS=1 / CUTE3D_DEBUG_COLORS=1  # blocky debugging

Always `touch src/main.rs` before a build: the sources live on a network mount and a stale binary looks exactly like a parity failure.

## Parity harness

Reference frames are rendered by the engine's own code in headless Chrome and compared pixel by pixel.

    # capture one frame of a scene dir (index.html + scene.js) with the Rust capture binary
    CHROME=/usr/bin/google-chrome SCENE_DIR=/tmp/cute3d/test1 \
      /tmp/cc/release/cute3d-capture 0.05 24 /tmp/cute3d/frames_js 0

    # compare (python3, no PIL needed)
    cd /workspace && python3 pngdiff.py diff REF.png MINE.png 2      # mean/max abs diff
    python3 pngdiff.py bbox IMG.png                                   # saturated-pixel bbox

`capture.mjs` no longer runs on this box (its playwright Chrome is gone); the Rust capture binary with `CHROME=/usr/bin/google-chrome` does.

Scenes live in `/tmp/cute3d/`: `test1` (chibi, one wrapped hook line), `test2` (chibi with an explicit `.line2`), `paper1` (paper), `blocky1` (blocky). Each is `index.html` copied from the engine plus a `scene.js`.

## Status by style

| style | state | measured |
| --- | --- | --- |
| chibi (`cute3d.js`) | ported | mean abs diff 5.47 / 255 on `test1` frame 0, full frame with overlay and snow |
| paper (`paper.js`) | ported | 0.33 / 255 on `paper1` frame 0 |
| blocky (`blocky.js`) | **in progress** | 0.49 / 255 on `blocky1` frame 0 (default character); 1.34 on `blocky2` (bun, joy, glasses, tie, freckles); 1.99 on `blocky3` (walk pose at t=0.35); 0.66 on `blocky4` (sit, new engine reference); 1.16 on `blocky5` (set, character moved clear of the table leg; see below); 2.18 on `blocky6` (wordCaptions, t=0.5; 1.02 if the engine's pill jump is reproduced - see Deviations); 0.98 on `blocky7` (camera kit: dutch-push-in at p=0.5) |

Blocky character features ported: all 7 hair styles (`flat/spiky/cap/bun/bald/curly/pigtails`), all 8 moods via the engine's `FACES` table (eye scale, happy arc eyes, brow height and tilt, five mouths, blush, sweat), glasses, lashes, freckles, mustache, earrings, tie/apron/bowtie/stripes precedence, and the bag. Set `CUTE3D_BLOCKY2=1` to render the second reference character, `CUTE3D_SIT=1` for the sit pose, `CUTE3D_SET=1` for the set scene, `CUTE3D_WALK=<t>` to pose it mid-stride (`walk(t, 0.55, 7, 0)`: legs and arms rotate about the hip and shoulder pivots, the body rides up with |cos|).

GLB props and the KayKit character are ported by a parallel agent (`src/props.rs`, `CUTE3D_PROPS=1` for the prop set, `CUTE3D_CHAR=1` for the character, `CUTE3D_ASSETS=<engine>/assets` for the asset root - it defaults to that agent's path). Measured on the merged tree: props1 4.72, kaykit1 bind pose 5.77.

Camera kit ported (`CUTE3D_CAM=1`): `CAM_PRESETS` (five presets, lens pair + roll), `fovFromLens(mm) = 2*atan(12/mm)`, `camMove` (seven-number lerp through smoothstep) and the dutch roll. The roll goes into the view matrix as `R_z(-roll) * look_at`: three's positive `camera.rotation.z` is a negative rotation in view space, and getting that sign wrong cost 14.6 mean before it read 0.98.

**horrorPost: NOT landed.** Decode is now proven correct: with the effects skipped, the raw f16 at three known pixels reads (0.0198,0.0162,0.0169) for the pants and (1.068,0.871,0.648) for the body, i.e. real linear radiance with highlights above 1.0 - the HDR the bright pass needs. The bug was a leftover debug probe at the top of the blocky branch (`if (G.pad.w > 0.5) return n*0.5+0.5`), which the new pad.w post flag was tripping; it returned normals as colour. The sky pass also had to linearise its CSS stops when post is on. Bloom is blended with SCREEN, not added - `1-(1-base)(1-bloom)` - which is what lifts the engine's shadows; adding instead left the pants at 19 against the engine's 107. With that and the vendor's own `rand(uv*(1+time))` sin hash for the noise, the reading moved 72.74 -> 68.31. Vignette technique 1 (`mix(color, vec3(1-darkness), dot(coord,coord))`, coord = uv*2-1) is the one in use, not the smoothstep DEFAULT: it moved 68.31 -> 64.81. **Decision, from evidence (not theory): the engine's post frames carry a dark sky, so the port reproduces the dark.** The reference used is a frame written by the real capture path (CDP `Page.captureScreenshot`, the same call `capture.mjs` makes) of a scene with `horrorPost` on, not a canvas read. Measured down the sky at x=60 in that frame: y=40 (21,18,15), y=120 (28,24,19), y=200 (39,33,27), y=300 (52,46,38), y=420 (69,63,51), against the same rows in the pre-post frame at (176,231,254) .. (204,238,253). So the composite covers the CSS gradient, and the sky is darkened by a factor that grows from ~0.12 at the top to ~0.34 lower down - far stronger and multiplicative, not the `mix` either transcribed vignette technique performs. **The finding that started this:** in the engine's post frame the sky darkens from 0.76 to 0.20 while the floor at the same distance from centre does not darken at all (208 -> 208). No radial vignette can do that. The engine's sky is a DOM `linear-gradient` behind a transparent canvas, not a mesh, so it is probably not in the composer's render target at all - what we see there is whatever the composer leaves outside the scene, and reproducing it needs a deliberate choice rather than a formula. Current reading 64.81, and the remaining gap is effect magnitude, not plumbing: the engine's post frame lifts the pants from 16 to 107 while mine stay at 19, so my noise/bloom/vignette are far too weak in the shadows. Next: transcribe the vendor's `NoiseEffect` and `BloomEffect` passes exactly instead of approximating them. The `Rgba16Float` target is in (texture, both pipelines, an f16 decode on readback, effects in f32 linear, tone map and encode at the end), and it currently reads 92.34 with obviously wrong colour: the floor comes out green-ish (156,228,156) and the pants blue-ish (186,186,240) against the engine's (208,194,163) and (107,95,78). That pattern is not a tuning error; something in the decode or the pass order is producing values that are not the scene. Next: dump the raw f16 values at a known pixel before the effects and compare with what the shader should have written, which separates decode from effects in one step. The shader now hands out linear radiance when `CUTE3D_POST` is set and the effects run before the tone map (the engine's order), which moved the number from 74.57 to 91.50 - worse, and for a reason worth writing down: the target is `Rgba8Unorm`, so linear radiance clips at 1.0 before the bright pass ever sees it and the bloom has nothing to work with. Agreed with main: once the target is correct, cache the shadow map per scene (it does not change between frames when geometry and lights are static) and invalidate only when a node transform, the light rig or the cast set changes; that removes 47-117 ms per frame at no cost in accuracy. Also worth doing: the PNG writer stores uncompressed and costs a flat 13-14 ms per frame. The pass chain exists (`CUTE3D_POST=1`: bright pass + three blur levels + bloom, vignette, noise, all on linear colour) but it reads 74.57 against the engine's post frame, and the reason is structural, not a tuning problem: this renderer tone-maps and sRGB-encodes inside the scene shader, while the engine's `EffectComposer` keeps the render in linear HDR until the final output pass. Bloom and the vignette therefore see already-compressed, already-clipped colour, and the readback is RGBA8 so the highlights that should bloom are gone. To land it: render the scene to an `Rgba16Float` target with the tone map and encode removed (a flag through `Globals`), run bright/blur/vignette/noise in linear there, then tone-map and encode in a final fullscreen pass. Then re-measure against `frames_blocky8/f_0000.png`.

Not started: GLB props (`kenneyProp`, `kaykitCharacter`), camera kit (`CAM_PRESETS`, `fovFromLens`, dutch roll), `horrorPost`, the pre-render gates as subcommands, `texturedMat`, `ink2fountain`, `director.py`.

The gates are to be re-implemented against the real rendered frame (actor-ID buffer for visibility/occlusion, world-space lowest vertex for ground, pixel diff for loop, measured pixel colours for palette), not translated line by line; the Python pipeline stays working until the Rust gate reports at least the same failures on the same films.

## What is implemented

Primitives, all generated to the engine's own segment counts: sphere (with a polar-length parameter, so it can be a cap), box, capsule, cone, torus (with an arc parameter, for the half-torus mouth), circle, cylinder (tapered), lathe (revolved profile), rounded box.

Scene graph: nodes carry position + quaternion + scale. Group transforms compose as quaternions (`translate()` applies a yaw, `pitch()` an X rotation) — never sum Euler angles, see the gotchas.

Shading: three modes selected by `Globals.mode`.
- 0 chibi: hemisphere ambient + two directionals + GGX specular + PCF shadow sampling + ACES + sRGB.
- 1 paper: Lambert, ambient + one directional, divided by PI, sRGB.
- 2 blocky: Lambert with hemisphere + sun + fill, divided by PI, then three's NeutralToneMapping, sRGB. Nodes with `rough < 0` are unlit decals.

Sky: the engine's sky is the page's CSS gradient behind a transparent canvas. Rendered as a fullscreen 4-stop sRGB gradient (`WGSL_SKY`), drawn before geometry. Paper uses a flat wall colour instead.

Text overlay: `cute3d-text` renders hook/caption/tag into a premultiplied RGBA frame, composited over the readback before the PNG write.


## Deviations from the engine (deliberate, measured)

**1. The caption pill stays centred when a word appears.**
- What the engine does: `#caption` is centred with `transform: translateX(-50%)`, and `wordCaptions` sets `el.style.transform = scale(s)` every frame. That assignment *replaces* the translate, so the pill loses its centring and jumps to the right: at scale 0.8 its left edge is x=428 instead of x=18, and it scales about x=702. Measured on the engine frame: pill x 428.., rows 1166..1218.
- What the port does: keeps the pill centred (centre x=360) and scales it about its own centre, which is what the CSS plainly intends.
- Cost, against the engine's own frame: mean abs diff **2.18** with the fix, **1.02** if the jump were reproduced. The 1.16 difference is entirely the pill's horizontal offset; nothing else in the frame changes. The larger number is the honest one and is not a regression.
- Where: `src/main.rs`, the `CUTE3D_WORDS` block, marked `DELIBERATE DEVIATION`.

**2. The visibility rule measures a prop against itself, not against the frame.**
- What check.py does: it does not apply the visibility rule to props at all.
- What the port did first: the same frame-wide floor check.py uses for characters, 0.5% of the frame. On a wide set that failed a plate covering 0.07% of the frame even though hiding it changes 97% of the pixels the plate itself occupies, which conflates how big a prop is with whether it reads.
- What the port does now: a prop must change at least **30% of its own projected pixels** when hidden. A prop whose projected area is under **0.02% of the frame** is reported as `effectively invisible` at warn level rather than failed.
- Measured on the set scene after the change: plate 97% of its own 664 px (PASS), pancakes 93% of 2871 (PASS), pan 64% of 2296 (PASS), house 13.98% of frame, tree 2.31%, table 4.03%.
- Cost: none in pixels; this is a gate rule, not a render.

**3. `ground` measures against the support surface under the actor.** check.py measures every actor against y=0. A plate on a table cannot pass that. The port takes the highest top surface among the other declared actors whose footprint contains this actor's and measures against it, so house/char/table still check against the ground and the plate checks against the table top. Output names the support: `resting on pancakes at y=1.7050`.

**4. `interpenetration` measures penetration depth, not shared volume.** check.py compares whole-actor bounding volumes, which calls a pan resting over a plate a clash. The port measures per node pair and fails only when the overlap depth exceeds 5% of the smaller node's smallest dimension, and treats a pair where one rests on the other as contact (`stacked`). After both changes the set scene is down to one failure: `table/char`, 0.160 m depth against a 0.160 m smallest dimension - the character's leg box overlaps the table's box where it stands at the table's front edge. That one is arguably real and is left failing rather than tuned away.


**Set scene ground plan, character clearance (2026-12-24).** The gate's `interpenetration table/char` failure was real geometry, not an inflated box. The character's right leg and the table's front-right leg genuinely shared volume:

- character right leg: x 0.735..1.205, y 0..1.00, z -0.85..-0.35 (at the old z=-0.60)
- table front-right leg: x 0.97..1.13, y 0..1.24, z -0.90..-0.74
- overlap on all three axes: x 0.16 m, y 1.00 m, z 0.11 m - the smallest node dimension is 0.16 m, so the boxes interpenetrated by 100% of it.

The character moved forward in z from -0.60 to -0.33 (+0.27 m toward the camera), which clears the table leg's front face at z=-0.74 with margin. Re-captured the engine frame from the same scene, so the reference and the port both show the moved character: **set 1.16**, and `gate check` is now **PASS (66 rules)** on the whole scene with no failures.


### horrorPost: the sky's measured curve (next person's starting point)

The sky is in the composite - it keeps a gradient - but it is compressed far beyond anything either vendor vignette technique does. Sampled down x=60, pre-post sRGB against post sRGB, and the same in linear:

| row | pre | post | pre lin | post lin | ratio |
| --- | --- | --- | --- | --- | --- |
| 40 | 176,231,254 | 21,18,15 | 0.44 | 0.0072 | 0.016 |
| 120 | 182,233,254 | 28,24,19 | 0.47 | 0.0117 | 0.025 |
| 200 | 188,234,254 | 39,33,27 | 0.50 | 0.0203 | 0.041 |
| 300 | 195,236,253 | 52,46,38 | 0.54 | 0.0331 | 0.061 |
| 420 | 204,238,253 | 69,63,51 | 0.60 | 0.0561 | 0.093 |

The ratio rises smoothly from 0.016 to 0.093 with distance from the centre, and the post values are *warmer* than the sky they come from, so it is not a grey `mix` toward `1-darkness` (which is what technique 1 does and what the port currently does - it lands on flat grey). A multiplicative falloff fitted to those five points is the next thing to try, and the floor at the same distance from centre not darkening at all (208 -> 208) is the constraint that any fit has to satisfy: the same falloff must leave the floor alone.

## Gotchas, all learned the hard way

1. **Euler summing breaks group rotations.** Nodes hold a quaternion; a group rotation must compose (`q_group * q_local`). Summing a yaw into `r.y` tilted the hat brim on a diagonal and skewed the eyebrows.
2. **Front-face winding.** With the Y-flipped projection, wgpu wants `FrontFace::Ccw` *after* the auto-`orient()` pass that flips any triangle whose geometric winding opposes its vertex normals. Without `orient()` some primitives (capsule walls, lathe, rbox) render inside-out.
3. **The capsule needs its cylinder wall** between the two cap equators; without it torsos and legs are hollow.
4. **three.js builds torus and circle in the XY plane.** Building them in XZ and then applying the engine's `rotation.x = PI/2` turns them vertical.
5. **No dynamically indexed `array<vec4<f32>, N>` in the fragment shader on llvmpipe** — it kills the device at `create_render_pipeline` with "Parent device is lost". Unroll the lights.
6. **`textureSampleCompare` in non-uniform control flow** is invalid; use `textureSampleCompareLevel`.
7. **Uniform buffers must be 16-byte multiples**, and the WGSL struct and the Rust struct must match field for field. There are two `struct Globals` in the WGSL (the minimal shader and the real one) — edit both.
8. **A pipeline used in a pass with a depth attachment must declare a matching depth-stencil state**, even if it never writes depth (the sky pass uses `depth_write_enabled: false, compare: Always`).
9. **three's Lambert BRDF divides the irradiance by PI.** Without it paper came out 1.7x too bright.
10. **paper.js's `createStage` does not attach its canvas to the page** (blocky re-exports cute3d's, which does). A scene using paper must `document.getElementById('stage').appendChild(renderer.domElement)` or it captures an empty frame that still looks like a successful render.
11. **`blockyChar` returns the character under `.group`, not `.g`.** `scene.add(undefined)` only warns in this three version, so the frame renders without the character and looks fine.
12. **The engine's `#caption` element always exists**, so a scene with no caption still shows an empty pill (684x28 at x=18, bottom 54). The overlay crate skips empty captions by design, so the pill is added explicitly for that case.
13. **A wrapped hook continuation is not a `.line2` element.** Only a second line the scene passes explicitly through `beatDriver` gets `.line2` (yellow). See `CUTE3D_HOOK_LINE2`.
14. **NeutralToneMapping's last line is `mix(color, vec3(newPeak), g)`.** Written as `color * g + newPeak * (1-g)` it inverts the blend: every lit surface above the compression start collapses to one flat near-white (241,240,240) while dark surfaces look perfect. This cost the blocky style its whole first measurement (21.21 -> 7.69 once fixed). Check every `mix(a, b, t)` you port: the weight belongs on the second argument.
15. **Never flip a normal just because `dot(n, v) < 0`.** At a grazing angle that inverts a legitimate bevel normal (the floor's far edge went to (0,-0.9,0.4)), and the hemisphere light then paints it with the ground colour: a dark band across the horizon. Flip only a clearly back-facing normal (`< -0.35`), and fix real inside-out geometry with the winding pass instead.
16. **glam's `orthographic_rh` gives z in [-1,1]; wgpu's depth range is [0,1].** Remap the light matrix (`z' = 0.5z + 0.5w`) or the shadow map stores a different z scale from the one the shader compares against. With the remap, three's own bias (-0.0004) is the right value: chibi 7.31 and paper 0.61, both slightly better than the mismatch-plus-fudged-bias it replaced.
17. **A `vec4` in a uniform struct forces 16-byte alignment.** Rust packed the two f32s before it and the buffer came out 264 bytes where the shader wanted 272; wgpu only fails at the draw with "Buffer is bound with size 264 where the shader expects 272". Add the explicit gap fields.
18. **A rounded box needs its bevel sampled, not just clamped.** Generating a uniform grid over the full face and projecting each point onto the rounded surface gives the bevel only one grid cell, so its normal gradient spreads across half the face: on a 30-unit floor slab the far edge became a wide dark strip. Sample each axis as `[-h, -h+r/2, -inner, 0, inner, h-r/2, h]` instead (3.12 -> 0.95 on blocky).
19. **Light colours are linear, not sRGB.** three builds every light colour through `Color`, which converts a hex to linear before it reaches the shader. Writing the raw sRGB numbers into `Globals` made every ambient and light term ~1.2x too bright, worst on the channels furthest from white. Linearising the four colours (sky, ground, sun, fill) took chibi 7.31 -> 5.60, paper 0.61 -> 0.33 and blocky 0.95 -> 0.49 in one change.
20. **The workspace volume intermittently returns zero-filled pages on read**; re-read or `git checkout -- src` instead of hunting a phantom syntax error.

## Open issues

- blocky: at 0.95 the remaining difference is spread thin (sub-pixel edges and the shadow's soft edge); no band or patch is visible side by side. Next: the blocky feature set (moods, hair styles, accessories, walk/sit/stand, set helpers, wordCaptions) against their own reference frames.
- A blocky scene carries no hook and no caption text; the engine still shows the empty caption pill plus the `EverydayStory` tag. Passing chibi's strings there cost 3.8 mean on its own.
- chibi: the ground plane's colour is off (226,229,231 vs 219,222,222), hair volume reads a few pixels heavy, belly patch and mouth arc differ slightly.
- blocky still needs: the `sign` helper (needs texturedMat). `wordCaptions` is in at 2.18 against the engine frame, deliberately: see Deviations 1. The residual is the caption pill's height and vertical placement once it carries text (the crate sizes the pill from the text, the engine's #caption has a fixed 632px width and 14px padding), and the pop scale. Scene: `CUTE3D_WORDS=1 CUTE3D_T=<t>`, word list hardcoded in `main.rs` (`WORDS`). (`tree`, `house`, `table`, `pancakes`, `sign`), and `wordCaptions`. The `blocky2` face region carries the remaining 1.3-2.3 band average: sub-pixel placement of the glasses frames and the happy-eye arcs.

## Gates as subcommands (2026-12-24, gates slice)

`check.py`, `style_gate.py` and `visibility_gate.py` are now `gate <suite>` subcommands of
this binary, measuring the rendered frame instead of inferring it from the DOM. Everything
lives in `src/gates.rs`; `main.rs` gained one `mod gates;` line and one call site before
`write_png`. Full rules, thresholds, parity table and limitations: **GATES.md**.

Measured: the gate's frame is the production frame (0 of 921600 pixels differ, overlay IoU
1.000 on every harness scene); parity with the engine's own `check.py` in headless Chrome on
blocky1 (clean PASS both, off-frame FAIL both at 0.00%, floating 1.5 FAIL both); `gate
selftest` PASS on chibi, paper and blocky. (That record was stale for one rule: on 2026-12-24
`gate selftest` failed `off-frame: visibility did NOT fire`. The rule was the broken side and is
fixed; see "visibility: an actor with no pixels" below.)

Two real defects the gates found in the harness scenes, both visible in the frames:
`CUTE3D_SIT` floats the character 750 mm above the ground (no seat), and `CUTE3D_SET`
places the tree entirely outside the frame (x=4.0) while cropping the house and the
character at the edges.

Not covered by this slice: GLB props geometry (props.rs) is absent from the ID buffer and
the gate's beauty pass, so props scenes run the text rules only; actor identity is inferred
from the scene graph because a Rust scene declares no actor map (the clean fix is a field on
`Scene`).

## Engine scene defects (not the port)

Two defects were found in the engine's own harness scenes while measuring. They are the engine's scene composition, not the renderer: the port's frames match the engine's frame for frame in both cases, so "fixing" the renderer to hide them would break parity.
- `CUTE3D_SIT` floats the character about 750 mm above the floor: the sit pose rotates the legs but no seat is ever placed under it.
- `CUTE3D_SET` composes the set badly: the tree falls outside the frame and both the house and the character are cropped.

Both are being fixed in the engine upstream; when the new reference frames land, the sit and set numbers in this file are re-measured against them and the old ones retired.

## Declared actors (2026-12-24)

`Scene` carries `actor_map: Vec<(String, Vec<usize>)>`. When a story fills it, `gates.rs::actors` builds the actor list from it, names the actors the story's own names, reports every unnamed node as ground, and drops the APPROXIMATE caveat. `CUTE3D_ACTORS=1` on the blocky scene declares the character to prove it:

    without:  PASS actor subject: 17 nodes ... / APPROXIMATE actors are inferred ... / CHECK PASS (11 rules)
    with:     PASS actor character: 17 nodes ... / CHECK PASS (9 rules)

The rule count drops by two when actors are declared: two rules in `gates.rs` are keyed on the inferred "subject" name and do not fire for a declared actor. That is a real gap to close, not a difference in what was measured.

**Props in the gate: not wired yet.** `Props` keeps its model matrices only inside the per-item uniform buffers, so the gate cannot see them; wiring it needs each item's world bounds kept on the CPU at load (`props.rs`, `ctx.item(...)` already has the matrix), then an accessor the gate reads. That is the next change.

## authoring slice: ink2fountain + director (ported, proven)

`src/authoring/` is new: `mod.rs` (dispatch + Python-compatibility helpers + JSON writer),
`ink.rs` (`ink2fountain.py`), `fountain.rs` (the vendored `vendor/fountain.py` parser),
`director.rs` (`director.py`). `main.rs` gains one `mod` line and one call site, both
marked; nothing else in it changed.

    cute3d-render ink2fountain <story.ink> [out.fountain]
    cute3d-render director     [story.fountain] [--out DIR] [--template fictional]

**Measured against the Python, not asserted.** Byte-identical `shotlist.json`,
`narration.txt` and `.fountain` output, identical stdout and exit codes on: the three real
screenplays (`island`, `reflection-first`, `silence-tax`), 32 hand-built cases, and 700
differential fuzz cases (400 ink, 300 director). Zero mismatches. For `island.fountain` the
output also matches the `out/shotlist.json` his own machine produced on 2026-12-23, byte for
byte once the absolute-path field is normalised.

This slice has no pixel measurement: its bar is that the same input produces the same plan.
Full parity report, including the five places it cannot be identical and why, is
`PARITY.md` in the slice archive.

No new crates: std only. `Cargo.toml` is untouched, so the merge cannot conflict there.

**Set scene actor map (2026-12-24).** The set scene now declares the same actors the engine's scene does - house, tree, table, plate, pancakes, pan, char - instead of letting the gate merge them by touching. `gate check` on it enumerates all seven with correct bounds, and the earlier `face_zone` failure (11% of the face rect changed, needed 35%) is gone. What remains is two `visibility` failures on the two smallest props: plate 0.07% of the frame changed (needs 0.50%), pancakes 0.29%. Those are genuine - a 0.6-unit plate seen from 9 units away covers less than the rule's floor - and they are a fact about the set's framing, not about the port.

## Film proof (in progress)

Proof film: the 1983 false-alarm story from the Drive (`test_film.txt`, 10 narration lines) with its
recorded voiceover `film_test_vo.wav` (26.62 s, 24 kHz, -16 LUFS, caramel-2-male) and per-line
durations in `film_test_vo.wav.json`. Pheasant Island cannot be the proof film: it is a 2D canvas
film (anidoodle 0.12.9) and the port draws cute3d.

Working files: `/tmp/filmrun/falsealarm2.ink` -> `ink2fountain` (INK GATE PASS) -> `.fountain` ->
`director` -> shotlist: 6 shots, 688 frames @24 fps, 29 s. Shot seconds are the measured per-line
audio (2.4 / 9.8 / 7.1 / 1.9 / 3.2 / 4.3), patched into the fountain shot tags.

Director gate, two ported bugs fixed (both confirmed by the user):
- The hook rule tested `contains("lived")` on the first and last shots - the lighthouse template's
  word hard-coded into the gate, so no other film could pass. Now structural: the last line must
  share a content word with shot 1's outcome, and the error message says the rule is structural.
- Narration fit estimated at 2.6 words/s over measured audio. With `CUTE3D_VO=1` the shot seconds
  are taken as measured voiceover and the estimate is skipped; the check line prints which basis it
  used. Measured rate on this film is 2.87 words/s, so the old rule rejected three shots the audio
  fits exactly.

Film mode, not yet written. What it needs:
- Per-frame camera: `view`/`proj` are built once before the loop and the globals buffer is created
  with `create_buffer_init`, so a moving camera needs a persistent globals buffer plus
  `queue.write_buffer` each frame, and `view_proj` recomputed from `cam_move(a, b, p)` per shot.
  The camera path exists (`CAM_PRESETS`, `cam_move`, `fov_from_lens`) but is only ever evaluated at
  t=0.5 today; no scene animates it.
- Per-frame caption: the overlay spec is built with fixed story strings; it needs the active
  narration line instead (from the shotlist + the VO line offsets).
- Then ffmpeg: frames + `film_test_vo.wav` -> H.264 mp4.

## Caption pill: the port's defect, not the engine's (resolved)

The engine's caption is CSS, `index.html:25-31` (same in `proof-tools/index.html`): `width:632px`
with `padding:14px 26px` (so 684 wide), `font-size:31px; font-weight:800; line-height:1.25`,
anchored `bottom:54px`. Height is not declared, so it is auto: the browser wraps at 632 and the pill
grows to `2*14 + 31*1.25*lines`. `cute3d.js:264-272` only assigns `captionEl.textContent`; no JS
measures or sizes anything.

The port froze the pill at `2*14 = 28`, the height of an EMPTY caption, and clipped the text box, so
a narration line had nowhere to go. The engine never shrank a font and never clipped. Do not
re-derive a fit: the port now wraps at 632, counts the lines it produced, and sets the pill height
from the count. An earlier fitting attempt (scale by measured ink, a 1.5 advance-width factor) was
wrong and has been removed.

## horrorPost: CORRECTED - the sky survives the composer

What I recorded here first was wrong, and this replaces it. I had measured that the engine's post
frame was black in the sky (0,0,0 with RenderPass alone, 30,27,21 with the full chain) and concluded
the CSS background sky does not survive EffectComposer. The post agent re-ran the engine's own
capture path and the engine's post frame KEEPS the gradient sky: top pixel 210,255,255.

The black frames came from my own capture, which excluded the page background - a harness artifact,
not the engine. Its mid-edge figures also read 232 and 230 against the port's 227 and 231, so the
vignette was never twice out either; the 122,108,87 values I had were the frame's bottom corners,
not its mid-edges.

The clear-to-black-and-skip-the-sky behaviour has been removed: the port draws its sky under post
again, as it did before that change. What stands from the post work: bloom is the vendor's mipmap
chain (8 levels, 13-tap downsample, tent upsample lerped at radius 0.85, SCREEN at 0.85), and the
vignette is technique 0 with the engine's constants.

## Shorts-safe caption placement (DEFAULT for vertical renders)

The engine anchors the caption at `bottom:54`, so the pill sits at y1121..1225. The 720x1280 shorts
safe zone is x36..633.6, y76.8..1075.2, so the caption is inside the band YouTube Shorts reserves
for its own UI - the title and the buttons can cover it.

Deliberate deviation, the user's decision: vertical renders lift the pill 150 px (`bottom:204`) by
default - same pill, same font, same wrap. Measured: one line y1009..1074, two lines y971..1075,
both inside the zone. The horizontal master keeps the engine's placement because nothing overlays it.
`CUTE3D_CAPTION_ENGINE=1` restores the engine placement for parity measurement; with it set the
two-line pill measures y1121..1225, exactly the engine's.

## Shadows: the port resolves one where the engine cannot (named improvement, closed)

Beat 1 of the film differed in the ground band by 8 to 19 while the sky matched to 0.25 and every
geometry edge agreed to a pixel. The cause is not a defect in the port.

The engine's shadow camera is `OrthographicCamera(-11, 11, 12, -8, 0.5, 45)` at (3, 8, 9)
(blocky.js:77) with three's default 512 map. That box is 22 x 20 world units and the blocky character
is about 1.8 units tall, so the character gets roughly 45 texels of height and a dozen across the
legs. At that density no edge can resolve: the engine's own shadow changes its frame by 0.32 mean
with shadowMap on against off, i.e. it barely draws one.

The port's map is 2048, four times finer, and it resolves the shadow - which is why the frames
differ. Ruled out along the way: the rig (mapSize, light position, near plane, bias were all set to
the engine's values in a test, which made the difference WORSE, 11.89 / 15.95 / 23.78 against
8.04 / 11.94 / 19.48), the per-mesh flags (identical: only small face and clothing details are
noCast in the engine, and the port casts everything), and the caster's position (the character sits
at the same place in the light's frame - see the shadow-camera capture).

Decision: the port keeps its resolved shadow. Reproducing the engine's would mean degrading a
correct shadow to copy a weakness. The cost is the beat-1 ground band difference of 8 to 19, which
is recorded here so the number is not lost.

## Described films: the format (step 1 of the layer)

`examples/false-alarm.film` is the shipped film written as a file, and `--script <file>` renders it.
Verified: frames 0, 30, 54 and 59 are byte-identical (0.0000 mean) to the same frames rendered from
the older `--film` plan, so the new format is a superset of the old one and nothing that exists had
to change. `examples/README.md` documents it in the terms a person writing the file needs.

Parsed now: shot spans with camera preset, lens in/out, roll, subject distance, look height and a
quoted caption. Accepted and reserved for the next step: `actor <span> <x> <z> <pose> <mood>`.
Header lines `title:`, `fps:`, `scene:` are read and ignored.

Next step is the loader: a root transform on the actor so placement, pose and mood can come from the
file, with the thirteen-scene table re-run after each change rather than at the end.

## Step 2, next: actor placement (where the previous run stopped)

Nothing is half-changed; the tree is clean at f90c8c5 with step 1 complete.

What the code looks like, so this does not have to be rediscovered:
- `Node` (main.rs:64) carries `xf: Xf`, `color`, `rough`, `casts`, `params`. A scene is a flat
  `Vec<Node>`; there is no hierarchy, so "a root transform" means translating a range of nodes.
- `blocky_char(&mut b, &o)` (main.rs:411) builds its nodes at the origin with no root. It is called
  from `blocky_scene()` at three places (1036, 1065, 1080) depending on the env switch.
- The scene is built around line 1575, BEFORE the film file is parsed (that happens just before the
  render loop). So placement from the file needs the parse moved earlier, or the placement passed in
  through a small shared value.

The shape of the change:
1. Parse the film script before the scene is built; keep the `actor` lines in the same struct as the
   shots (a `Vec<ActorCue>` keyed by span).
2. Record the node index range that `blocky_char` creates, and translate that range by the actor's
   (x, z) with a root transform - one helper, applied where the character is built.
3. Poses (`stand`/`sit`/`walk`) already exist as separate builders and env switches; map the file's
   word onto the same builder options rather than adding a second path.
4. Moods are the existing colour and expression options; same mapping.

Then re-run the thirteen-scene table. Any scene that moves is a regression: the character sits at the
origin in every measured scene, so a root transform that changes a default position will show up
immediately as a changed number.

## Step 2, done so far: actor placement from the file

The film file's `actor <span> <x> <z> [pose] [mood]` line now places the character. Verified:
- with no actor line, the thirteen-scene table is unchanged to the hundredth;
- with `actor 0 0.8 0 stand calm`, the frame differs by 7.447 mean from the same frame without it,
  i.e. the character moved as asked.
The parse was hoisted above the scene build so the placement is known while the character is
constructed, and the translation is applied to the node range `blocky_char` created.

Still to do in this step: `pose` and `mood` are parsed and ignored. Pose lives behind the
CUTE3D_SIT / CUTE3D_WALK env switches inside `blocky_char` and mood is `BlockyOpts.mood`; the clean
route is to carry both on `BlockyOpts` rather than setting env vars from the file, which is why it is
not done in the same commit.

## Multiple actors in one film (slice 1 of the layer, done)

`actor <name> <x> <z> <pose> <mood>`, any number of lines; each builds its own character and is
translated to its own place. Verified with two actors: 35 nodes against 18, two distinct faces with
different moods, no overlap at x = -1.8, and the thirteen-scene table unchanged to the hundredth.

Bug found and fixed on the way, worth remembering: a `OnceLock` can only be set once, so setting the
actor list inside the parse loop silently dropped every actor after the first. The list is now
collected and set once after the file is read.

## Next slice: props and textures in the file (not started)

Nothing half-changed; tree clean at 55a4f56 with the multiple-actors slice complete.

What is there now:
- `props.rs` exposes `pub const KENNEY: [&str; 15]` - gravestone-decorative, fence, candle-multiple,
  crypt, lantern-candle, coffin-old, tree-oak, tree-pine, rock-large, campfire-logs, mushroom-red,
  table, chair, bookcaseopen, lamp - and `Props::load` (props.rs:1012) builds the whole set for the
  scene. There is no per-instance placement: the props arrive with their own transforms baked in.
- `textures.rs` builds its geometry inline in `Textures::load` (textures.rs:566) as a series of
  `push(w, h, model, repeat, mats, casts, canvas)` calls - a sign, a stone wall, a wood floor.

So the slice needs, in this order:
1. A per-prop instance transform in `Props` - the file names a prop and a place, so `load` has to
   accept a list of (name, x, z, rot) and apply it, rather than building the fixed set.
2. File lines `prop <name> <x> <z> [rot]`, validated against KENNEY with the valid names listed in
   the error, the way pose and mood already are.
3. Textures are not placeable the same way: they are a constructed scene, not instances. The honest
   line for the file is `texture <name>` selecting one of the built layouts, not a transform.
4. Re-run the thirteen-scene table after each of those; props1 (4.72) and kaykit1/2 (5.77 / 6.10)
   are the rows that move if the instance transform changes a default.

## Props slice - step 1 done (648732c)

`prop <name> <x> <z> [yaw]` in a .film file now places exactly the named props, at their own
transform, instead of the fifteen-item reference grid. Names are validated against
`props::KENNEY` (`src/props.rs:993`) and a bad name panics with the valid list.
Default path untouched: with no `prop` line the grid builds as before (props1 4.72,
kaykit1 5.77, kaykit2 6.10, unchanged to hundredth).

Next: the texture line should select a built layout (textures.rs scene) rather than place one.

## Framing: the shot's distance is authoritative (abab70e) - and what that costs film parity

The film camera used to run the shot's `dist` down to `dist * 0.80` and its height 1.15 -> 0.85,
regardless of the preset. Those two numbers are the single-frame test path's, not the engine's:
the engine's preset table is lens and roll only (`extras.js:75-79`). A shot that asks for 11 now
sits at 11 for its whole length, and the lens pair does the push.

Distance is authoritative, measured: the same table prop at dist 4 is 434 px wide, at dist 8 it is
226 px (ratio 1.92 for a 2x distance).

Effect on the 688-frame film against the reference frames: mean 2.27 -> 9.00.

Distance sweep, same plan, same reference frames, 43 frames sampled every 16th:

| distance factor | mean | median | p95 | worst |
| 0.80 | 11.48 | 11.57 | 23.95 | 28.83 |
| 0.90 |  7.69 |  6.63 | 15.25 | 16.05 |
| 1.00 |  9.00 |  5.39 | 22.29 | 27.41 |

0.90 is the best single factor, which is what the geometry predicts: the reference camera's
distance is `dist * (1 - 0.2q)` over the shot, so the constant that minimises the error over
q in [0,1] is the mean, 0.9. It is still not under 3, and no single factor can be: a constant
distance equals a closing one at one instant only. Per-shot, the port matches the reference at
the shot's first frame (0.8-4.8) and diverges through it (+40 frames: 4.2-29.5), which is the
signature of the missing motion rather than of a wrong constant.

The fix belongs in the engine-scene -> .film conversion, not in the camera: the file needs to be
able to say where the shot ends, e.g. `dist 11 -> 8.8` as two authored numbers, and the converter
writes both from the engine scene. Then nothing is multiplied behind the author's back and the
reference is reproducible again.

## Two-distance shot line (built, measured)

`<dist>` on a shot line is now one number (the shot holds that distance) or `start:end` (it travels),
e.g. `11:8.8`. Both are the author's numbers; the camera lerps between them with the same smoothstep
the engine's `camMove` uses (`blocky.js:306`) and multiplies nothing. The `--film` plan parser takes
the same syntax.

688-frame film against the reference frames, 43 sampled every 16th:

| plan | mean | median | p95 | worst |
| constant 11 | 9.00 | 5.39 | 22.29 | 27.41 |
| 11:8.8 (reference motion) | 3.15 | 2.71 | 8.06 | 11.09 |

So the gap was the missing motion, as the per-shot growth said. What is left is not distance: the
two shots that carry it are shot@0 (dutch-push-in, the only rolled shot, start 4.79 -> +40 9.67)
and shot@508 (dolly-zoom 38->58, the widest lens pair, 2.49 -> 6.99). The other nine sit between
0.83 and 3.77. Roll handling on the rolled shot and the wide end of the lens pair are the two
candidates; neither has been touched.

## Roll sign in the film path was inverted (fixed)

`view = R_z(roll) * look_at` is a camera-local rotation of -roll, so the port rolled the frame the
wrong way against the engine's `camera.rotation.z = roll`. Flipping the sign in the film path only:

| frame | roll + | roll - |
| 0  | 4.79 | 0.53 |
| 20 | 6.12 | 1.32 |
| 40 | 9.67 | 1.79 |

Full film, 43 frames sampled every 16th: mean 2.57, median 2.31, p95 4.51, worst 8.06 (was 3.15
with the sign wrong, 9.00 with a constant distance). Thirteen-scene table unchanged by the flip
because it is the film path only: chibi 5.47, paper 0.33, blocky1 0.49, blocky2 0.89, blocky3 1.94,
blocky4 0.66, blocky5 1.16, blocky6 1.77, blocky7 0.50, props1 4.72, kaykit1 5.77, kaykit2 6.10.

What is left is the wide end of the lens pair: the worst frames are 544 and 560 (inside the
dolly-zoom 38->58 shot) and 112 (inside dolly-zoom 28->40). Nothing there has been touched.

## Camera height is the engine's, not the preset's (2.57 -> 2.39)

The engine's presets carry lens and roll only (`extras.js:75-79`); the per-preset heights were the
port's own invention. Its camera sits 1.15 above the look point, closing to 0.85, on every shot.
With those two numbers on the film path, 43 frames sampled every 16th:

| build | mean | median | p95 | worst |
| roll fix, preset heights | 2.57 | 2.31 | 4.51 | 8.06 |
| roll fix, engine heights | 2.39 | 1.87 | 5.69 | 9.65 |

Mean and median are better; p95 and worst are worse. That tail cost is NOT explained yet - it has
not been attributed to the height, and it should not be until something measures it. The engine's
numbers are kept because the preset height pair was the port's own invention and the engine's camera
does not have one; faithfulness wins over a better tail. If the tail turns out to matter for a shot,
the way back is a shot-level field the author writes (a height on the shot line), never a preset
table we invent.

## Texture line (built)

`texture <layout>` in a .film file picks one of the built layouts by name: `reference`, `lambert`,
`nomip`, `sign` (`textures::LAYOUTS`). No line means `reference`. A bad name panics with the list:
`unknown texture layout "nope" (have: reference, lambert, nomip, sign)`. The line selects a layout;
it does not place a texture, and there is no coordinate in it.

Verified: `texture reference` and `texture lambert` render different frames (5.19 mean abs diff),
and the default scene still matches the engine reference at 2.754 (sky 0.249, sign 2.271,
stone 2.399, floor 5.473, pill 1.229, tag 4.259) - unchanged.

## Open: the sky band in shot 508-585

Frame 544 (worst in the film) differs 27-34 mean abs in rows 0-127 in BOTH builds, so it is not the
camera height. The engine paints the sky as the page background,
`index.html:9  linear-gradient(180deg,#aee7ff 0%,#cdeffd 34%,#fff3d6 62%,#dff6ff 100%)`, and the port
composites the same four colours at the same stops (`src/main.rs:2372`, `p: [0.0, 0.34, 0.62, 1.0]`)
after the tone map. Other shots match the sky to 0.25, so the difference is specific to this framing.
First thing to check next run: whether the gradient is being interpolated in linear space before the
sRGB encode (CSS interpolates in sRGB), which would show most where the two stops are furthest apart
- and rows 0-127 sit between the first two stops.

## FOUND IT: the lens was lerped in millimetres, the engine lerps the fov (1.02 mean)

`camMove` lerps all seven numbers including `a[6] -> b[6]`, which are fovs (`blocky.js:306`). The port
lerped the two lens millimetres and converted once at the end. 38 -> 58 mm at q = 0.46 is 47.2 mm =
28.6 deg, but the engine's fov lerp gives 29.9 deg: 4.5% narrower, which is exactly the size error at
the wide end and the whole of the tail. The port now lerps `fov_from_lens(a)` to `fov_from_lens(b)`.

| build | mean | median | p95 | worst |
| engine heights, mm lerp | 2.39 | 1.87 | 5.69 | 9.65 |
| engine heights, fov lerp | 1.02 | 0.97 | 1.99 | 2.10 |

Thirteen-scene table unchanged (5.47 / 0.33 / 0.49 / 0.89 / 1.94 / 0.66 / 1.16 / 1.77 / 0.50 / 4.72 /
5.77 / 6.10) and the textures scene still 2.754, because both take the single-frame path, which
already carried fovs rather than millimetres.

## Standing rule: lerp the fov, never the lens

Any camera motion in this port lerps the field of view, as `camMove` does (`blocky.js:306`: all seven
numbers, and the seventh is a fov). Lerping millimetres and converting once is wrong by 4.5% at the
wide end and was worth 1.37 of mean difference on the film. This applies to any future motion:
shots, transitions, per-shot cameras, whatever comes next.

## Scenes per shot (built)

A `scene <name>` line in a .film file sets the stage for every shot after it, so a file is written in
sections and can cut between `blocky`, `paper`, `props`, `textures` and `test`. An unknown name
panics with the list. The line also picks the renderer (props/textures are built when named, not
only when their env switch is set), so a film no longer depends on env vars to say where it plays.

A film whose shots name more than one stage is rendered one stage at a time: the binary re-runs
itself once per stage with `CUTE3D_ONLY_SCENE` set, each pass builds that stage and writes only the
frames whose shot names it. Frame numbering is shared, so the passes fill one sequence between them.

Verified: a 12-frame film, six frames on blocky and six on props, produced 12 frames from two passes
(`PASS scene blocky` then `PASS scene props`), the blocky frames showing the character on the blocky
ground and the props frames showing the table with its shadow on the props ground.
Thirteen-scene table unchanged, textures scene still 2.754.

## Transitions (built): `transition fade <frames>`

`transition cut` (the default) and `transition fade <n>` are read from a .film file. A fade belongs
to the boundary, so half of it closes the outgoing shot and half opens the next; the multiplier is
applied after the overlay, so the caption fades with the picture. `cut` is a no-op and a film with no
transition line renders exactly as before (plan files set no fades, so film parity is unaffected).

Verified on a 12-frame two-shot film with `transition fade 4`: the sampled sky pixel goes
181,233,255 -> 121 -> 60 at the boundary -> 121 -> 181, so frames 4-5 close and 6-7 open.

## Per-shot actor and props (built)

An indented `actor` or `prop` line belongs to the shot above it; an unindented one is the film's
cast or set, exactly as before, so every existing file renders identically. A shot with no indented
lines uses the film-wide ones.

Under the hood every shot gets a key from its stage, cast and props; the film renders one pass per
distinct key, each pass building that stage with that cast and those props, and each pass writing
only its own frames. A film that never changes its cast is still one pass, which is why the measured
film is unchanged at 1.02.

Also fixed while here: the film's first actor is the default character, and its pose and mood were
being ignored (only its position applied). It now takes its own pose and mood.

Verified: two shots, the second indented `actor ali -1.2 0.5 sit sad` - the character stands centred
in shot one and sits at the left in shot two. Props: two shots, the second indented `prop table 1.2 0 0.6`
and `prop crypt -1.0 -0.5` - pass one builds 2 items (the table), pass two builds 3 (the moved table
plus the crypt).

## Per-shot camera height (built)

`height <start> [end]` as an indented line under a shot sets that shot's camera height above the
look point; with no line the engine's 1.15 -> 0.85 stands. It is camera-only, so it adds no pass.

Verified by the horizon row at x=40 on the same shot: height 1.15 puts it at 575, height 0.15 at
714, height 6.0 at 28. The character stays put because the look point is on the character, which is
the point of the field: the author moves the camera, not the subject.

Film parity unchanged at 1.02 / 1.99 / 2.10 (plan files set no height), thirteen scenes unchanged.

## Cross-fade between two stages (part built, weights wrong)

`transition cross <n>` makes the frames either side of a boundary belong to two shots. Each pass
renders its own stage for those frames into `<out>_x<frame>_k<pass>.raw` (raw RGB, so the parent can
read it without a PNG decoder) and the parent, after all passes, blends the pair and writes the PNG.

It works in the sense that both stages reach one frame: the blended frame shows the blocky character
standing on the props stage's ground, with the table behind its legs.

Fixed: the dark blend was the fade multiplier still running on cross frames, so each pass darkened
its own half before the merge weighted it again. The multiplier is now gated on `fade_on`, which only
`transition fade` sets.

Measured on a two-stage cross at frames 3..8 (frame 3 pure blocky, frame 8 pure props), distance from
each pure stage: frame 4 8.74 / 19.32 (mostly blocky), frame 5 17.21 / 12.42 (mid), frame 6 34.22 /
23.28, frame 7 44.65 / 45.16. Frames 4 and 5 behave as the weights say; 6 and 7 do not, and that is
the open item - the second half of the window is not matching its expected weights.

Nothing else is affected: the transition is opt-in, and the film parity path sets no transition.

## Cross-fade fixed: the halves were being swapped, not mis-weighted

The passes write `<out>_x<frame>_k<pass>.raw`, where the pass index comes from the film's own key
order. The merge looked the file up by the frame's *contributor* order instead, and that order flips
at the boundary (before it the outgoing shot owns the frame, after it the incoming one does), so the
two halves were read into each other's weights. The merge now builds the same film-order key list the
passes use.

Verified against the blend that should exist: the same film rendered once with each stage forced,
then `w*A + (1-w)*B` compared with the cross render at each window frame - errors 1.49, 2.90, 2.57,
5.05 (u8 rounding and a 1-in-997 pixel stride). Before the fix the second half was 23.57 and 21.95.

## Audio tied to shots (built)

`audio <path>` names the film's soundtrack. `sound <frame> <path>` places one cue, indented under the
shot it belongs to. After the frames are written the renderer emits two files beside them:

- `<stem>_audio.json` - fps, frame count, the track, every shot with its caption, and every cue in
  both frames and seconds (`{"frame":7,"seconds":1.167,...}`).
- `<stem>_mux.sh` - an ffmpeg line that muxes the frames with the track and mixes every cue in at its
  own timestamp with `adelay`, so a sound lands on its shot rather than at the start of the film.

Verified end to end: a 12-frame 6 fps film with two cues at frames 3 and 7 wrote cues at 0.500 s and
1.167 s, the generated script ran, and ffprobe reports an mp4 with an h264 video stream and an aac
audio stream, 2.0 s long. Film parity unchanged at 1.02 / 1.99 / 2.10, thirteen scenes unchanged.

## End-to-end film: the whole 688 frames written as a .film file

`/tmp/filmrun/false-alarm.film` is the 688-frame film in the new format: 11 shots with their presets,
lens pairs, `dist start:end` and captions, `fps 24`, a soundtrack, three cues, and one boundary that
crosses from the blocky stage to the props stage (a table and a crypt) so the multi-pass path runs on
a long film rather than a clip.

Render: 70.0 s wall for 688 frames across two passes (blocky 65.5 s at 95.2 ms/frame, props 4.3 s at
6.2 ms/frame). 688 PNGs, no raw files left behind, so every cross frame was blended.

Parity against the engine's frames, 40 sampled frames of the blocky section (0..624, every 16th):
mean 1.05, median 0.97, p95 2.01, worst 2.10. Frames 631..688 are the props stage by design and have
no engine reference.

Mux: the generated script ran, ffprobe reports h264 720x1280 at 24 fps plus an aac stream, duration
28.666667 s, which is 688/24. Cues: frame 12 -> 0.500 s, frame 300 -> 12.500 s, frame 640 -> 26.667 s.

One thing the format cannot say yet: the caption placement. The reference frames use the engine's
placement, and the film needed `CUTE3D_CAPTION_ENGINE=1` to match them; the default for a vertical
render is the Shorts-safe placement, which moved the pill and cost 9.53 mean before the env var was
set. A `caption engine|shorts` line would close that.

## Caption placement is in the file (built)

`caption engine|shorts` sets the placement film-wide; an indented `caption ...` under a shot overrides
it for that shot. Precedence: shot, then film-wide line, then CUTE3D_CAPTION_ENGINE, then the vertical
default (shorts). A file can now reproduce a reference with no environment variable at all.

Verified: one film, `caption engine` at the top and `caption shorts` under the second shot, pill rows
1159-1224 then 1009-1074 (the 150 px lift). The 688-frame film carries `caption engine` and re-ran
with no behaviour env vars: parity 1.05 / 0.97 / 2.01 / 2.10, same as with the variable.

## Actor motion inside a shot (built)

`move <actor> <x> <z> <x2> <z2>` as an indented line under a shot walks that actor from one place to
another across the shot, eased with the same smoothstep the camera uses. The scene is still built
once; each frame re-writes the actor's own node uniforms with the offset for that frame (the object
buffers are COPY_DST now), so the character moves and the stage around it does not.

Verified: one 12-frame shot, `move ali -1.6 0.4 1.6 0.4`, hair's left edge at x = 0, 8, 272, 526, 626
across frames 0, 3, 6, 9, 11.

Bug found on the way, and it was mine: when the shot-state block was reordered during the cross-fade
work, `FILM_ACTORS.set` and `FILM_PROPS.set` ended up after an early `return out`, so any film with a
single shot state never set them. A single-shot props film was silently rendering the default grid
again. Fixed; the props film builds its 2 items, the thirteen-scene table is unchanged, and the
688-frame film is still 1.05 / 0.97 / 2.01 / 2.10.

## Props that appear and go inside a shot (built)

A `prop` line can carry `from <frame> to <frame>`. Each prop item keeps its own frame window and
`Props::draw` / `draw_shadow` skip it outside that window, so the prop appears and goes without the
scene being rebuilt; the renderer tells the prop stage the current frame each loop.

Verified: one 12-frame shot with `prop table 0 0 from 6 to 12` - frames 2 and 5 are identical (0.35,
which is the camera move alone) and frame 8 differs from 5 by 14.6, the table having appeared.
Thirteen-scene table unchanged, 688-frame film still 1.05 / 0.97 / 2.01 / 2.10.

## Audio cue levels (built)

`sound <frame> <path> [level]` takes an optional gain, default 1.0. The cue sheet carries it and the
mux script applies `volume=<level>` to that cue before its `adelay`, so a sound can sit under the
track instead of on top of it.

Also fixed while here: the cue inputs were numbered from 0 even when a track was present, so with a
track the mux mixed the track three times instead of the cues. Inputs are now frames, track, then one
per cue.

Verified by volumedetect on the same 12-frame film: a cue at 0.08 gives mean -34.5 dB / max -29.6 dB,
the same cue at 1.0 gives -12.5 dB / -8.4 dB. The 688-frame film re-muxes to h264 + aac, 28.666667 s,
mean -25.1 dB, parity still 1.05 / 0.97 / 2.01 / 2.10.

## Three-stage cross (built) and every stage the file can name

`frame_contributors` now collects every shot whose window covers a frame and normalises the weights,
so a frame can belong to two stages or three. Verified on a 26-frame film: blocky, then a two-frame
props shot, then textures, with `transition cross 6` throughout. At frame 13 all three passes report
the same weights (0.222 blocky, 0.444 props, 0.333 textures) and the rendered frame matches the mix
of the three single-stage renders with an error of 0.25.

The `scene` line drives every stage the port has, and each was checked against the same stage rendered
the old way (env switch, same shot, same frame):

| scene | file vs env |
| blocky | 0.00 |
| paper | 0.00 |
| props | 0.00 |
| textures | 0.00 |
| test (the primitives/chibi stage) | 0.00 |

Naming `textures` in the file also carries the blocky globals it is lit with, which is how the
reference frames were made; without that the same stage came out 22.1 different.

The port does not contain the other 2D scenes named in the request - board, cutaway, productui,
sticker - in this tree or in the engine tree. They are not wired because they are not here.

## The 2D layer (`src/canvas.rs`) - the base the four styles will draw on

A style file calls this and nothing else; it never sees the renderer. The API is the set the Dec 10
port's four styles actually call, read off `board.rs`, `sticker.rs`, `productui.rs` and `cutaway.rs`:

- space: `save` / `restore` / `translate` / `scale` / `rotate` / `transform(Mat)` / `clip_rect`, plus
  `Mat` itself for a style that carries its own matrix. Origin top-left, y down, like the engine.
- shapes: `Path` with `move_to`, `line_to`, `quad_to`, `cubic_to`, `close`, and the constructors
  `rect`, `rrect` (with the half-shorter-side radius clamp every style uses), `circle`.
- paint: `Paint::solid`, `Paint::linear`, `Paint::radial`, colours as sRGB + straight alpha.
- draw: `fill`, `fill_rule` (non-zero or even-odd), `stroke` (width in current space, round caps and
  joins), `text(Face, size, x, y, s, paint) -> advance`, `text_width(face, size, s)`.
- faces: `SansBold`, `SansRegular`, `MonoMedium`, `SerifBoldItalic`, from the port's baked `.glyphs`
  tables in `assets/fonts` (Q and C outlines included, y-up font space flipped on the way in).
- output: `compose_into(&mut rgb)` blends the canvas over the frame the way the caption overlay does.
- not here yet: `image_available()` is false - images come with the styles that need them.

Proved with `--canvas-prove`, one frame drawn only through the layer: gradient panel, radial glow,
stroked circle, a transformed square, two text faces, a clipped stripe row and a stroked zigzag.
Thirteen-scene table and the 688-frame film parity both unchanged (1.05 / 0.97 / 2.01 / 2.10).

## Audit: what the four styles call that `canvas.rs` does not have

Read from the Dec 10 port. Counts are call sites in that file.

cutaway (62 svgr sites, 977 lines): `stroke-dasharray` 1, `<g opacity>` group 1, `<image>` 1.
Everything else it draws - paths, fills, `fill-opacity`, fill-rule, text in three faces - the layer has.

sticker (27 svgr sites, 885 lines): `stroke-dasharray` 1, `<g opacity>` 1, `<image>` 1. Same three.

productui (raster, 1305 lines): `image_snapshot` 3, `draw_image_rect_with_sampling_options` 1,
`shadow_pass` 1, `stroke_path_dashed` 2, `clip_path` 3, `fill_rect_shader` 4, `fill_path_shader` 1,
`globalAlpha` 4, blur 9, baseline control 8, mask 2. So: images, shader fills, shadows, dashes, path
clipping, group alpha, blur, text baseline.

board (raster, 854 lines): direct `Pixmap` pixel access (26 uses) and its own passes - tile 18,
noise 10, paper 8, soften 7, tooth 5, composite 8, opacity 8, mask 2, blur 3. So: a pixel buffer and
the five procedural texture passes, blend modes, mask, blur.

Layer work implied, in order of size: pixel buffer + procedural passes (board), shader fills
(productui), shadow + blur (productui), images (all four), path clipping, group opacity, dashes,
text baseline, blend modes.

## Layer step 1: dash, group opacity, image (built)

- `set_dash(pattern, offset)` / `clear_dash()` - a stroke is cut into on-runs by arc length first, so
  a dashed path costs the same as a solid one.
- `push_group(alpha)` / `pop_group()` - the shapes inside draw into their own buffer and composite at
  that alpha, so overlapping shapes inside a group do not double up. Nests.
- `draw_image(path, x, y, w, h, smooth)` - PNG/JPEG through the `image` crate the tree already has,
  bilinear or nearest, clipped to the current clip rect. `image_available()` is now true.

Proof frame (`--canvas-prove`) draws a dashed rule and a dashed circle, a 40% group of two overlapping
squares (uniform, no double-darkening), and the same image sampled both ways.
Thirteen scenes unchanged, film parity 1.05 / 0.97 / 2.01 / 2.10.

Step 2, still to come: blur, shadow, mask, blend modes, and the pixel buffer board needs.

## Layer step 2: blur, shadow, path clip (mask), blend modes, pixel buffer (built)

- `blur(radius)` - three box passes, a Gaussian to within a few percent, which is what a canvas
  `filter: blur()` looks like at these radii.
- `shadow_of(path, dx, dy, blur, colour)` - the blurred, offset, tinted silhouette of a path, drawn
  under nothing: the caller fills the shape on top, which is how the port uses its shadow pass.
- `clip_path(path)` / `pop_mask()` - a path clip kept as coverage and multiplied into every pixel
  written while it is in force; nests with itself and with the rect clip.
- `set_blend(Blend)` - Normal, Multiply, Screen, Overlay, Add, applied in the fill.
- `pixels()` / `pixels_mut()` - the premultiplied RGBA buffer itself, for board's noise, tooth and
  paper passes. `blur` works on that buffer, so a style can soften a region it has just written.

Proof frame draws a shadowed card, a path-clipped row of stripes in Multiply, and a dashed rule.
Thirteen scenes unchanged, film parity 1.05 / 0.97 / 2.01 / 2.10.

## texpass (layer step 3, in progress)

`src/texpass.rs`: board's five procedural texture passes as layer calls, copied from the Dec 10 port
(`/tmp/ffp/src/board.rs`) - `tile` (tooth map tiled over the box), `noise` (fractal grain), `paper`
(mottled luminance), `soften` (halve/quantised-bilinear/double), `tooth` (alpha mask from the tile map).
`soften` uses board.rs's `up` exactly: Chrome's bilinear quantises the second tap to k/16 and floors,
and `down2` is `up`. First version used nearest-neighbour on the up-step and showed visible stair steps
in the proof sheet; replaced with the quantised bilinear, which is what the engine draws.

Proof: `--texprove` renders six panels (each pass alone, tooth+paper, all five) into one sheet
(`/downloads/texproof.png`), inspected panel by panel.

Not ported: the paper grain's `smoothstep`-driven edge darkening that board.rs applies per panel edge
is a board layout decision, not a pass; it stays in board.rs for whoever gets board.

## Known dependency (decision, 2026-12-24)

The archive carries `cute3d-text` as a sibling path dep and builds from an empty dir (proved:
unpacked into `/workspace/_verify`, fresh target dir, `Finished in 1m29s`, ran, byte-identical
texproof sheet). crates.io deps still come from the cargo registry cache or the network. Decided
with main: do NOT vendor now - the cache works and the tarball stays small enough to upload whole.
Handing the tool to someone else means vendoring then, split across files.

## Film proof, last shot

`false-alarm.film`'s final shot (`scene props`, frames 631-688) has the table and crypt and no actor;
the JS reference frame 0685 has the boy standing between them. Pre-existing in the film file, not a
render regression (frames 0-600 sit at 0.53 / 2.11 / 0.90 / 1.16 / 0.55 mean against the JS frames,
from 630 on it is 17.5 because the actor is absent). Fix by adding the actor line to that shot's
indented block, then re-render the 688.

## Board (next, src/style_board.rs)

Board takes its own file on top of `texpass.rs`. Sources, in order:
- `/tmp/ffp/src/board.rs` (854 lines) - the drawing kit: `Gfx` (fill_poly, pen, soften, tooth, paper,
  group, radial, clip), `ribbon`, `jitter`, `sample`, `tile_spec`, `up`/`down2`, `composite`.
- `/tmp/engine/tools/board.mjs` + `lazca2.board.mjs` + `boardrules.mjs` - the actual board scene
  composition in the JS engine (board.rs is the kit, not the scene).
- `/tmp/ffp/src/bin/board_probe.rs` - the probe harness that produced the refs; regenerate stills
  with it rather than eyeballing.
Not yet ported and needed by board: `radial` gradient, `ribbon` (variable-width pen), the group
texture stack, and board's per-panel edge darkening (the one texpass deliberately left out).

## Board proof method (blocked, 2026-12-24)

The port-as-proof method needs a binary that will not build here:
- `/tmp/ffp` (Dec 10 port) fails at `skia-bindings`: `Unable to find libclang` - ts.rs is a Skia
  surface, so board_probe cannot be built in this environment.
- `/tmp/engine` (0.18.0) has no `node_modules`, so the engine cannot render a fresh reference either.
So board's remaining scenes are proven against engine-rendered video where the source is unchanged
since the video's date (see the stale table: counter and bars are stale, title/thermometer/label are
not), and against visual inspection where no reference exists (beforeAfter, drawThenAnnotate).
Unblock by either: a prebuilt `board_probe`, an image with libclang, or a node_modules tarball for
the engine.

## Open: wipe f36 (2026-12-24)

With the reference's params (thermometer 0-30, erase 30-60) my wipe matches at f29 (1.83) and f60
(1.74) but f36 is 4.97, max 100, and the error is spread y192-1344 with a peak of 22 over y384-768 -
the band where the thermometer sits and where the front (y = -115.2 + p*2150.4, p=(frame-30)/30, so
314.9 at f36) has just passed above it. CORRECTED the same day: the lowest pink row is 822 in BOTH images, so the thermometer survives to
the same row and the front is not the difference. Computed fronts from the reference formula:
f36 314.9, f40 601.6, f44 888.3 (reference marks 380 / 600 / 853, so f40 agrees to 1.6 px and f44 may
be an approximate mark). The 4.97 at f36 sits over y384-768 with the bottom agreeing, so it is
neither the front nor the dust band. Next: a row-by-row profile of my f36 against the reference's.

## gallery.rs (2026-12-24)

`src/gallery.rs` ports the engine's shared drawing helpers: all 19 of `gallery.ts` (clamp, lerp,
lerpP, smooth, mix, polyLen, resample, area, profile, body, trace, bounds, fillShape, clipped,
inkRibbon, ink, blob, hatchRuns, inside) plus the core's shared geometry that more than one kit
calls (arc - 6 kits and 4 styles, line with bow, turn, poly, heart, tube, displace, GRAPHITE).
NOT ported because no `*Kit.ts` and no `episode-kit*` calls them: oval (one kit only), halftone,
softBox. Leave each for the kit that needs it.
Named divergence: `g.touch` (damage rects) is a no-op here - this renderer redraws whole frames, so
there is no incremental box to report. Any kit that relied on `touch` for correctness rather than
speed must be checked when it is ported.
`mix` is an sRGB component lerp returning `#rrggbb`, as the engine's is; `sample` is the same
Catmull-Rom the board's ribbon already used.

## paintedOilKit (next, `src/kit_paintedoil.rs`)

Read end to end (132 lines). Three pieces:
- `weaveTile`: a 34-unit plain-weave linen tile, periodic, built once per scale, applied as a
  MULTIPLY pattern fill over the whole surface. The tile maths is `fractal(71/72, ...)`, thread bump
  `sin(pi*clamp(across*1.08-0.04))`, `0.62 + 0.38*pow(round,0.6)*bump`, left flank lighter.
  NOT in the core yet: a tiled pattern fill with multiply. Add it to canvas.rs as a Paint variant or
  a `fill_pattern_tiled(canvas, tile_rgba, w, h, alpha, Blend::Multiply)`.
- `oilStroke`: hairs (max 26) along a resampled centreline, each with its own load/start/end, colour
  from `mix(c0, c1, t*1.15)` lightened or darkened per hair; then relief (a shadow pass at
  impasto > 0.5), edge ridges lit on the side facing LIGHT [-0.9,-0.44], bristle grooves, and a
  lifted-paint arc at the end. Needs `mix` (have), `resample`/`smooth` (have), and per-hair
  polyline strokes straight into the surface.
- `fill(Pass)`: a staggered grid over the region, each cell one stroke bent by `bend`, sorted by a
  sweep key. Pure geometry - it returns strokes.
Wiring: the style's own subject draws `fill(...)` then `oilStroke(...)` per stroke; `g.touch` is a
no-op here (named divergence, see gallery note).
Proof: needs a 0.18.0 paintedOil still - requested from the reference agent. Nothing in the
archives has one.

## Shared defects fixed (2026-12-24, after three kits were measured)

1. canvas.rs `save()`/`restore()` did not pop path-clip masks: `clip_path` pushed a mask that only
   `pop_mask()` removed, so `save(); clip_path(); ...; restore()` left the clip in force for the rest
   of the plate. `save` now records `masks.len()` and `restore` truncates to it. The pop belongs to
   `restore()`; `pop_mask()` is only for a caller that clips without a save, and a redundant
   `pop_mask()` before a `restore()` is harmless because restore truncates rather than pops.
   Doc comment on `clip_path` says which call owns the pop.
2. gallery.rs `clipped()` had the same leak by construction; fixed by (1), no change to its body.
3. gallery.rs's private `fractal()` passed tile 512, but `gallery.ts`'s fractal defaults to tile 0 -
   a NON-periodic field. `blob()` and `displace()` therefore drew a different noise field from the
   engine's. Now tile 0.

Numbers this invalidates: every plate that used `gallery::clipped`, a canvas `clip_path` inside
`save`/`restore`, or `gallery::blob`/`displace`. Measured before the fix: charcoal 0.339,
embroidery 0.409, folkTale 0.337 (folkTale's agent had worked around the leak by hand, so its number
should stand, but it is worth re-running). A kit that uses none of the three is unaffected -
`grep -n 'clipped(\|blob(\|displace(' src/kit_<name>.rs` answers it for each.
My own paintedOil plate changed with the fractal fix, as expected; board is unaffected (wipe f36 still
1.79).

## Rasteriser over-ink (open, 2026-12-24, highest priority)

Reproduced independently: `--sliverprove` draws the dry-media agent's exact 24-quad repro
(1.5 px wide at 45 deg, alpha 0.6, white on black, 480x240). Chrome 5.99 mean, `Canvas::fill` 8.97,
ratio 1.499. Chrome reference recipe that works: script at the END of body, html/body margin 0 and
overflow hidden, `--headless=new --disable-gpu --no-sandbox --hide-scrollbars
--window-size=480,240 --force-device-scale-factor=1 --virtual-time-budget=10000 --screenshot`.

One row across a quad (y=60): chrome 77 153 77, mine 153 153 153. Whole-image ink: chrome 2704
pixel-equivalents, mine 4053, and the shapes' own area is 3054 at alpha 0.6. So the port deposits 33%
MORE ink than the shape has area - the coverage estimator is summing above 1.0 somewhere, which
points at the per-row `acc` bit accumulator and its clear-between-rows bookkeeping
(`used_a`/`used_b`, and the `if row_min > row_max { continue; }` path leaving them stale) rather than
at the edge intersection maths.
Until this is fixed every plate number measured on this rasteriser is inflated: paintedOil 0.92 and
any kit measured before it. Fix, then re-measure and tell the agents.

Narrowed further, same day, with two shapes instead of 24:
- an axis-aligned 1.5 x 100 bar: ink 90.2 px-equivalents against an area x alpha of 90.0. EXACT. So the
  accumulator, the per-row coverage division and the blend are all right for axis-aligned edges.
- one 45-degree quad, 1.5 wide, 100 rows tall: ink 180.5 against 127.3, i.e. 3.00 px of coverage per
  row where the geometry is 1.5/sin(45) = 2.12. Chrome gives 1.88 (it loses the rest to its own
  antialiasing).
So the defect is in the slanted-edge span only: the span comes out about one pixel too wide, which is
exactly the row profile (mine 153 153 153, chrome 77 153 77). Next: instrument the span for one row of
one quad - print s and e, then lo/hi per sub-column - and compare against 2.12. The suspect is the
lo/hi derivation or the `full_a..full_b` fast path marking a pixel the span only partly covers.
A permanent check belongs in the suite either way: sum the ink of a known shape and assert it equals
area x alpha. Axis-aligned would have passed; the diagonal is the case that catches it.

## save()/restore() carry the whole state (2026-12-24)

Three leaks in the same family: a clip mask that outlived its restore, a multiply blend that leaked
into every later stage (comicPanel 7.66 -> 1.65 when set back to Normal by hand), and the same clip
leak again in gallery::clipped. Fixed at the root:
- `save()` snapshots transform, clip, dash, dash_offset, the mask-stack depth AND the blend mode;
  `restore()` reinstates all six. Doc comment says the snapshot is the whole state, so a new field
  that a draw can change belongs in it.
- `Canvas::state()` returns a `GState { blend, clip, mask_depth, group_depth, dash, dash_offset }`
  for READING, so a harness can assert a plate left the canvas as it found it. That balance check is
  what would have caught all three leaks automatically.
`Blend` derives Debug as well as Clone/Copy/PartialEq/Eq so a state assertion can print it.

## Rasteriser over-ink FIXED (2026-12-24)

Cause: coverage was a 4-bit mask OR-ed across the four y sub-rows, so a slanted edge smeared by up to
a pixel: a 45-degree quad deposited 3.00 px of ink per row where its geometry is 2.12.
Fix: `acc` is now a COUNT over all SUB_X*SUB_Y sub-samples - the full range adds SUB_X per sub-row, a
partial pixel adds its bit count - and coverage is `n / (SUB_X*SUB_Y)`.
Numbers: 24-quad repro ink 3038.8 against an area x alpha of 3054 (ratio 0.995, was 1.333); the
single quad 1.063; the axis-aligned bar stays 1.002. Against Chrome on the same 24 quads: Chrome
5.99 mean, this port 6.73 - the residual is Chrome losing edge coverage to its own antialiasing,
which is the direction we expect.
This invalidates every plate number measured before it. Re-measure: paintedOil (0.92), charcoal
0.343, colouredpencil 0.817, scratchboard 4.758, folkTale 0.337, embroidery 0.409, material 1.555,
and the style engine's 25 (median 1.40). The far-from-edge metric the craft agent built (0.000-0.513%)
must NOT move; if it does, this changed something structural instead of the coverage maths.

## The gradient contract (v4): paints are sampled in USER space

Before v4 `raster` transformed the path by the CTM and then called `paint.at(px, py)` with CANVAS
pixel coordinates, so a gradient's from/to or centre and radii - which are written in the space the
fill's path is in - were read as if they were canvas coordinates: every gradient drawn inside a
translate, scale or rotate landed in the wrong place, while solid fills stayed correct, which is why
it survived so long. From v4 `raster` maps each canvas pixel back through `self.xf.inverse()` and
samples the paint at that USER-space point, so `Mat::inverse()` exists (IDENTITY when the determinant
is near zero) and the contract is: **hand a Paint the coordinates as written in the space you are
drawing in, and let the transform do the work.** Any code that pre-maps gradient endpoints into
canvas space - a habit worth having under the old contract - is now transformed twice and must stop.
Proven by `canvas::tests::gradient_moves_with_the_transform` (a translate+0.9 scale fill must equal
the same fill with the transform baked into the path and the gradient's control points; the test
fails by 122.7/255 against the old sampling and passes at 0 against v4) and by
`harness/radial/` - four gradients drawn in Chrome's own 2D canvas and again through `--radprove`:

| case | mean | worst | over 12/255 |
| --- | --- | --- | --- |
| two circles, offset centres (A) | 0.249 | 1/255 | 0.00% |
| inverse cone, r0 > r1 (B) | 0.238 | 12/255 | 0.00% |
| A again inside translate + 0.9 scale (C) | 0.249 | 11/255 | 0.00% |
| linear inside a rotate (D) | 0.398 | 35/255 | 0.08% |

A and B at a worst of 1/255 and 12/255 mean the `Radial2` cone solution is not approximate - it is
the spec's quadratic, and the residue on B/C/D is edge antialiasing, not the parameterisation. If a
kit reports a radial profile that is flat inside and worst at 0.8 of the radius, suspect that kit's
own coordinates (pre-mapped into canvas space, or a centre taken from the wrong circle) before
touching `Paint::at`.

**The font hard-error is a feature, not a fix.** `canvas::fonts()` reads `CUTE3D_FONTS`, defaulting
to `<the tree the binary lives in>/assets/fonts`; a face it cannot find is a hard error naming the
face and every path it looked in. Before v4 a missing font made `canvas::text` return 0 and draw
nothing, silently - two agents took measurements against a blank overlay. Keep it a hard error.

## Gradient stop interpolation is STRAIGHT, not premultiplied (v5)

v4 shipped `ramp()` interpolating gradient stops in premultiplied sRGB, on the strength of the CSS
gradient wording. Measured against Chrome's own 2D canvas it is wrong for a canvas: between a middle
stop and the next one the premultiplied ramp comes out about 15/255 too dark, exact at the stop and
worst two thirds of the way along the segment. v5 interpolates straight - `c = c0 + (c1 - c0) * k`,
`a = a0 + (a1 - a0) * k`, no division by alpha - and the same harness goes from badly wrong to within
antialiasing:

| case | v4 mean | v5 mean | v5 worst |
| --- | --- | --- | --- |
| A two-stop radial, offset centres | 0.249 | 0.249 | 1 |
| B inverse cone, r0 > r1 | 0.240 | 0.240 | 16 |
| C two-stop radial inside translate + 0.9 | 0.249 | 0.249 | 11 |
| D two-stop linear inside rotate | 0.390 | 0.397 | 23 |
| E three-stop radial | 9.897 | 0.546 | 1 |
| F three-stop radial, alpha middle stop | 9.892 | 0.297 | 23 |
| G three-stop radial inside translate + 0.9 | 14.751 | 0.520 | 16 |
| H three-stop linear inside rotate | 10.085 | 0.397 | 23 |

The lesson is in the two-stop rows: two opaque stops cannot distinguish premultiplied from straight,
so a two-stop test passes either way. Every harness for a gradient needs a middle stop. paintedOil's
plate (0.309) and the board stills are unchanged by the fix, so it is a strict win.

## pop_group applies the blend mode, in unpremultiplied colour (v6)

`pop_group` used to composite every group with plain source-over and special-cased only
`DestinationOut`, so `pop_group_with(.., Blend::Multiply)` composited as if it were Normal: the blend
argument did nothing except for the eraser. It cost sumiE, the one kit whose bleed and hair groups are
`{ blend: "multiply" }` in the engine - 3.026 on the base against 0.129 on a tree that had its own
pop_group_with, while its seven siblings were identical to three decimals. From v6 `pop_group`
composites in UNPREMULTIPLIED colour - the group's colour is divided by its own alpha before it meets
the backdrop and multiplied back after, per the standard formula
`(1-as)*ab*Cb + as*ab*B(Cb,Cs) + (1-ab)*as*Cs` - so a translucent Multiply group darkens by the right
amount instead of the premultiplied amount. Normal is arithmetically unchanged by the rewrite, which
is why every other plate and every board still is unmoved (paintedOil 0.309, board title f0 1.74,
f40 1.73, thermometer f100 1.74, label f175 1.76).

**Known residual, same trap one level down:** `raster`'s own blend arms (canvas.rs, the
`Blend::Multiply/Screen/Overlay/Add` match beside the per-pixel composite) blend the source against the
destination's PREMULTIPLIED colour, and `pattern_tiled` multiplies against its premultiplied
destination too. Both are exact over an opaque backdrop, which is what every plate and every board
stage draws on, and both are wrong over a translucent one. Left as they are deliberately: fixing them
moves numbers in every kit at once and needs its own proof, and no kit measured so far reaches it.

## Gradient alpha: Chrome interpolates STRAIGHT, and this is the pixel that says so

The style agent's clay diagnosis said the browser interpolates gradient stops premultiplied. Measured
directly against Chrome's own 2D canvas, it does not. Case I of `harness/radial` is an opaque red
fading to a FULLY TRANSPARENT blue - the one case where the two domains cannot agree:

| t | Chrome | port | straight predicts | premultiplied predicts |
| --- | --- | --- | --- | --- |
| 0.240 | (208, 62, 108) | (208, 62, 108) | (208, 61, 108) | (255, 61, 61) |
| 0.415 | (193, 106, 168) | (193, 106, 168) | (193, 106, 168) | (255, 106, 106) |
| 0.502 | (191, 128, 192) | (191, 128, 192) | (191, 128, 192) | (255, 128, 128) |

Chrome shifts the hue toward the transparent colour and the port now matches it to 2/255 on all four
of I, J, K and L (means 0.479, 0.481, 0.481, 0.359). So the clay result is real but it is not about a
canvas gradient: it is about the style engine's own per-pixel sheen, which is different code. Both
statements are true of their own subject; only the canvas one belongs in this file.
## The board's f200+ "regression" was an incomparable number, not a defect

`--boardprove --plan title` renders the OPENING beat only (frames 0..192), while the reference stills
`hand-f200`, `hand-f220`, `arrow-f240` and `arrow-f265` are frames of the FULL plan. Comparing them
gave 1.92 / 2.32 / 2.42 / 2.49 and looked like the arrow had regressed when the gradient fix landed.
It had not: `--plan film` on the same frames reads 1.77 / 1.78 / 1.78 / 1.79, in line with every other
board still. The port was simply not drawing the hand or the arrows at all under `--plan title`,
because the title plan ends at 192. An unset or unknown `--plan` now means the full plan, so this
cannot recur; `--plan title` remains for the opening on purpose. Before trusting any board number,
check that the plan the frame came from is the plan the reference came from.
## The nested-circle radial case passes: the atom regression is not the solve

The material agent's atom call - `fill_radial2(circle r, c0 = (x - 0.38r, y - 0.42r), r0 = 0.08r,
c1 = (x + 0.15r, y + 0.20r), r1 = 1.25r, three opaque stops at 0 / 0.42 / 1)` - is the one
configuration where the two circles NEST (|d| = 0.816r against r1 - r0 = 1.17r), so the quadratic
opens downward and the root choice is the whole picture. It is now cases M, N and P of
`harness/radial`, at identity, under translate+0.9 and under translate+1.25:

| case | mean | worst |
| --- | --- | --- |
| M atom at identity | 0.402 | 1/255 |
| N atom under translate + 0.9 scale | 0.330 | 6/255 |
| P atom under translate + 1.25 scale | 0.499 | 1/255 |

So `Paint::at`'s `Radial2` root selection - smaller root when it is non-negative, the larger one
otherwise - is what Chrome does, at identity and under a scale, on the exact call that was suspected.
Do not reopen it on the strength of a plate regression; measure this harness first. (The first run of
M/N/P read 10.8 / 127.5 / 137.7 and that was my own harness filling a different rect in the port than
in the HTML, so N's atom painted over M's cell - a harness bug, not a solve bug.)
## pop_group_with consumed only one of its four arguments (v8)

`pop_group_with(alpha, textures, blur, blend)` used `textures` and `blur`, set `blend` and then called
`pop_group()` - which composites at the alpha that `push_group` stored. The `alpha` argument was never
read, so every caller passing a real alpha below 1 got a full-strength group: sumiE's hairs group asks
for `T.alpha*(1-0.35*wet)`, typically 0.6-0.9, and was composited at 1.0 - opaque ink multiplied into
the paper where the engine lays it down diluted. One line, `g.1 *= alpha.clamp(0.0, 1.0)` on the
innermost group before popping, took sumiE from 3.196 (max 145, b8 3.240) to 0.129 (max 43, b8 0.076)
with its six siblings unchanged. Folded rather than replaced: push 0.5 and pop 0.5 gives 0.25.

Three defects in `pop_group` in one day - the blend mode ignored, then the blend's domain, then the
alpha - is the signature of a function written to composite with its parameters added afterwards. The
rule that follows: when a function takes a parameter, read it end to end and check every parameter is
actually consumed somewhere.

## A rotated fill_radial2 is correct: case Q

The material agent's atom repro puts an orange fragment at the canvas origin when a blob is filled
under `save / translate / rotate / fill / restore`. Case Q of `harness/radial` is exactly that call -
the atom under `translate(945,945) rotate(0.4)` - and it reads 0.437 mean / 24 worst against Chrome,
which is edge antialiasing, with the canvas corner pixel identical to the reference (209,209,209). So
the base does not reproduce the fragment from a rotated fill, and the coverage and the paint sample
are in the same space: `fill_rule` transforms the path by the CTM and rasters it in canvas space, and
`raster` maps each canvas pixel back through `xf.inverse()` for the colour. A rotation-separates-the-
spaces case now exists, which the three uniform-scale cases could not be.
## The two clip mechanisms now unwind together (v10)

`clip_path` pushed a mask onto `masks`; `clip_rect` set ONE `clip` field that could only intersect and
that only `restore` cleared. A caller treating them symmetrically - `clip_rect(r)`, fill, `pop_mask()` -
never cleared the rect, so every later fill in the plate was confined to the intersection of every rect
it had ever set, read as a hard window at the top of `raster`. On the material agent's scene that was a
40x21 window at the canvas origin on the eleventh fill: stray orange ink in the corner, 629 px from the
shape that drew it, and its own clip-off test could not remove it because the fill never owned the clip
biting it.

v10 gives every clip push of either kind a mark - `marks: Vec<(mask depth, rect clip)>` - and `pop_mask`
restores both from the innermost mark, so `clip_path`/`pop_mask` and `clip_rect`/`pop_mask` are both
balanced and both idempotent. `save` records the mark depth and `restore` truncates to it, so a clip
pushed inside a scope cannot outlive the scope whichever mechanism pushed it.

Two more defects in the same code, fixed with it:
- `clip_path` rasterised the mask with the CURRENT BLEND. Under `DestinationOut` the fresh zeroed
  buffer was knocked out instead of drawn into, so the mask came out empty and everything drawn
  afterwards vanished with no error. The mask raster now forces `Blend::Normal`.
- `clip_rect` with a negative width or height is the same rectangle the other way round, not an empty
  one, and a degenerate rect is an empty clip with a `debug_assert!` rather than a silent narrow.

Three unit tests hold it: `clip_rect_then_pop_mask_leaves_no_clip`,
`clip_path_under_destination_out_still_masks`, `degenerate_clip_rect_pops_clean`. Nothing else moved:
paintedOil 0.309, the radial plate 0.258, board f0 1.74, f100 1.74, f240 1.78.
## A character with no glyph now falls back to another bundled face (v12)

`Canvas::text` advanced the pen by half an em and drew nothing for a character the chosen face has no
glyph for, so a label reading "X FLAKES OFF" came out "FLAKES OFF" with a hole in it while Chrome
resolved the symbol from another face. The `else` arm now walks a FIXED list of the other bundled faces
(SansRegular, MonoMedium, SerifBoldItalic, SansBold, skipping the face already tried) and draws from the
first that has the glyph; when none does, the half-em gap stays and nothing is drawn. Fixed rather than
whatever is installed, so a build on another machine draws the same picture, and a wrong shape is still
worse than a gap. No frame of the feelsCold board film needs it - that film and every harness plate
contain no codepoint above U+2000 - so it is a plate-level fix, not a film one.

## The board film has no camera, and that matches the engine

The feelsCold board film renders 375 frames from the .film file in about 19 minutes (1.1 s a frame on
the opening stills, 3.3 s on the arrows and the hand). Frame 0 is empty and frames 0 and 45 differ by
0.8/255: the punchline draws with the beat's own progress, so at p = 0 nothing is drawn and the title
types itself on over the opening beat - the same progressive draw every other scene uses.

The shot presets the .film names (dutch-push-in, dolly-zoom, tracking, crane-pull-back) are NOT applied,
and that is not a board defect: the engine's camera machinery is `three-core/camera.ts`, a 3D camera used
by the 3d family's `threeMovesDemo`, and the canvas-core 2D styles have no camera at all. A 2D frame
transform over a board film would be new behaviour, not parity, and it costs a re-render of both passes
if it is wanted.
## The raster's blend arms composite in unpremultiplied colour (v13)

`raster` blended the source against the destination's PREMULTIPLIED colour and then did a plain
source-over. That is exact over an opaque backdrop and wrong over a translucent one, which is every
halftone dot and fibre stroke a style lays on a washed ground: the dots multiplied against the wrong
backdrop, and a ground that sat a level light had been compensating for it. v13 composites with the
separable formula in unpremultiplied colour - `Co = (1-as)*ab*Cb + as*ab*B(Cb,Cs) + (1-ab)*as*Cs`,
`ao = as + ab*(1-as)` - with `Add` kept separate because 'lighter' is not separable: it adds the
premultiplied colours and adds the alphas, clamped.

`harness/blend` is the proof, four modes over a 50%-alpha backdrop against Chrome's own canvas. The
case matters as much as the fix: the canvas starts TRANSPARENT there, because over an opaque ground
the two domains agree and the case proves nothing, which is how this survived every plate.

| mode | premultiplied destination | unpremultiplied |
| --- | --- | --- |
| multiply | 27.741 (worst 55) | 1.000 (worst 1) |
| screen | 1.000 (worst 1) | 1.000 (worst 1) |
| overlay | 27.741 (worst 55) | 1.000 (worst 1) |
| add / lighter | 0.505 (worst 1) | 0.505 (worst 1) |

Screen and add are unchanged by the fix, which is a property of this case and not a sign they were
wrong. `pattern_tiled` still multiplies against its premultiplied destination and is the one remaining
site of this kind; it is recorded here so it is a known residual rather than a surprise.
## The board film now has a camera, and three departures from the engine are deliberate

**Camera.** The board is a flat drawing, so a shot's move is a FRAME transform: the board is drawn
exactly as before, then every output pixel is traced back through the shot's camera onto the plane the
board lies on and read out of the drawing (`style_board::camera_frame`). The camera is built the way the
3d film path builds it - height above the look point (default 1.15 closing to 0.85), the lens pair
lerped as FOV (`fov_from_lens`), the shot's own distance and roll, smoothstep over the shot - so a
preset means the same thing in both families instead of a second vocabulary invented for the board. On
a flat drawing a dolly and a zoom are the same operation, which is why one transform covers all five
presets: dutch-push-in 0-48 (roll 0.14), dolly-zoom 48-102 and 102-156, orbit-crane 156-192 and
192-222, tracking 222-270, crane-pull-back 270-375. The reference camera is the same shot at p = 0, so
a shot starts on exactly the picture the board pass draws today and moves away from it. Samples clamp
to the drawing, so a lens wider than the set extends the ground instead of showing a white margin.
`run_film` takes the parsed shots; `FilmShot` and the fields the board reads are now `pub`.

**Departure 1 - the opening beat starts partly drawn.** `draw_from(.., first_p0)` lets the film pass
start the opening beat at 70%, so the first frame carries a readable title instead of 1.6 seconds of
empty board. Reason: the first second is where a viewer decides whether to keep watching, and a blank
board spends it. The engine draws the title from nothing; this is a deliberate improvement, not parity,
and `--boardprove` still draws from zero so the reference comparisons stay valid.

**Departure 2 - the degree sign is a drawn ring, not the face's glyph.** At the reading's cap the
face's degree glyph is a two-pixel mark that reads as a hyphen at 720 wide. The thermometer beat now
draws the degree as its own ring element (radius 0.15 cap, pen 4.6) and the rest of the unit normally
after it. Thermometer readings only; every other text path is untouched.

**Timing.** The camera costs the resample: the board pass went from about 1.1 s a frame to about
0.7 s on the opening stills and 2.3 s on the last shot at 720x1280.
### The camera's amplitude, and what the board can carry

Authored moves are sized for a 3d set; on a flat board whose text reaches the frame edges a
full-amplitude push crops a line, and a per-frame clamp then walks the move back to nothing. So
`CAM_GAIN = 0.45` scales every move once, in the camera, and the clamp only handles the residue. The
clamp is a bisection on the move's amplitude that keeps a content box (50,40)-(1030,1420 in board
coordinates) inside the frame with a 12 px margin, and it is RATE-LIMITED across a shot (it may rise at
once, falls at most 0.03 a frame) so the move cannot stutter.

Measured over all 375 frames with `CUTE3D_CAMREPORT=1`, which solves the clamp without drawing:
dutch-push-in 1.82x authored plays at 1.38x, both dolly-zooms 1.79x at 1.37x, both orbit-cranes 1.67x
at 1.33x, tracking 1.79x at 1.37x. The ceiling is the board: text at the edges means no zoom-in past
about 1.1x, which is the cost of a look that was approved, and the answer is not to re-lay the board.

`crane-pull-back` authored to 0.94x - the lens widened 32 to 24mm while the distance CLOSED 11 to 8.8,
and the two cancelled, so that shot never moved. Its distance is now 8.80:11.00 in
`films/feelscold.board.film`, a genuine pull-back at 0.6x, and the clamp leaves it at full amplitude.

`CUTE3D_EDGECHECK=1` counts ink in a 4 px border of every frame and prints `EDGE frame N: count` when it
finds any. Text is the bright thing on this ground, so that is the "no text may touch the frame edge"
rule checked on every frame instead of on the four somebody looked at. The clamped film reads zero
across frames 0-360.
## The engine makes films from files now (items 1, 2, 3, 5, 6)

**A film is a file, not a code path.** A `.film` names its beat template with `beats <name>` and its
shot lines carry the timing, the caption text and the camera. Shots pair to beats by NEAREST START, not
by index: the template has eight beats and a film can have seven shots (the two arrow beats share one),
and index pairing silently shifted every caption after the first gap. Only the text beats take a caption
and a timing; the drawing beats keep the template's. `films/second.board.film` is the proof - different
captions on every text beat, different timings, no Rust touched. A new film costs a `.film` file; a
genuinely different PICTURE still costs a `plan_named` arm.

**The engine encodes.** `--mp4 <path>` and `--fps <n>` on the film pass: frames in, H.264 yuv420p MP4
out, and it fails loudly with ffmpeg's own stderr. `--size WxH` makes the size a parameter and the
layout fits the frame it is given - the drawing at its own aspect fitted to the frame's height, centred,
the sides filled inside the renderer with the frame's own ground (cover-crop, soften, multiply down,
desaturate). The side-to-centre luminance ratio is 0.302 at 1920x1080; the gain is 0.30, not the
composite's 0.48, because the renderer's blur is not ffmpeg's boxblur.

**Audio.** `sound <frame> <path> [level]` cues are delayed to their frame and mixed flat (no
normalisation), muxed as AAC; a film with no cues stays silent. Two bugs found on the way: the
filtergraph addressed the first cue as input 0, which is the video.

**The frame rules are gates.** No text may touch the frame edge (a 4 px border scan, per frame) and
frame 0 must carry ink. Both fail the pass with the frame number. They caught two real defects on their
first run: item 1's caption change made the opening caption one long line that hit the edge (the film
now writes it as `TWO THERMOMETERS. | ONE NUMBER.`), and the amplitude rate limit was seeded at 1.0 at
the start of every RUN, so the first frame of every chunk rendered at nearly full camera amplitude -
which put the title through the top edge at frames 40-50 of a chunked render while a render from 0 was
clean. That is the class of bug a printed line never catches.

**Cutaway** now calls the same camera machinery as the board (unproven: no cutaway `.film` exists in
this tree to render).

## Native 1920x1080 feelscold render — DONE (2026-12-24 17:29)

All 375 frames rendered natively at 1920x1080 (`/tmp/nat/n_%04d.png`), every chunk through the
edge and first-frame gates with no failure, plus an independent border scan (38 frames sampled,
zero border pixels over luma 90). Encoded to `/downloads/feelscold-board-native-1920x1080.mp4`:
h264, 1920x1080, 375 frames, 12.5 s, 2,716,657 B. The film carries no `sound` lines, so it is
video-only by design.

GATE 1 now also checks the BOARD PANEL edge when the frame is letterboxed (`style_board.rs`, the
`n_panel` band in `run_film`). It immediately failed 39 frames starting at 271: the shot caption
`COLD IS A RATE, NOT A NUMBER.` reached the panel edge. The film now writes it as
`COLD IS A RATE, | NOT A NUMBER.` and all 375 frames pass.
OPEN: `/downloads/feelscold-board-vertical-720x1280.mp4` was rendered before that caption change and
before the panel band existed, so it is not certified under the current gate - it needs a re-render
(375 frames, ~2.3 s/frame, ~14 min) to be held to the same rule.

Historical note: the render was chunked by `--start/--frames` because one chunk costs more than a
single bash call allows. Command shape used:
```
export PATH=/workspace/rust/cargo/bin:$PATH CARGO_HOME=/workspace/rust/cargo RUSTUP_HOME=/workspace/rust/rustup
cd /tmp/u13/u13/cute3d-render
/tmp/cr13/release/cute3d-render /tmp/nat/n --script films/feelscold.board.film --size 1920x1080 --start 285 --frames 45
/tmp/cr13/release/cute3d-render /tmp/nat/n --script films/feelscold.board.film --size 1920x1080 --start 330 --frames 45
ffmpeg -y -framerate 30 -i /tmp/nat/n_%04d.png -c:v libx264 -pix_fmt yuv420p -crf 18 -movflags +faststart /downloads/feelscold-board-native-1920x1080.mp4
```
If the tree was rebuilt, `/tmp/nat` may be gone: re-render all 375 frames the same way from 0.

## Cutaway camera — PROVEN (2026-12-24 17:17)
`films/feelscold.cutaway.film` (2 shots, `scene cutaway`, one caption each) renders through
`style_cutaway::run_film` and its CAM panel reads zoom 0.00x at frame 0 -> 1.39x at frame 39,
i.e. the board camera runs in the cutaway pass. The cutaway pass ignores `--start`
(`--frames` counts from 0) and the edge / first-frame gates are board-only, so cutaway is
camera-proven but ungated.

## Gates are shared now (item 2, 2026-12-24 17:49)
`src/frame_gate.rs` holds both frame rules: no text on the picture edge at any frame, and frame 0
must carry ink. `style_board::run_film` and `style_cutaway::run_film` both call it, so a violation
fails either pass and names the frame.

Two things the universal gate taught us, both fixed:
- ink is now measured against the frame's own ground (median luma), not a fixed 90: the board is dark
  and the cutaway is light, and the absolute threshold called every cutaway frame a violation.
- the board's letterboxed panel edge counts as the picture edge, which is how the caption at frame
  271 was caught.

Proven both ways: `films/cutaway-broken.film` with an overlong caption panics with
`cutaway frame gate failed: text at the frame edge on 4 frame(s), first at 0`; the normal cutaway
film renders clean. (The overlong caption had to be put in the cutaway plan's own text for the
proof, because the cutaway plan still carries `&'static str` captions.)

Still to wire: the 3D passes (blocky, paper, props, textures, test). Known gap: the cutaway film pass
ignores a film file's captions - `beats_from_shots` in style_board returns owned `String`s and the
cutaway `Scene` holds `&'static str`, so it needs that enum to own its text before a cutaway film can
be authored from a file.

## 3D passes wired to the gate (item 2, 2026-12-24 17:51)
`main.rs` (the frame loop that reads the scene back and writes each frame) now calls
`frame_gate::Gate::new("3d")` in film mode only (`frames > 1`), skips raw cross-fade buffers, and
calls `gate.finish()` after the loop. Verified quiet on two real films: `propfilm/appear.film`
(scene props, 6 frames) and `propfilm/cap.film` (scene blocky, 4 frames).
Limitation, stated rather than hidden: from pixels alone the 3D gate cannot tell a caption running
off the frame from a deliberate full-bleed object at the edge. If a 3D film starts failing the edge
rule, the correct fix is to check the caption's layout box where it is drawn, not to relax the gate.

## Cutaway: --start and captions from the file (items 3 + 2b, 2026-12-24 17:53)
- `style_cutaway::run_film` takes `--start` / `--frames` like the board pass; file names keep absolute
  frame numbers so chunks stitch. Verified: `--start 20 --frames 3` wrote f_0020..f_0022.
- A film file now owns the cutaway's words. `Scene::FilmPunch { lines: Vec<String>, .. }` carries owned
  text; `beats_from_shots` builds one text beat per captioned shot, taking y/cap from the plan's
  nearest text-beat template and dropping the plan's own text beats (drawings stay).
- Two defects fixed on the way, both found by looking at the second shot:
  1. `draw` was called with the shot's LOCAL time, so every shot replayed the plan from zero.
  2. text beats never expired (`local < b.start` was the only test), so the first shot's caption sat
     under the second shot's. Text now stops at its span end; drawings still persist.
- Proof: `films/second.cutaway.film` - frame 0 reads "HOT IS ALSO A RATE / NOT A NUMBER", frame 60
  reads "TWO SCALES / ONE READING". No Rust change was needed to author it.

## Sticker merged with the probe (item 4b, 2026-12-24 17:56)
`src/style_sticker.rs` is the sticker sheet from `canvas-core/episode-kit.sticker.ts`: the wooden
table (planks + grain, drawn once per size), the die-cut card (shadow, white margin, cream face, lit
top edge), the type fit (24 tries at 0.94) and the slap-down settle. The build's own registry picks
it up, so `scene sticker` is a film scene now (FILM_SCENES has 8 entries).
`src/probe.rs` is the layout probe from `core.ts`: set_zone / probe_rect, and
`assert_inside_frame`, which fails the pass and names the element - the same shape the JS has.
It caught its first real defect immediately: the kit lays out at 1080x1920, so a 720x1280 render put
the punchline pill at y=1295, outside the frame. `Stage` now scales and centres the logical stage.
Ported scenes: holdPunchline, label. NOT ported yet: subject (thermometer/hand/block), arrow, bars,
counter, beforeAfter, drawThenAnnotate, notes, and the `erase` beat. A sticker film using those would
fail to draw them, so the style is merged but not complete.
Regression: board frame 360 re-rendered after the merge is byte-identical to the delivered one
(md5 1f0e4702e2c6ab1bf4cd39b70f715818); cutaway and a 3D props film still render clean.
Proof: films/feelscold.sticker.film -> /downloads/feelscold-sticker-720x1280.mp4 (150 frames, 5.0 s).

## Narration + horizontal, in progress (2026-12-24 18:24)
`films/feelscold.board.narration.film` is the certified board film with the seven narration cues as
`sound <frame> <wav> <level>` lines under their shots (frames 2, 50, 104, 158, 194, 224, 272).
DELIVERED: /downloads/feelscold-board-vertical-720x1280-narrated.mp4 - 375 frames, 12.5 s, aac 192k.
Placement verified by cross-correlation: every cue found at its frame + 0.084 s, and 0.084 s is the
search window's own start, so the true offset is zero on all seven.
IN PROGRESS: the 1920x1080 frames in /tmp/hn/f_%04d.png (227+ of 375). Resume with:
```
cd /tmp/u13/u13/cute3d-render
/tmp/cr13/release/cute3d-render /tmp/hn/f --script films/feelscold.board.narration.film --size 1920x1080 --start <next> --frames 50
```
then encode and mux exactly as the vertical was:
```
ffmpeg -y -framerate 30 -i /tmp/hn/f_%04d.png -c:v libx264 -pix_fmt yuv420p -crf 18 -movflags +faststart /tmp/hn/video.mp4
ffmpeg -y -i /tmp/hn/video.mp4 -i <7 wavs> -filter_complex "[1]adelay=67:all=1[a1];...;[a1]..[a7]amix=inputs=7:normalize=0:duration=longest[aout]" -map 0:v -map "[aout]" -c:v copy -c:a aac -b:a 192k -movflags +faststart /downloads/feelscold-board-horizontal-1920x1080-narrated.mp4
```
Do NOT pass -shortest: it truncated the vertical to 333 frames on the first attempt.
Verify placement with the numpy cross-correlation (deltas must all equal the window start).

## Horizontal with narration DELIVERED (2026-12-24 18:48)
/downloads/feelscold-board-horizontal-1920x1080-narrated.mp4 - h264 1920x1080, 375 frames, 12.5 s,
aac 192k, 2,802,522 B. Same seven cues, same film file, same mux recipe (no -shortest).
Correlation check on the muxed track: all seven cues found at their frame + 0.084 s, and 0.084 s is
the search window's own start, so the true offset is zero on all seven.
Chunk-seam check (the frames were rendered in chunks at 269, 313, 358): the diff across each seam is
smaller than a typical frame-to-frame step (0.02/0.66/0.33 against 1.15), so the camera's rate limit
left no visible jump.

## Reference images for all 36 styles (item 5, 2026-12-24 18:58)

WHAT IT TAKES TO RUN THE ORIGINAL ENGINE HERE - without this the reference set cannot be rebuilt:
1. copy the tree: `cp -r /tmp/engine /tmp/enginerun` (leave /tmp/engine pristine);
2. `cd /tmp/enginerun && npm install --no-audit --no-fund --legacy-peer-deps` (plain install fails:
   react-motion@0.5.2 wants react <=18, the tree pins react 19);
3. `npx --yes playwright-core install chromium` (114 MB, lands in ~/.cache/ms-playwright);
4. a style reference is then: bundle `harness/flatVector/plate.ts` with
   `/tmp/enginerun/node_modules/.bin/esbuild ... --bundle --format=iife`, and screenshot it with
   `~/.cache/ms-playwright/chromium-*/chrome-linux64/chrome --headless=new --window-size=720,1280
   --force-device-scale-factor=1 --screenshot=<out> "file://<dir>/index.html?style=<id>"`.
   The plate takes the style id from the query string, so one bundle serves all 36.

THE FINDING, recorded because it invalidates earlier comparisons: the style table was never measured
against one drawing. flatVector's reference came from the style-proof plate; isometric's and
blueprint's came from their own kit plates (`harness/isometric/plate.ts`, `harness/blueprint/plate.ts`),
which draw a different scene. Any number quoted for those two before today is not comparable with the
rest of the table. All 36 references are now the style-proof plate, the old two are kept as
`engine-reference.kitplate-superseded.png` with a SUPERSEDED.md beside them.

Measured after the change (`--style <id>` plate vs its reference, MEAN of |diff| per channel, MAX,
pixels over 2 levels and their share). flatVector reproduces its historical 0.1840 exactly, which is
what says the metric and the composition match the old record.
Best: cableKnit 0.0544, combedInk 0.0849, kurzgesagtFlat 0.1448.
Worst: voxHalftone 1.0591, risograph 1.2018, videoFeedback 2.6381 - these three are structural, not
noise, and are the next thing to investigate rather than to average away.

## 3D canonical move: orbit, by definition (item 6, decision recorded 2026-12-24 18:58)
`harness/3d/plate.ts:60` is `drawPlate(ctx, env, t, id: MoveId = "orbit")`, so the shipped
`harness/3d/engine-reference.png` is an ORBIT frame, not a static view. The canonical move is
therefore **orbit**, and it stays that way: re-shooting the reference from a static camera would
produce a number that is not comparable with anything, which is the mistake that made isometric's and
blueprint's old numbers meaningless earlier today.
The canonical measurement is orbit at the plate's own canonical point, `t = 0.5` (PLATE_T, probe
false, 720x1280, frame = round(0.5 * (N-1))). That t is pinned here so a later change to the orbit
driver shows up as a change in the measurement instead of silently moving the target.
`kit_3d::plate()` already renders `plate_move(..., MoveId::Orbit)`, so no code change was needed - only
this record. A static-camera row would be an additional reference, never a replacement; it is not
built yet.

## The three style outliers, located (2026-12-24 18:59)
- voxHalftone 1.0591: distributed, not local. Quadrants 1.33/1.06/0.72/1.12, worst 32x32 tile 12.39 at
  (640,448). Both pictures have the dot screen; ours draws slightly larger, darker cells. Cause: the
  halftone cell size/phase in the render path, not the style definition and not the reference.
- risograph 1.2018: distributed. Worst tile 6.18 at (32,448). Ours is clean where the reference shows a
  second, offset ghost edge - the misregistration is missing or too small. Cause: render path.
- videoFeedback 2.6381: LOCAL and structural. Top-left quadrant 0.20, bottom-right 9.95; worst tile
  130.61 at (640,992). Ours still draws the bright scan-lined block there while the reference has gone
  dark - the feedback/veil stage is not consuming that region. Cause: render path (the style's own
  feedback pass), not the reference.

## videoFeedback: root cause found (2026-12-24 18:59)
`style_passes::video_feedback` ends with "the returns: five screens, each a smaller, earlier, rolled
copy, inside a bezel in the lower right" and returns early when `o.draw_inner` is None. On the
`--style <id>` plate path nothing supplies `draw_inner`, so the returns are never drawn: ours shows
the base block bright at (640,992) where the reference has the veiled screens. That is the whole
130.61 tile.
Fix, next run: give the plate path a `draw_inner` that renders the kit's base plate at an earlier
local frame (the same drawing the pass already has in hand), then re-measure all 36 and report the
row that moved plus any row a shared change disturbed.

## videoFeedback fixed by asking both sides the same question (2026-12-24 19:02)
My first root cause was wrong and is corrected here: the plate DOES supply `draw_inner`. The real
difference is that the engine's style-proof plate calls `applyStyle(ctx, style, 0, {detail:1})` with
NO drawInner, so the JS reference returns before drawing the returns; our plate supplied one and drew
a stage the reference cannot show. That is neither a port bug nor a style bug - it is the two sides
being asked different questions, and the fix is parity: `style_engineplate::plate` now passes
`draw_inner: None`, with the reason written at the call site.
videoFeedback MEAN 2.6381 -> 0.1726; worst tile 130.61 at (640,992) -> 17.43 at (640,448).
Full 36 re-measured: exactly one row moved, videoFeedback. Nothing else was disturbed.
The returns are still unmeasured: exercising them needs a reference whose plate supplies a drawInner.

## risograph and voxHalftone: the mean was measuring noise (2026-12-24 19:04)
Split every style's diff into edge pixels (gradient > 18) and flat pixels:
  risograph    mean 1.2018  edge 4.59  FLAT 1.09
  voxHalftone  mean 1.0591  edge 3.26  FLAT 0.39
  comicPanel   mean 0.5872  edge 2.04  FLAT 0.49
  blackboard   mean 0.4508  edge 16.27 FLAT 0.29
  flatVector   mean 0.1840  edge 5.63  FLAT 0.12
The edge/flat ratio runs from 4 to 122 across the set, so edge differences are the normal rasteriser
band (Chrome's antialiasing against this one). The MEAN is therefore dominated by FLAT, which is the
medium's own noise floor - paper fibre, grain, halftone jitter. risograph's look IS that noise, which
is why it tops the table.
For risograph specifically: it is not a missing stage. Disabling the misprint makes it 13x worse
(signed +15.81, abs 15.88, against -0.90/1.202 with it), so the misprint is broadly right and the
residual is a -0.9 level bias plus the edge band.
Consequence, applied: last-compare.txt now records MEAN, EDGE and FLAT with the edge share, and says
which one answers which question.

## risograph's -0.9 bias, traced (2026-12-24 19:05)
Stage-by-stage, signed difference against the reference with one stage disabled at a time:
  base                 -0.900
  without grain        -0.903
  without paper        -0.853
  without misprint     +15.814
  without halftone     +9.275
So the bias does not live in grain or paper; it lives in the halftone + misprint pair, and both are
needed (removing either is far worse). By tone, the bias is largest in the darks (-1.13 at luma 0-31,
-1.00 at 32-63) and smallest in the lights (-0.19 at 224-255): the signature of an extra
alpha-weighted darkening where the halftone dots are biggest, i.e. one level too dark on a
partially transparent multiply fill.
NEXT PROBE, named so it is not re-derived: `Canvas::fill_rule`'s multiply path against the canvas
premultiplied rule in `pattern_tiled` (canvas.rs:795-836 does it correctly - dst is divided by alpha,
out is re-multiplied). The fill path is the one to compare. The env-var stage switches used for this
trace were reverted; the binary reproduces the measured image byte for byte (md5 4e058211...).

## risograph probe done: the formula is right, the coverage is not (2026-12-24 19:06)
`Canvas::raster` (canvas.rs:1120-1170) composites a blend with exactly the canvas rule -
Co = (1-as)*ab*Cb + as*ab*B(Cb,Cs) + (1-ab)*as*Cs, ao = as + ab*(1-as) - and divides the backdrop by
its alpha first, so the fill path is NOT the bug the earlier note guessed. pop_group and pattern_tiled
agree with it. With grain and paper ruled out by measurement and the formula verified by reading,
what is left is the coverage of the halftone dots themselves: our rasteriser covers a slightly larger
dot area than Chrome's, which at dot alphas of 0.16-0.46 lands as ~1 level of extra darkening in the
darks - exactly the tone profile measured (-1.13 in the darks, -0.19 in the lights).
That is a rasteriser difference, not a style or engine-logic difference, and it is below the medium's
own noise floor (flat 1.09). Recorded as such; nothing was tuned to hide it.
## film_checks.py is a subcommand now (2026-12-25, ported, proven)

`tools/film_checks.py` (1069 lines, 35 checks) is `src/filmcheck.rs` (2,900 lines) and runs as
`cute3d-render filmcheck`. `main.rs` gained one `mod` line and one dispatch line before any
rendering; nothing in the renderer, the gates or the film path was touched.

    cute3d-render filmcheck <shot_list.json> [--frames DIR] [--sheet OUT.jpg]
       [--mute-sheet OUT.jpg] [--report OUT.md] [--pre]
       [--prev-frames DIR --changes 6.5-12.5,26.5-28,...]
       [--selftest 26.5-28,41-49]

**Measured against the Python, not asserted.** Same shot list, same PNG frames, same flags; the
Python original (python3 + PIL + numpy) and this binary were run side by side:

| run | stdout | report | exit |
| --- | --- | --- | --- |
| delivery (`--frames --report`) | byte-identical | byte-identical | 1 / 1 |
| `--pre` | byte-identical | byte-identical | 1 / 1 |
| `--frames --prev-frames --changes 4.0-6.0` | byte-identical | byte-identical | 1 / 1 |
| `--selftest 0-2,3-5` | byte-identical | byte-identical | 1 / 1 |
| `--sheet --mute-sheet` | byte-identical | byte-identical | 1 / 1 |

The fixture is a six-shot cut that fails eleven checks, so the comparison exercises the FAIL
formatting, the `@time` tag, the sorted problem lists, the report's FAIL column and the
`N FAIL — delivery stopped` line as well as the passing rows. Numbers that depend on the pixel
half (flicker 0.000%, edge ratio 406075.9, colour jump 0.00) matched to the digit.

Two places cannot be byte-identical and are named rather than hidden:
- the contact sheet and mute sheet are JPEGs; PIL's default font and encoder differ from this
  binary's (it draws labels with a built-in 5x7 face and uses the `image` crate's encoder at
  quality 88). The verdict and every printed number are the same; the sheet's pixels are not.
- frames are resampled to 360x640 with `FilterType::CatmullRom` where PIL uses BICUBIC (both
  a = -0.5). On the fixture the resulting numbers round to the same printed values.

Also carried over exactly: Python's list repr in messages (`['a', 'b']`), `True`/`False` in
`parade in frame=`, `round(x, 1)` half-to-even for the overfill dedupe, interval endpoints printed
as `4.0-6.0` not `4-6`, and argparse's exit 2 with usage on a bad argument.

## visibility: an actor with no pixels was a warning, not a failure (found and fixed 2026-12-24)

`gate selftest` failed `off-frame: visibility did NOT fire` while `--inject off-frame` was working
exactly as written. The three candidates were the rule, the fixture and this record. It was the rule.

**What the selftest asserts.** It translates the subject's nodes +12 in x, rebuilds the cast, and
requires an error-severity failure from the `visibility` rule. The injection is correct: measured on
the injected frame, the subject's ID-buffer count is 0 and hiding it changes 0% of the frame.

**Why nothing fired.** `suite_visibility` (the deviation from check.py recorded above) passes an
actor on `own_share = changed / own >= 30%`, and when that fails it asks whether the actor is `tiny`
- under 0.02% of the frame - in which case it reports `effectively invisible` at **warn** level.
An actor that is entirely off-frame has `own = max(0, 1) = 1`, `changed = 0`, so `own_share = 0` and
`tiny` is true: the one case where an actor is not in the shot at all was the one case the rule
could not fail. check.py fails it (0% of the frame changed, floor 0.5%).

**The fix** (`gates.rs`, in `suite_visibility`, before the own_share test):

    if unocc == 0 {
        // an actor with no pixels of its own anywhere in the frame is not a small
        // prop, it is not in the shot: check.py fails that, and so must this rule
        rep.push("visibility", ..., false, "error", format!("{detail}; no pixels in frame at all (the actor is not in the shot)"));
    } else if own_share >= 30.0 { ... } else if tiny { ... } else { ... }

The tiny-warn exemption still applies to everything that has at least one pixel of its own, which is
what it was written for (props too small in frame to judge).

**Measured.** `gate selftest` -> PASS on all six cases (`off-frame: visibility fired: visibility t=0
actor1`). No visibility verdict changed on any scene in this tree: chibi subject 16.43% of frame,
actor2 14.79%; blocky subject 23.55%; paper actor1 50.72%, subject 37.29% - all already passing, none
of them off-frame. A film that gates an actor which is entirely out of frame would now fail where it
used to warn; that is the intended change and no scene here does it.

The record above said this selftest passed. It did, before the tiny-warn deviation landed; the
deviation was never re-run against the selftest, which is exactly how a gate stops checking without
anyone noticing.

## One binary: what `cute3d-render` does now (2026-12-25, the three ports merged)

Read this section cold; everything below it is the log of how each piece got here.

`cute3d-render` renders, checks, captions, cues, encodes and verifies a film with nothing but itself
and `ffmpeg`/`ffprobe` (which are called for what only they do: encode, decode, measure a delivered
file). It is NOT the whole film-maker's path with no Node. Six points still need Node, and they are
listed below rather than softened.

### What still needs Node, npm or JavaScript (measured 25 Dec)

Gaps - the binary is not enough on its own:

1. **A new look - CLOSED for 25 of the 36 styles (25 Dec).** The styles are TypeScript plates
   (`harness/*/plate.ts`, engine `src/canvas-core/*.ts`) built with node + esbuild + tsc, and the
   binary still cannot turn a `.ts` plate into a style. What it CAN do now is read a style from a
   DATA FILE: `--style-file styles/<id>.style.json`, `--styles-dir styles`, or `CUTE3D_STYLE_FILE` /
   `CUTE3D_STYLES_DIR` (src/style_data.rs, format `cute3d-style/1`, STYLE-DATA.md). Twenty-five of the
   thirty-six rows are data-describable - every facet they have is a value - and each one is proved
   BYTE-IDENTICAL against its generated row by `tools/style-data-parity.sh` (25/25, `cmp`-equal PNGs;
   a loaded style is handed out as `&'static Style`, so there is no second render path to drift from).
   The other eleven are NOT data-describable, because in each one the drawing is a program over
   pixels: orderedDither (a Bayer screen evaluated per pixel), celShade (three cel bands plus a depth
   edge from the gradient of the smoothed frame), bleachBypass (a silver image from the local mean),
   technicolor (three dye strips a hair out of register), smalti (per-tile hash, bevel normal per
   tessera), watercolour (a wash field plus its tideline), opArt (two stripe fields beating),
   swellEngraving (burin cuts with a sin^0.7 width in a rotated frame), cableKnit (an analytic stitch
   height field with finite-difference normals), combedInk (a separable inverse warp through two
   strokes), videoFeedback (re-renders the scene at frame-9k: the one stateful style). A data file
   that claims one of those is refused with that reason rather than half-honoured.
   **Data-describable (25):** flatVector, paperCut, lineArt, isometric, duotone, risograph, blueprint,
   clay, comicPanel, minimalGeo, retroPrint, blackboard, quoteHighlighter, swissGrid, markerWhiteboard,
   thermalReceipt, noirDossier, inkCrimson, stompType, pastelVector, vintageCollage, bentoKeynote,
   atlasFront, kurzgesagtFlat, voxHalftone.
   **Not data-describable (11):** orderedDither, celShade, bleachBypass, technicolor, smalti,
   watercolour, opArt, swellEngraving, cableKnit, combedInk, videoFeedback.
   The new look `gouache` was authored as a data file only - no TypeScript, node, esbuild or tsc at
   any point - and a film was rendered with it: STYLE-DATA.md, `tools/style-film.sh`.
2. **A film's claims.** The JavaScript finds them by bundling the film's TypeScript. The binary needs
   `--claims claims.json` handed to it and refuses at exit 1 without it.
3. **The sound path (25 Dec).** Every sound command is in the binary now: `mix`, `cut`, `analyze`,
   `master` (inside `encode`) and `check`. `mix` is the mix
   itself: the cue sheet's effects over a music bed, panned, the bed ducked under each cue, every cue
   measured against the bed and raised until it is heard, the whole mix through the delivery master,
   out as one 32-bit float wav plus the engine's `mix.json` (src/mix.rs, MIX-PARITY.md). `check`
   measures the delivered file's integrated loudness, true peak, shape and coverage
   (src/soundcheck.rs). The mastering is inside `encode`: loudnorm to -14 LUFS, a limiter, the true
   peak read back from the encoded file and the limiter lowered until it passes, and a refusal before
   anything is written when the mix is shorter than the picture (src/sidecar.rs). `cut` analyses the track
   (tempo, bar grid, key, the real last note, its designed stops), plans the edit by whole bars and
   renders the bed that `mix` lays cues over, and `analyze` prints or writes the measurement it plans
   from (src/cut.rs, CUT-PARITY.md). NOTHING IN THE SOUND PATH NEEDS NODE NOW: mix, cut, master and
   check are all inside the binary, and a film's bed, its cues and its mastered file are made without
   Node anywhere in the chain. `master` is `encode`'s job (loudnorm to -14 LUFS, the limiter, the true
   peak read back from the encoded file). A `.film` cannot state a tempo, so a cue that snaps to
   the beat grid reads `bpm` from the cue sheet.
4. **The JSON the binary reads** - captions, cues, claims, facts - is produced by engine tools
   (`caps-dump.mjs`, `cues-dump.mjs`, `claims-dump.mjs`, `facts.mjs`). A film written in the `.film`
   format can carry captions and sound cues inline, so this bites on films coming out of the
   TypeScript pipeline.
5. **The film workflow record** (`tools/film-workflow.mjs`) and the per-style tool
   (`tools/lazca2.board.mjs`) have no Rust counterpart.
6. **Proving a change against the reference** needs node + `npm install` + Playwright:
   `tools/verify-parity.sh` and `tools/parity-all.sh` shell out to `node tools/*.mjs`. `parity-all.sh`
   now runs NINE suites: the eight tool suites plus the mix module's own 50-kind table
   (`parity/run-table.sh`, which needs the engine tree for its `kit.mjs` oracle).

Decisions to keep - not gaps:

1. The old JavaScript engine (anidoodle 0.18.0) stays, deliberately, as the reference every port is
   measured against. That is why the parity suites exist.
2. `ffmpeg`/`ffprobe` stay for encode, decode and measuring a delivered file.
3. `lock` stays unported on purpose: it refuses at exit 1 with the measured numbers, because
   page-drawn shas would invalidate published approvals.

    cute3d-render <out.png>                      one frame of the built-in scene
    cute3d-render <out.png> --film <file.film>   a described film: frames to disk
    cute3d-render <out.png> gate [suites]        the pre-render gates (GATES.md)
    cute3d-render <out.png> gate selftest        the gates' own red/green proof
    cute3d-render filmcheck <shot_list.json>     the film checks, 35 of them
    cute3d-render verify <film.film> [--file f]  the delivered file against the film
    cute3d-render ledger check|init <film>       the facts ledger
    cute3d-render captions <film>                the .srt and .vtt a platform reads
    cute3d-render cues <film>                    the cue sheet the sound mix is built from
    cute3d-render cut <audio> --segs "0:6,8:36" | --bars "0-3,4-18" [--film f.film]
                                                 the music bed cut to the film: one wav + cut.json
    cute3d-render analyze <audio>                the track measured: tempo, bars, key, last note, stops
    cute3d-render mix --music cut.wav --cues cues.json -o mix.wav
                                                 the cue sheet's effects over a music bed: one wav + mix.json
    cute3d-render encode <stem> -o <out.mp4>     the frames to a delivered file, sidecar and all
    cute3d-render sidecar <file>                 what a delivered file says it is
    cute3d-render check <file.mp4|wav>           the delivered file's sound: loudness, peak, shape
    cute3d-render lock <film>                    refuses, on purpose (see below)
    cute3d-render ink2fountain | director        the authoring tools (earlier slice)
    cute3d-render --list-kits                    26 kits, 11 styles, 0 unconverted

Which JavaScript/Python tool each subcommand replaced, and what proves it:

| subcommand | replaced | parity evidence |
| --- | --- | --- |
| render | the engine's browser render path (Chrome/Remotion drawing the frame) | the frame this merge writes is the same image. The level-6 build's single frame was md5-identical to the pre-merge tree's (`5f229617cb656f3ce223792adc04895c`); the current build's frames decode to the same pixels as those (375 of 375 on the board film, 102 of 102 on the cutaway film). **The file md5 is no longer the test, on purpose**: the png deflate level changed, so the bytes differ while the pixels do not - see "The PNG writer: deflate level 6 -> 3" |
| `gate` | `check.py`, `visibility_gate.py`, `style_gate.py` | `gate selftest` PASS on all six injected breakages (GATES.md); the gate's own frame matches `main()`'s at 0 of 921600 pixels |
| `filmcheck` | `tools/film_checks.py` (35 checks) | `tools/filmcheck-parity.sh`: five flag sets (`--frames`, `--pre`, `--changes 4.0-6.0`, `--selftest 0-2,3-5`, `--sheet/--mute-sheet`) - stdout identical, report identical, exit codes equal, on the merged binary |
| `verify` | `tools/verify-export.mjs` | three cases on this binary against the JavaScript original, same files: the cheetahDusk encode (1080x1080 film at `--scale 0.6666667`, 360 frames, carrying the film's own master mix) PASS 10/10 both, a 300-frame truncation of it FAIL 3 of 10 both at exit 1, and `--loop --first-frame` PASS 12/12 both - stdout identical line for line, exit codes equal. `tools/verify-parity.sh` rebuilds that fixture from the page and re-runs all three |
| `ledger` | `tools/facts.mjs` + `tools/factsrules.mjs` | 19 real cases run today against `node tools/facts.mjs` on the same films and the same ledgers: 18 byte-identical in stdout and exit code, the 19th identical in verdict, exit code and problem count but not in the JSON parser's own error text (V8 vs serde_json) |
| `captions` | `tools/captions.mjs` | four films with captions plus a `-9x16` shape: the `.srt` and `.vtt` byte-identical, stdout identical, exit 0 both; a film with no captions prints the JavaScript's own sentence, exit 1 both |
| `mix` | `tools/track.mjs mix` (with `trackMix.mixOverTrack`, `launchSound.mixLaunch`, `sfxMix`, `sfxKit`, `sfxPhysics`, `sfxModels`, `sfxAudit`, `meter`, `delivery`, `mixDsp`, `roomSmall`) | 50 of 50 kinds and variants exact at 2.98e-08 or better (JS `renderSfx` against `mix-kit`, seed 1); a 43-cue film's effects stem 1.49e-08 and its mix 1.07e-04 (-79.4 dBFS) with identical peak and dBTP; a 200-cue 60 s film the same, at 7.30 s against the JavaScript's 13.36 s; `mix.json` byte-identical except the lufs value; refusals word for word (tuned kind, unknown kind, pre-roll before frame 0, frame past the end) |
| `cues` | `tools/cues.mjs` (+ `sheetCues`, `diffSheets` from `src/canvas-core/cues.ts`) | four films: the cue sheet byte-identical, stdout identical, exit 0 both; `--check` PASS and FAIL identical line for line (exit 0 and 1); the no-cues refusal identical, exit 2 both. One line differs on purpose - see `tools/cues-parity.md` |
| `sidecar` / `encode` | `tools/sidecar.mjs` (read) + the writer at the end of `tools/render.mjs` | the same record written by both tools from the same inputs is byte-identical: same keys, same order, one-space indent, trailing newline (diff clean). Read side: a matching file passes, a tampered file FAILS as STALE, a sidecar naming another film stops with the JavaScript's sentence |
| `cut` / `analyze` | `tools/track.mjs cut` and `analyze` (with `analyzeTrack`, `parseSegs`, `planCut`, `renderCut`) | three beds: `analyze --json` byte-identical field for field (tempo, 10 bars, sections, key, last note, stops), the human report line for line; five passing edits - one join, three joins, a fade-out, a film-length cut and a past-picture WARN - each wav sample-identical at **max |diff| 0.0** over up to 991,771 stereo frames, `cut.json` byte-identical; ten refusals identical word for word with equal exit codes (off-bar join, early outro, past the last note, music shorter than the picture, unreadable segment, no segment list, a track under 2 s); `--film films/feelscold.board.film` produces the same bytes as `--film-s 12.5`, the film's own 375 frames at 30 fps |
| `check` | `tools/track.mjs check` | nine cases on one binary against the JavaScript original, same files and same options: a mastered mp4 at -14 LUFS PASS both, a 2 s hole FAIL both, a mix shorter than the picture FAIL both, a picture with no audio stream (exit 2 both), a bare wav, `--film-s` override, and three `--json` runs - stdout byte-identical line for line and exit codes equal in all nine |
| `captions` / `cues` / `ledger` on a `.film` | `tools/caps-dump.mjs`, `tools/cues-dump.mjs`, `tools/claims-dump.mjs` | a `.film` carries its own captions, sound lines and claim lines, so those three read the film itself and need no Node dump; proved against the JSON path and against my own frame sets - see "The binary reads a .film directly" |
| `lock` | `tools/lock.mjs` | not ported, deliberately: see "What the binary refuses" below |

How one film goes through it, in order:

    # 1. render it - a described film writes one PNG per frame
    cute3d-render out/<film>.png --script films/<film>.film --frames 102
    # 2. check the cut before the whole thing is worth rendering
    cute3d-render filmcheck shot_list.json --frames frames --report /tmp/report.md
    # 3. gate the frame the renderer actually drew
    cute3d-render out/<film>.png gate
    # 4. encode it into the delivered file: the mix is mastered (loudnorm -14 LUFS, limiter, true peak
    #    read back from the encoded file), muxed, checked, and the sidecar written
    cute3d-render encode out/<film> -o out/<film>.mp4 --film films/<film>.film
    # 5. prove the file that came out is the film, and that it has not changed since
    cute3d-render verify films/<film>.film --file out/<film>.mp4 --scale 1
    # 6. prove every claim in the film has a source
    cute3d-render ledger check <film> --facts facts/<film>.json --claims claims.json
    # 7. the words a viewer reads, and the cue sheet the mix is built from
    cute3d-render captions <film> --captions captions.json
    cute3d-render cues <film> --cues cues.json

One line, if you only remember one: render -> encode -> verify is the film; filmcheck, ledger,
captions and cues are what stops it shipping if they fail. Each step stands alone, and a non-zero
exit from any of them is the film not shipping.

What the binary refuses, and why (in the tools' own voice, at exit 1 - never a pass):

- **`lock`**: `tools/lock.mjs` hashes every frame of an approved shot as the PAGE draws it. This
  renderer draws its own frames; they are close to the page's but not the same picture - **5.47 mean
  absolute difference out of 255 on the chibi scene, 0.33 on paper** (the port's own measurements,
  recorded above). A sha computed here would agree only with itself, so every approval recorded by
  the engine would read as changed and the tool would cry wolf on the films already published. The
  record stays in the engine.

Known limits, stated plainly:

- **captions and cues take their data as JSON.** `--captions` and `--cues` carry the array (or a
  film object with `meta.captions` / `cues`), because the binary carries no TypeScript bundler. A
  `-9x16` shape's captions are its own, since `reshape()` is TypeScript. Without the JSON the command
  fails at exit 1 saying so; it never writes an empty file or an empty sheet.
- **The sidecar's `meta` carries the keys the film file can state** (title, W, H, fps,
  durationFrames), not the film's whole TypeScript meta; a key it cannot state truthfully is left
  out rather than guessed, which is what `JSON.stringify` does with an undefined value.
- **The ledger cannot read a film's claims.** The JavaScript discovers them by bundling
  `src/canvas-core/<film>.ts` with esbuild and importing it; the binary has no TypeScript bundler.
  So a film needs its claims passed in: `--claims claims.json`, either the claims array itself or a
  film object with `claims` / `meta.claims`. With no `--claims` the check is a FAIL at exit 1 that
  says exactly this - a check that cannot look is never a pass. New films should therefore write
  `claims.json` beside `facts.json` and the binary reads it itself, with no Node.
- **`verify` reads the film's own size, not the command line.** A film's optional `size <W> <H>`
  line is the pixel size `verify` expects (times `--scale`); absent, it expects the renderer's
  720x1280 exactly as before, so no existing film changed. For rendering, an explicit `--size`
  still beats the line; for checking, the file on disk is the only size there is.
- **`verify` does not port three things, and says so instead of skipping them:** the sidecar checks
  (`<file>.film.json` - this renderer writes no sidecar and has no placeholder assets, so a media
  path given instead of a film exits 2 with the command to run), `meta.checks.music.track`
  provenance (the JS track/cue-sheet path this tree does not have), and `--adapter` (one way to
  read a film here; passing it exits 2 saying so).
- **`verify --fidelity-psnr` is unverified.** The check runs, but no fixture so far is a frame a
  film actually drew, so the two tools were never put on a matched source frame. It gets proved
  when a real film's own frame is drawn.
- **Contact and mute sheets are JPEGs.** Their pixels differ from PIL's encoder while every printed
  number and every verdict matches, because the check reads the frames, not the sheets.
- **Frames are resampled CatmullRom where PIL uses BICUBIC.** Every printed value still rounds the
  same; no verdict changes.

## Timing on this box (2026-12-25): where the renderer's time goes

Measured, not estimated. The box: **1 vCPU** (AMD EPYC 9655, one core exposed), **no GPU** (`/dev/dri`
does not exist), 1 GB RAM. Software rendering, one thread - there is no hardware path here and no
second core to share, so "4 workers" in the page path buys nothing on this machine and should never
be quoted as a hardware advantage. 9.4 fps is this box, not a property of the renderer.

Film: feelsColdCutaway, frames 0-102, 720x1280 on both sides (the page at `--scale 0.6666667` of its
1080x1920, which is the size this renderer draws natively). The page really drew every frame: the MP4
holds 102 frames and frames 0, 1, 2, 50 and 101 all hash differently, so nothing was reused.

    our binary, 102 frames                       per frame     total
      draw (the 2D canvas art)                     51.8 ms    5,283 ms
      camera framing (resample + 14-step search)   35.6 ms    3,633 ms
      PNG encode + per-frame log                   14.3 ms    1,454 ms
      compose canvas -> rgb                         6.0 ms      616 ms
      frame gate                                    1.0 ms      102 ms
      TOTAL                                       108.9 ms   11.11 s
      then encode to MP4 (ffmpeg, 102 frames)                  1.32 s

    the page path, same film, same frames
      draw (in page, median)                       18 ms
      PNG encode (in page, median)                 21 ms
      wall clock, render+encode                    67 ms/frame (6.87 s)
      its own clock for the same work              58 ms/frame (5.9 s)

**The gap is two stages of our drawing path, not the checks.** Drawing the art is 2.9x the page's
(51.8 vs 18 ms), and camera framing costs 35.6 ms a frame with no counterpart on the JS side at all -
the page folds the camera move into its draw call as a canvas transform, while this style redraws the
canvas and then resamples it, searching 14 times for a scale that keeps the content inside the frame.
The PNG write is faster than the page's (14.3 vs 21 ms) and the whole frame gate is 1 ms a frame, so
a faster checker would buy nothing. The gate figure was checked by measurement as well as by timing
prints: with `gate.check` disabled the same run takes 10.82 s against 11.11 s.

**Two film files in this tree were not films - RESTORED 2026-12-25 01:07.** `films/feelscold.board.film`
and `examples/false-alarm.film` were each a 281,853-byte PNG: a rendered frame had been written over
the film, the same accident that left a file named `--help` holding a PNG in the tree root. Both were
restored from the 20:51 archive (`art-engine-u13-code6-2026-12-24.tar.gz`), the last one that predates
the damage, and both now parse and render: the board film reads `FILM 7 spans, 375 frames` and draws
frame 0 with md5 `aa85fd77a8a95eb3489143472e5aa698`, the false-alarm film reads `RENDERED ... nodes=18`.
A sweep of the whole tree for files whose content is not what their name says (magic bytes against
extension) now finds none. Any board timing quoted before this point is unverifiable - including the
2.8x figure - because the film could not be run at all.

**The board film is much heavier than cutaway in our renderer, and it gets heavier shot by shot.**
`films/feelscold.board.film` declares no `size` line, so it renders at 720x1280 - the same size as the
cutaway film, and the frames on disk are 720x1280. Setup is not the cost: the first five frames take
496, 484, 492, 496, 480 ms, the same as the first shot's steady state. The whole film, 375 frames,
takes **431 s, 1,150 ms a frame on average**, and the cost climbs with every shot:

    frames   0- 48  dutch-push-in     503 ms median
    frames  48-102  dolly-zoom        724 ms
    frames 102-156  dolly-zoom        964 ms
    frames 156-192  orbit-crane      1,088 ms
    frames 192-222  orbit-crane      1,196 ms
    frames 222-270  tracking         1,436 ms
    frames 270-375  crane-pull-back  1,668 ms   (max 1,848)

The biggest camera moves are the slowest frames, which points at the camera stage rather than setup or
frame size. Any board timing from before the film was restored is meaningless: the film could not run.

**Where the camera time is, before anyone optimises it.** The 14-step search for a scale that keeps the
content inside the frame is *not* the cost: `content_inside` is four corner projections, so 14 steps is
56 projections a frame. `camera_frame` is a full resample - 921,600 output pixels, each traced and
interpolated - and it clones the whole source canvas first (`src.pixels().to_vec()`, 921,600 x 4 floats,
14.7 MB a frame). Computing the scale instead of searching it would remove 56 projections and leave the
resample untouched.

## Where the board film's time goes (720x1280, whole film)

Measured 25 Dec with timers inside `run_film` in `src/style_board.rs` (timers only, nothing drawn
differently), per frame, at 720x1280 on `films/feelscold.board.film`:

| frames   | draw    | camera search | resample | png     | other | total    |
|----------|---------|---------------|----------|---------|-------|----------|
| 40-49    | 353.9   | 0.0           | 28.3     | 137.1   | 7.7   | 527      |
| 88-97    | 559.4   | 0.0           | 29.3     | 135.4   | 7.8   | 732      |
| 200-229  | 1041.5  | 0.0           | 28.1     | 132.8   | 7.6   | 1210     |
| 300-309  | 1502.4  | 0.0           | 28.5     | 121.5   | 7.6   | 1660     |

- The drawing (`draw_from`) is 67% to 90% of the frame and it grows across the film.
- The camera search (`content_inside` bisection, 14 steps) is under 0.05 ms a frame: on this film the
  content box fits from the first probe, so there is nothing to win there.
- The resample (`camera_frame`) is a flat 28 ms, 2.4% of the slowest frame. Removing the 14.7 MB
  `to_vec()` copy inside it is worth 0.36 ms a frame, measured directly (200 reps of the same
  allocation and copy): 0.14 s over the whole film, which is nothing: a cleanup, not a speedup.
- The PNG write is a flat 121-137 ms a frame, up to 26% of the cheapest frame, and it is the second
  largest cost in the film.
- So the number to attack is `draw_from`, not the camera.

## The texture pass, bounded to what a group drew (in the tree)

`Board::group` runs `texpass::tooth` over its layer, and the pass only multiplies by a tile's alpha -
so it cannot change a pixel whose alpha is zero, and a group's layer starts empty. It now runs over
`Canvas::content_box`, the box the group actually drew into, instead of the whole canvas.

| | whole film | per frame | drawing | tooth | blur | png |
|---|---|---|---|---|---|---|
| before | 204.54 s | 545 ms | 382.7 ms | - | - | 125.4 ms |
| after | 172.28 s | 459 ms | 300.3 ms | 174.3 ms | 189.2 ms | 122.7 ms |

- 375 of 375 frames byte-identical, beat boundaries checked on the frame before, on and after.
- Cumulative on this film: 431.23 s -> 172.28 s, 2.50x.
- The argument is exact rather than a tolerance: premultiplied colour is zero where alpha is zero, and
  the tile is indexed by absolute x and y, so the boxed pass is the same work inside its box.

## The boil now cycles every 16 frames (decision, 25 Dec)

`pen()` jitters a stroke by `js_u32(seed * 911 + b)` with `b = frame / 4` - a new hand boil every fourth
frame, advancing forever, so no two frames ever repeated. It is now `b = (frame / 4) % 4`: four distinct
jitters that cycle, so the board repeats exactly every 16 frames.

- Why: with no repeat the beat cache could only ever reuse a board inside one group of four frames.
  With the cycle, and one cached board per boil phase, it reuses across the whole film.
- What it bought, whole board film at 720x1280, one continuous process: 172.28 s -> 130.25 s, cache
  reuse 278 of 375 -> 347 of 375, drawing 300.3 -> 187.2 ms a frame. Cumulative tonight: 431.23 s ->
  130.25 s, 3.3x.
- What it costs: this is a LOOK change, approved by the user after seeing a side-by-side clip. The lines
  on a board now wobble in a 16-frame cycle instead of never repeating, and any new film compared with
  an old one will show that. The four phases are genuinely different jitters - the four frames of one
  cycle are four different images - so it is a cycle, not a freeze.

### How a look change is proved (different from a pixel-identical change)

There is no byte comparison against the old frames here, on purpose: the frames are supposed to differ.
What was proved instead, on the delivered tree at 720x1280:
- stability: the same build rendered twice gives 375 of 375 frames byte-identical between the runs;
- the gates still pass on every frame of the film;
- the cycle is four distinct phases and the period is 16 frames, from `b = (frame / 4) % 4`.
A pixel-level repeat test - frame N and frame N+16 identical - is not possible on this film, because
every shot animates continuously and the in-progress beat differs between any two frames.

## The binary reads a .film directly (25 Dec)

`captions`, `cues` and `ledger check` used to need a JSON dump out of Node (`caps-dump.mjs`,
`cues-dump.mjs`, `claims-dump.mjs`) because the binary carries no TypeScript bundler. A `.film` already
states its captions on its `shot` lines and its cues on its `sound` lines, and it can now state its
claims on `claim` lines, so those three subcommands read the film itself whenever the name ends in
`.film`. Any other name still needs the dump and says so, in the same words as before.

- **The render path did not move.** Board film 375 of 375 frames md5-identical to the frame set my own
  binary wrote before the patch, cutaway 102 of 102, one continuous process each side. A patch that
  touches `style_board.rs` is not accepted on anyone else's md5s, so this is my own reference set.
- **Parity: `tools/parity-all.sh` PASS** on the merged binary, all nine suites (the mix table is the
  ninth, wired 25 Dec), including the three
  that own these subcommands.
- **A film with old-style sound lines only still reads the same.** `films/feelscold.board.narration.film`
  has seven `sound <frame> <file> <gain>` lines and no new keys. Its cue sheet from the `.film` is
  byte-identical to the same cues handed in as JSON through the path that already had parity with
  `cues.mjs`: same frame, name, `t`, sound, absent sync, same order. `cues --check` PASS, 7 of 7.
- **Claims:** `claim "<text>" where=on-screen|narrated` gives the same verdict as `--claims` on the same
  facts file - PASS, 7 claims; an unknown key refuses with the film and the line number.
- **Additive keys** on a sound line are `key=value`: `kind`, `variant`, `gaindb`, `x`, `role`, `label`.
  A film using them parses, cues to 7 cues and renders; a malformed key refuses by name and line.
- A caption's ` | ` is the renderer's two-line marker (see `style_board.rs`), and the caption reader
  flattens it to a space on purpose: the `.srt`/`.vtt` writer re-wraps by width and ignores author line
  breaks (`wrap` in `avsync.mjs`: 42 characters, two lines at most), which is what the engine's own
  sidecar does. The words match the picture; only the author's break does not survive into the sidecar.

## The PNG writer: deflate level 6 -> 3 (proved at the pixel level, 25 Dec)

Attribution first, timers around each part of `write_png` on one 720x1280 board frame (`CUTE3D_PNGTIME`):

| part of the write | ms a frame |
|---|---|
| raw RGBA -> zlib deflate (level 6) | 119.7 - 122.7 |
| filter byte, chunk headers, CRC | 1.2 - 1.4 |
| file write | 0.1 |
| the pixel buffer handed in | 0.1 - 0.4 |

So the 121-137 ms the frame profile called "png" was the deflate, and nothing else in the write was worth
looking at. Level sweep on the same frame, same code:

| deflate level | deflate ms a frame | file size |
|---|---|---|
| 1 | 11.8 - 12.0 | 1.02 MB |
| 3 | 31.5 - 32.6 | 659 KB |
| 6 | 121.9 - 123.0 | 627 KB |

**Level 3 is the change.** 5% larger files for a quarter of the time; level 1 is another 20 ms faster but
writes 62% larger files, and the frames and the archive are what the pipeline hands around. Nothing else
about the encoder moved - same filter, same chunks, same order.

| | whole film | per frame | png stage |
|---|---|---|---|
| board, before | 130.25 s | 347 ms | 124.2 ms |
| board, after | 95.74 s | 255 ms | 32.0 ms |
| cutaway, before | 103.8 - 104.4 ms | - | 15.4 ms |
| cutaway, after | 88.1 ms | - | 7.5 ms |

The board row is `films/feelscold.board.film`, 375 frames at 720x1280, one continuous process each side;
the cutaway row is `films/feelscold.cutaway.film`, 102 frames at 720x1280, twice back to back (88.1 ms a
frame both times). Cumulative tonight on the board film: 431.23 s -> 95.74 s, 4.5x.

**How this change is proved, and why the old proof would have been wrong.** A png that compresses
differently is a different file with the same image, so the frame md5s that prove every other change in
this file stop being the right test here - they would report 375 of 375 frames changed and mean nothing.
So the proof is at the pixel level instead: every frame decoded with PIL, converted to RGB and compared
byte for byte.

- board: 375 of 375 frames, 0 differing pixels, against the level-6 frame set of the same build.
- cutaway: 102 of 102 frames, 0 differing pixels, against the level-6 set; and the two new runs are 102
  of 102 identical to each other.
- The file md5s of the same frames do differ, which is the point: it is the bytes that changed.

From here, any change inside the PNG encoder is proved this way - decode both and compare pixels - and
not by md5. Every other change in this file is still proved by md5.

## The blur cannot be bounded: verdict, do not re-open (25 Dec)

`Canvas::blur` is 189.2 ms a frame over 4.5 calls and it stays that way. Bounding it to the group's box
cut it to 58.9 ms and moved pixels, and the reason is now understood well enough to say it cannot be
done as a bounding exercise at all:

- A box blur spreads content past any finite dilation. Three passes of radius k spread 3k, but the
  values at the edge of a dilated box are not zero - they decay and never reach zero - so truncating
  the box always drops a real tail.
- Measured in a standalone two-pass test (200x150 canvas, content at columns 80-120 rows 60-100, k=4,
  box dilated by 3k+2 = columns 66-134 rows 46-114): 18,474 of 120,000 floats differ between the
  full-canvas pass and the boxed pass. The first is at x = 134, the box's own edge, where the full pass
  reads 1.0e-9 and the boxed pass reads 0.
- An earlier note in this file said dilation made the boxed blur exact. That was wrong and the test
  behind it was empty: the canvas was 40x30 and the dilation covered all of it, so nothing was
  restricted. The numbers above are from a canvas where the restriction is real.
- Conclusion: 189.2 ms of blur that ships correctly beats 58.9 ms that does not. If someone wants the
  blur cheaper, the way in is the passes themselves (a separable box blur over a sub-rect whose edge
  values are computed from the same full-canvas recurrence), not a bounding box.

## The boil now cycles every 16 frames (decision, 25 Dec)

`pen()` jitters a stroke by `js_u32(seed * 911 + b)` with `b = frame / 4` - a new hand boil every fourth
frame, advancing forever, so no two frames ever repeated. It is now `b = (frame / 4) % 4`: four distinct
jitters that cycle, so the board repeats exactly every 16 frames.

- Why: with no repeat the beat cache could only ever reuse a board inside one group of four frames.
  With the cycle, and one cached board per boil phase, it reuses across the whole film.
- What it bought, whole board film at 720x1280, one continuous process: 172.28 s -> 130.25 s, cache
  reuse 278 of 375 -> 347 of 375, drawing 300.3 -> 187.2 ms a frame. Cumulative tonight: 431.23 s ->
  130.25 s, 3.3x.
- What it costs: this is a LOOK change, approved by the user after seeing a side-by-side clip. The lines
  on a board now wobble in a 16-frame cycle instead of never repeating, and any new film compared with
  an old one will show that. The four phases are genuinely different jitters - the four frames of one
  cycle are four different images - so it is a cycle, not a freeze.

### How a look change is proved (different from a pixel-identical change)

There is no byte comparison against the old frames here, on purpose: the frames are supposed to differ.
What was proved instead, on the delivered tree at 720x1280:
- stability: the same build rendered twice gives 375 of 375 frames byte-identical between the runs;
- the gates still pass on every frame of the film;
- the cycle is four distinct phases and the period is 16 frames, from `b = (frame / 4) % 4`.
A pixel-level repeat test - frame N and frame N+16 identical - is not possible on this film, because
every shot animates continuously and the in-progress beat differs between any two frames.

## The blur, bounded: attempted, moved pixels, NOT in the tree

The other half of the same group cost is `Canvas::blur` - 189.2 ms a frame over 4.5 calls. Bounding it
to the group's rows and columns cut it to 58.9 ms a frame and moved pixels: at frame 300 nothing
differed, at frame 301 two pixels differed by 1 of 255. Not a structural error, a rounding one, and
still a moved pixel, so it is reverted and the full-canvas blur is what ships.

Why the rows/columns restriction should have been exact: a row outside the content box is all zeros,
so the horizontal pass writes zeros for it; a column outside the box is all zeros for the same reason.
What is not yet explained is where a 1-LSB difference comes from. The passes keep the canvas-origin
accumulator, so clamping and the running sum are unchanged - something subtler is going on, possibly
the accumulator's own drift being sensitive to which rows were computed. Do not retry this blind: the
next attempt should first reproduce the 1-LSB difference in a standalone test of the two passes.

## Building from the archive

The archive `cute3d-render.zip` in the Drive folder carries BOTH trees, laid out the way the manifest
wants them: `cute3d-render/` and its sibling `cute3d-text/cute3d-text/`, because `Cargo.toml` needs
`cute3d-text = { path = "../cute3d-text/cute3d-text" }`. Measured 25 Dec, unpacked into an EMPTY
directory with nothing else supplied: 292 files, 1.6 MB, clean `CARGO_TARGET_DIR`,
build 197 s from cold, `tools/parity-all.sh` PASS on every suite, and the whole board film proved
375 of 375 frames byte-identical in 207.30 s.

Before that it did not build at all: the earlier archive carried the renderer alone and stopped with
"no targets specified in the manifest", which is cargo reporting the missing sibling, not a fault in
the renderer. Anything the archive needs must be inside it.

Licences: `cute3d-text` is this project's own crate. The third-party pieces travel with their
licences inside the archive - `cute3d-text/cute3d-text/fonts/LICENSE-poppins` (Poppins, SIL Open Font
License) and `cute3d-render/assets/fonts/LICENSE-IBMPlex.txt`.

## The beat cache (in the tree)

A finished beat is final - progress 1.0, no longer moving - so the frame loop caches the finished part
of the board and redraws only the beat still being drawn. Whole film, 375 frames, 720x1280, one
continuous process each side, against the frame set the previous build produced:

| | whole film | per frame | drawing | png |
|---|---|---|---|---|
| before | 431.23 s | 1150 ms | ~1000 ms | ~130 ms |
| after | 204.54 s | 545 ms | 382.7 ms | 125.4 ms |

- 2.1x on the whole film, 375 of 375 frames byte-identical, every beat boundary (48, 102, 156, 192,
  222, 270) checked on the frame before, on and after.
- The ceiling is the boil: `pen()` re-jitters every stroke by `(frame / 4)`, so the board only repeats
  for four frames at a time. 278 of 375 frames reuse a cached board - about 74% of the drawing is
  cacheable and the rest is the look, not a miss.
- The png write is now a quarter of the frame (125 ms) and is the next largest cost after the drawing.
  (Measured before the png change; it is 32 ms now - see "The PNG writer: deflate level 6 -> 3" below.)

### What the drawing cost actually is

The board accumulates beats: every beat whose start has passed is drawn again on every frame, at its
final progress once it has finished. So the per-frame cost tracks how many beats are on the board, not
how far into the film the frame is:

| frames  | beats drawn | ms per beat | ms a frame in beats |
|---------|-------------|-------------|---------------------|
| 40-47   | 1.00        | 215.9       | 215.9               |
| 300-307 | 8.00        | 171.2       | 1369.3              |

- Not accumulation across frames: a process started fresh at frame 300 costs the same as frame 300
  reached through the film, 1471.5 against 1502.4 ms of drawing a frame. The growth is content - eight
  beats on the board instead of one - not state.
- The waste that is left: a finished beat is static (progress 1.0) and is still re-rasterised on every
  later frame. Caching completed beats would remove most of the cost, but it changes what a frame
  depends on, so it is the kind of change that needs the whole-film proof and it will move the chunked
  render's state zones. Not done.
- `draw_from` has no thread-local state and every drawing call seeds its own RNG from the beat's seed,
  so the drawing is a pure function of (beats, frame). It does not explain the chunked-render
  difference; the camera amplitude rate limit does, see above.

## Chunked rendering: the camera amplitude ramp (fixed)

Measured 25 Dec on the restored board film, `films/feelscold.board.film`, 375 frames at 720x1280,
scene `board`, default `transition cut` (that film has no fade and no cross, so this is not a fade).

- Rendering a sub-range in its own process does not give the same bytes as the same frames rendered
  in a continuous run. Measured against one continuous 0..375 run:
  - a process started at 40 reproduced frames 40-79 exactly;
  - a process started at 60 differed on frames 60-87;
  - a process started at 80 differed on frames 80-87;
  - a process started at 90 reproduced frames 90-159 exactly;
  - a process started at 120 differed on frames 120-141.
- The mismatch is real, not compression noise: up to 700k of the 921,600 pixels differ, mean absolute
  difference up to 5.7 and peak 190 per channel. It ends abruptly, not gradually - at frame 87 the
  mean is 0.75, at frame 88 it is exactly 0.
- So some of the board's per-frame drawing depends on state built up inside the process, not on the
  frame number alone. The cause is NOT identified; nothing here is a diagnosis.
- FOUND, and it is deliberate: the camera amplitude rate limit. `run_film` solves a camera amplitude
  per frame (`lo`, how far the shot's authored move may be applied) and rate-limits it across frames -
  it may rise at once but falls by at most 0.03 a frame - in `prev_lo`, which lives for the whole run.
  A process started mid-shot seeds `prev_lo` from that frame's own solve, so its ramp is a different
  series from the continuous run's and the camera sits at a different zoom. Measured applied amplitude
  at frame 60: 0.939939022 from a process started at 58, 0.898283720 from a start at 59,
  0.791320801 from a start at 60. Only the first reproduces the continuous run's frame 60.
  The differing frames therefore end where the rate-limited ramp meets the unclamped solve (when the
  move rises again), which is why the mismatch stops abruptly rather than fading - at 88 and at 142 in
  this film. It is a zoom difference, not a stray buffer: up to 700k of 921,600 pixels move.
- With the camera stage skipped the difference disappears entirely: frames 60 from starts at 58, 59
  and 60 are byte-identical, so the drawing and the resample code are pure and the amplitude is the
  only carried value.
- An earlier note in this file said the rate limit had been ruled out. That was wrong: the check
  compared `CUTE3D_CAMREPORT`'s series, which solves with a 6 px margin and prints the value before
  the rate limit, against a render that uses a 12 px margin. The measurement above is from the real
  path.
- What follows, and it matters:
  - chunked or split rendering - the obvious way to use more cores - cannot be trusted as it stands;
    the frames between a chunk's start and the next state boundary are suspect.
  - a single frame rendered on its own does not prove what the film renders at that frame.
  - a proof of any renderer change has to be one continuous process over the whole film, or chunk
    boundaries placed outside the state zones above.
- Scope measured: scene `board` only. The other styles (`blocky`, `paper`, `props`, `textures`,
  `cutaway`, `sticker`) were not tested for this and are not claimed either way.
- FIXED. A run that starts mid-shot now replays the shot's amplitude ramp from the shot's first
  frame before it draws anything and seeds `prev_lo` from where that replay lands, so a chunk starts
  from the same amplitude a continuous run would have reached. The solve is microseconds a frame, so a
  shot's worth of replay is unmeasurable. A continuous run is unchanged by construction (its first
  frame is the shot's first frame, so the replay is empty), and a chunked run now reproduces it:
  frame 60 comes out byte-identical from processes started at 58, 59 and 60, and a chunk of 88-141
  started at 88 matches the continuous run frame for frame. Split rendering is safe as a result - the
  beat cache's own state is keyed on (boil group, beats finished), both of which are functions of the
  frame number, so it does not depend on where a run started either.

## The sound mix, ported (25 Dec, one of three parallel ports)

`tools/track.mjs mix` is now `src/mix.rs`: the cue sheet's effects over a music bed, panned to where
they happen, the bed ducked under each cue, every cue measured against the ducked bed at its own
moment and raised until it is heard (at most +8 dB, then it fails), the whole mix through the delivery
master, out as one 32-bit float wav plus `mix.json` in the engine's shape. The three rules the
JavaScript enforces survive at the same places: a tuned kind under a track is refused with the
JavaScript's own words, every placed sound's pitch salience must stay under 0.5 unless the cue says
why, and the music may not end before the picture.

Proved the way the ledger and cues were proved, from the JavaScript as the oracle (`MIX-PARITY.md`):
50 of 50 kinds and variants at 2.98e-08 or better, a 43-cue film's effects stem at 1.49e-08 and its
mix at 1.07e-04 with identical peak and dBTP, a 200-cue 60 s film the same in 7.30 s against the
JavaScript's 13.36 s, `mix.json` byte-identical except the loudness measurement, and the refusals
word for word. Eleven bugs were found on the way; all but one were rng order or a default, and one was
the legacy-routing condition (`(!sfxVersion || !defaultPhysical.includes(kind))` collapsed to `&&`),
which had four kinds rendering the wrong sound while every other number looked right.

Two things this deliberately does not do: `cut` (analyse a track and cut it by bars) and `master`
(loudnorm and the true-peak loop over the encoded picture). Both stay with the JavaScript for now, so
a film's sound is two tools until they land: `track.mjs cut` for the bed, `cute3d-render mix` for
everything after it. A .film cannot state a tempo, so a cue that snaps to the beat grid reads `bpm`
from the cue sheet (`--bpm` overrides) and refuses, with a sentence that says where to put it, when
there is none.

**What the film-level proofs rest on.** One film in this tree declares cues - `films/feelscold.board.narration.film`,
seven `sound` lines - and its sheet reads and checks (7 cues, `cues --check` PASS 7 of 7), but the seven
wavs it names are not in the tree, so it cannot be mixed end to end here. The cue sheets the mix was
proved on are therefore synthetic: 4 cues, 43 cues and 200 cues over a bed, built for the test. The mix
is proved against `track.mjs` on those sheets, and the routing case is proved on a one-cue sheet. When
the narration film's audio is in the tree, it gets the same treatment and this note goes away.

## Styles as data (2026-12-25): a new look without node

A style can now be a FILE the shipped binary reads at run time. The facets were already data in
`src/style_facets.rs`; that table was GENERATED from the engine's TypeScript `STYLES` table, so
touching a look meant node + esbuild + tsc. Now:

    cute3d-render <out.png> --style gouache --styles-dir styles           # a style from a folder
    cute3d-render <out.png> --style-file styles/gouache.style.json        # one file
    style_plate --style-file f.json --lens frame.png --out styled.png     # a style over a frame

- **Format `cute3d-style/1`** (src/style_data.rs): bg, ordered `[key, colour]` palette pairs, tonal
  stops + levels + invert, edge rule, shade rule, type rule, texture (grain/paper/speckle/dust/
  vignette + optional halftone/misprint/sheen), overlay, cost, slug (it seeds the texture RNG).
  Unknown keys are an ERROR: a style is judged by eye, so a silently-ignored typo is a look that is
  quietly not the one asked for. Full spec: STYLE-DATA.md.
- **Coverage is measured, not claimed:** `tools/style-data-parity.sh` dumps every row, re-loads it and
  compares `cmp` byte-for-byte. 25 of 36 rows: identical. The 11 that are code are named with the
  reason and REFUSED if a file claims one (gap 1 lists them and says why).
- **New style authored as data only:** `styles/gouache.style.json` (matte poster paint: plaster
  ground with paper fibre, six flat tonal steps, thin painted edge, soft shade, light vignette). Plate
  and film: STYLE-DATA.md, `tools/style-film.sh <style.json> <film> <outdir> [frames]`. The demo film
  is the cutaway film `films/feelscold.cutaway.film` (102 frames): its flat HUD blocks suit the look,
  where the chalk board film did not.
- **Wiring:** `mod style_data` comes from build.rs (every `src/style_*.rs` is auto-registered, so a
  hand-written `mod` line collides with the generated registry), main.rs gains only the
  `style_data::bootstrap(&args)` call at the top of `main`, and `style_styleset.rs` asks
  `crate::style_data::by_id` instead of `crate::style_facets::by_id`. `style_facets.rs` was not
  hand-edited.
- Known limit, unchanged: the port's four baked faces mean type was never pixel-comparable with the
  engine's CSS stacks, and no plate draws text, so these numbers are geometry, tone, edges and
  texture, not letterforms.

## 2D style path (25 Dec 2026) - state of THIS tarball

Parent tree: `art-engine-caption-fix-2026-12-25-merged.zip` (Everything Channel Daily, 25 Dec 18:04),
which is itself the BASE caption-fix tree plus two fixes (native moving props crate/box/table/ball, and
the caption overlay scaled to the film's real size, fw/720 and fh/1280).

Added here: the 2D layer-compositing path, `src/style_2d.rs`, `src/style_2d_look.rs`, `src/fx2d.rs`,
`assets2d/char/sara/character.json`, and the three proof films `films/proof-{issen,cartoon,shader}.2d.film`.
Loader arms added in main.rs so a film can say `style issen|cartoon|shader` and use the 2D directives
(bg, layer, vfx, char, expr, blink, talk, light, closeup, fx, cam zoom/pan/shake, quoted caption);
`2d` is in FILM_SCENES. build.rs registers the pass automatically because style_2d.rs implements the
style contract (wants / is_pass / run_ctx).

Proved in this tree, all three styles: issen 120/120, cartoon 120/120 and shader 120/120 frames, every
frame 2D GATE PASS, and every frame byte-identical (cmp, 0 differ) to the frames of the shipped style
pack 1w9WkaN0vqP_z6Qeis1c1VO1z-u9bgQo6. The three styles are selectable by name - `style issen`,
`style cartoon`, `style shader` - and drive the same 2D path, so the rig, camera, blinks, caption and
the frame gate all still work, and the renderer is not forked per style.

Render time, same film, same size, box otherwise idle: 495 ms/frame on the caption-fix BASE against
524 ms/frame here, about 5.8% more, spent on the caption overlay rescaling to the film's real size and
on the moving props. The 2D proof films are ~1.3 s/frame in all three styles.

The 2D path draws its own caption, so the caption-overlay scaling fix above does not affect 2D films:
they sit at about 83% of frame height by their own placement.

Known defect in the 2D look layer, kept on purpose and documented in src/style_2d_look.rs: a 7x7 black
block beside the character's right hand at frame 20 of the proof in issen and cartoon. Three removal
rules were measured and all three failed (mass rule, erosion, raw-edge component floor); the block is a
2 px stray dash in the source art that the thicken step inflates. The clean fix is to remove the dash
from the art.
