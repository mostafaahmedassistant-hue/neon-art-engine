# Style engine: how to build, render and measure a style plate

Everything here is proved against a reference rendered from the engine's own 0.18.0 TypeScript, at
720x1280, frame 0, detail 1. There is no per-style frame size: a style is a lens over a vertical scene.

## 1. The files

| file | what it is |
|---|---|
| `src/style_facets.rs` | the 36 styles as data: palette, ground, tonal ramp + levels + invert, edge rule, shade rule, type rule, texture rule, overlay, cost, credit, `custom`, `stateful`. GENERATED, never hand-edited. |
| `src/style_engine.rs` | the five stages, the tonal LUT, `style_type`, `PassOpts` (with the previous-frame hook), `PLATE_T`/`PLATE_PROBE`. |
| `src/style_edges.rs` | the five edge rules: none, ink, white, chalk, paper. |
| `src/style_overlays.rs` | the eleven overlays: blueprint, isoGrid, bauhaus, panel, board, swissGrid, ruled, dossier, bento, contour, sunburst. |
| `src/style_passes.rs` | the eleven custom passes. `ported(id)` decides whether `--list` may claim a number for one. |
| `src/bin/style_plate.rs` | the proof binary. No per-kit match arm, so it cannot collide with a kit agent. |
| `harness/<style>/plate.ts` | the style-free base drawing, drawn with the engine's own modules. |
| `harness/<style>/build.sh` | re-renders that style's 0.18.0 reference. |
| `harness/<style>/measure.py` | the bbox guard and the diff, with the ink coverage. |
| `harness/gen_facets.py` | regenerates `style_facets.rs` from the engine's STYLES table. |
| `REGISTRY.md` | every measured number, and the two things to read before trusting one. |

## 2. Regenerating the facet table

    cd <engine 0.18.0 source>            # the dir with package.json 0.18.0
    npm install --no-save --legacy-peer-deps --no-audit --no-fund esbuild@0.25.12 typescript@5.9.3
    cp <this tree>/harness/dump-styles.ts .
    ./node_modules/.bin/esbuild dump-styles.ts --bundle --platform=node --format=cjs --outfile=/tmp/dump.cjs
    node /tmp/dump.cjs > /tmp/styles.json
    python3 <this tree>/harness/gen_facets.py      # reads /tmp/styles.json, writes src/style_facets.rs

`dump-styles.ts` drops every function-valued field (the eleven `pass` bodies) and keeps everything else,
so the table carries the facets and the `custom`/`stateful` flags without the code.

## 3. Rendering a style plate

    export PATH=$HOME/.cargo/bin:$PATH
    export CUTE3D_FONTS=$PWD/assets/fonts          # WITHOUT THIS canvas::text draws NOTHING, silently
    cargo build --release --bin style_plate
    ./target/release/style_plate --list
    ./target/release/style_plate --style flatVector --out /tmp/flat.png
    ./target/release/style_plate --style flatVector --compare harness/flatVector/engine-reference.png

`--compare` prints, in this order: the subject box of both pictures (the guard - if they disagree by more
than a few pixels the plate is a different drawing and the diff is meaningless), then MEAN, MAX, the share
of channels over 2 levels, and the ink coverage of each picture.

## 4. Rendering the reference

    cd <engine 0.18.0 source> && npm install --no-save --legacy-peer-deps ... esbuild typescript
    ./node_modules/.bin/esbuild <tree>/harness/flatVector/plate.ts --bundle --format=iife \
        --outfile=<tree>/harness/flatVector/plate.bundle.js
    cd <tree>/harness/flatVector
    google-chrome --headless=new --disable-gpu --no-sandbox --hide-scrollbars \
        --window-size=720,1280 --force-device-scale-factor=1 \
        --screenshot=engine-reference.png "file://$PWD/index.html?style=flatVector"

The same page renders all 36 (`?style=<id>`), so all references come from one bundle:
`cat ids.txt | xargs -P 4 -I{} sh -c 'google-chrome ... --screenshot=/tmp/refs/{}.png "file://.../index.html?style={}"'`
takes 68s for 36. The script tag must be at the END of `<body>`; in `<head>` it runs before `document.body`
exists and you get a blank black screenshot. `--enable-logging=stderr` plus grep CONSOLE finds that in one run.

## 5. The five traps, all of which have already cost a number

1. **The edge ink scale.** `style_edges::blend` takes a 0..1 colour and writes into a 0..255 frame. Forget
   the 255 and every edge rule draws BLACK whatever colour the style declares, which looks plausible and
   hid inside ten styles' numbers.
2. **The blend mode does not survive `save`/`restore` in the old tree.** In v2 it does. Anything that sets
   `Blend::Multiply` and relies on `restore()` must set `Normal` itself on any tree that predates v2.
3. **Premultiplied gradients.** A canvas gradient interpolates stops premultiplied, so a stop that fades to
   `rgba(0,0,0,0)` hands the blend the stop's colour TIMES the fade, not the full colour at a shrinking
   alpha. Blending the full colour made the sheen twice as strong as the engine's.
4. **A missing font is a silent nothing.** `canvas::text` returns 0 and draws nothing. Set `CUTE3D_FONTS`.
   If a label is blank, check the face resolved before hunting a layout bug.
5. **A mean is only as good as the ink.** A nearly empty plate scores beautifully because two nearly empty
   pictures agree everywhere. Print the ink coverage and refuse a number that is well under its reference's.

## 6. Adding a custom pass

Write it in `src/style_passes.rs`, match it on `style.id`, and add the id to `ported()`. The signature is
`run(c: &mut Canvas, style: &Style, frame: u32, o: &PassOpts)`; `o.detail` is the engine's detail, and
`o.draw_inner` is the previous-frame hook (only videoFeedback may use it, and it must draw by FRAME NUMBER,
never a clock). A pass replaces the generic pipeline entirely: read the frame with `style_engine::read_frame`,
work in pixels, write it back with `write_frame`, and use the style's own palette for colour.
