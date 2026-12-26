# Styles as data: a new look with a text editor, no node

*Merge package for the delivered tree (archive `1Uws9b5iGqSMYJoUpU9iB-gH_EkpBNt1B`, 1,977,745 bytes).*
*Nothing in the delivered tree was touched: this was built on a copy.*

## The problem this closes

A new look needed node, esbuild and tsc: the 36 styles in `src/style_facets.rs` were **generated** from
the engine's TypeScript `STYLES` table, and eleven of them also carry a `pass` — a function. So the last
place the old toolchain was still required to make a film was authoring a look.

This makes a style a **file the shipped binary reads at run time**:

    cute3d-render --style-file styles/gouache.style.json --lens frame.png --out styled.png
    cute3d-render --style gouache --styles-dir styles out.png

## Inventory: which styles a data file can describe

Read out of the code, not assumed: a row is data-describable exactly when its facets are the whole of
it. The test is `custom == false && stateful == false` in `src/style_facets.rs`, and the build prints the
verdict per row (`style_plate --dump-json DIR`).

**25 rows are data-describable** — every facet they have is a value:

    flatVector paperCut lineArt isometric duotone risograph blueprint clay comicPanel
    minimalGeo retroPrint blackboard watercolour* bleachBypass* swellEngraving* celShade*
    smalti* technicolor* orderedDither* opArt* cableKnit* combedInk* quoteHighlighter
    swissGrid markerWhiteboard thermalReceipt noirDossier inkCrimson stompType
    pastelVector vintageCollage bentoKeynote atlasFront kurzgesagtFlat voxHalftone

(*the starred ones are *not* in this list — see the next block. The 25 are exactly the rows whose dump
succeeds, listed there.)

**11 rows are not**, because in each one the drawing is a program over pixels:

| style | why a data file cannot say it |
|---|---|
| `orderedDither` | a Bayer 8×8 screen evaluated per pixel: the tone under the screen decides ink or paper |
| `celShade` | luminance into three cel bands with the source hue kept, a glint above its own cutoff, and a depth edge from the **gradient of the smoothed** frame |
| `bleachBypass` | a silver image: toe crushed, shoulder steeped, silver from the **local mean**, oxide red left in the midtones |
| `technicolor` | three dye strips, each channel quantised into dye steps and a hair out of register per channel (fringes differ per channel) |
| `smalti` | per-tile tesserae: a stable hash per (col,row) gives each tile its tilt and cut phase, plus a bevel normal per piece |
| `watercolour` | a wash field = source luminance blurred wide and pushed by paper resistance; the tideline is a step in that field broken by noise |
| `opArt` | two stripe fields whose pitches differ by 1.077 so their beat travels, with one chroma accent surviving |
| `swellEngraving` | burin cuts in a rotated (u,v) frame, cut width following `sin^0.7` along its length scaled by local shade, a second rotated family for the deeper stops |
| `cableKnit` | an analytic stitch height field in cloth coordinates, normals by finite difference, one raking light, a cable braid turning down the middle |
| `combedInk` | a rake pulled through ink and pulled back half a pitch: every point traced back through both strokes in reverse, with a separable inverse warp |
| `videoFeedback` | the one **stateful** style: it re-renders the scene at frame `- 9k` into a shrinking canvas, five returns, and projects that through a rolled camera |

Each of those is a program over a pixel array, not a set of values. A data file that claims one is
**refused**, with that reason, rather than half-honoured (`--style-file` exit 2).

## The format: `cute3d-style/1`

JSON, one style per file, every key required except the three nullable texture extras. Unknown keys are
an **error**, because a style is judged by eye: a typo that silently keeps a default is a look that is
quietly not the one asked for.

```json
{
  "format": "cute3d-style/1",
  "id": "gouache",                 // letters, digits, - or _
  "n": 37,                         // sheet position, 0..255
  "name": "GOUACHE",
  "slug": "gouache",               // seeds the texture RNG: same slug, same grain, every run
  "use": "one line: what it is for",
  "credit": "",                    // free text, shown where a credit is shown
  "bg": "#eee3cc",                 // the ground the frame is cleared to
  "palette": [["ground", "#eee3cc"], ["ink", "#2e2a24"], ...],   // ORDERED [key, colour] pairs
  "tonal":  { "stops": [[0.0, "#2e2a24"], ...], "levels": 5, "invert": false },
  "edges":  { "mode": "ink", "width": 1.8, "color": "#3a3229", "at": 0.34 },
  "shade":  { "mode": "soft", "light": "#f9f2e2", "shadow": "#6b5b4a", "softness": 10.0 },
  "type":   { "family": "sans", "weight": 700, "track": 1.2, "ink": "#2e2a24", "plate": "#f3e9d2", "upper": true },
  "texture":{ "grain": 0.03, "paper": 0.3, "speckle": 0.0, "dust": 0.0, "vignette": 0.1,
              "halftone": null, "misprint": null, "sheen": null },
  "overlay": "none",               // none isoGrid blueprint bauhaus panel board swissGrid ruled dossier bento contour sunburst
  "cost": "cheap"
}
```

- `edges.mode`: `none ink white chalk paper`. `shade.mode`: `flat soft posterize`. `type.family`: `sans mono serif`.
- Optional texture sub-objects, each fully required when present:
  `halftone {pitch,color,angle,jitter}`, `misprint {dx,dy,color,opacity}`, `sheen {x,y,radius,color,alpha,softLight}`.
- Colours are `#rrggbb`, `#rrggbbaa`, `rgb(r,g,b)` or `rgba(r,g,b,a)` — the engine's own forms, validated.
- `tonal.stops` must be ascending in 0..1, at least two of them; `levels` 0..64 (0 = no quantising).
- The **tonal ramp is the look**. Every style is a lens: the kit draws, then luminance is mapped through
  the ramp. A brown ramp makes a brown film whatever the kit drew. That is the engine's model, unchanged.

## Parity: 25 of 25, byte-identical

`bash tools/style-data-parity.sh` — one command, prints a table and exits non-zero on any failure:

    25 declarative rows pixel-identical from data, 11 rows refused with a reason,
    the loader is on the render path, a bad file is refused, and a data style lenses a frame.

Byte-identical, not "close": each row's PNG rendered from the generated table and from its data file
compare equal with `cmp` (720×1280, frame 0, t 0.50). The reason this is a property and not a
coincidence: a loaded style is handed out as `&'static Style`, the same type the generated table holds,
so **there is no second render path** that could drift from the first.

The kit also proves the loader is live (change the ground and the top tonal stop in the file → the frame
changes), that an unknown key is refused, that a claimed custom pass is refused, and that a data style
lenses a frame produced by a different style.

## The real test: a new style authored as a data file only

`styles/gouache.style.json` — a matte, opaque poster-paint look: warm plaster ground with paper fibre,
five flat tonal steps, a thin dark painted edge, soft shading, light vignette. **Written by hand**, with
no TypeScript, no node, no esbuild and no tsc at any point in its life.

- Plate: `cute3d-render --style-file styles/gouache.style.json --out gouache.png` → `evidence/gouache.png`
- Film: `bash tools/style-film.sh styles/gouache.style.json films/feelscold.cutaway.film /tmp/cut 102`
  → `evidence/film.mp4` (102 frames, 3.4 s at 30 fps), `evidence/contact.png` (six frames across the
  clip) and `evidence/cutaway-0090.png`.

The film path is the honest one: the shipped renderer draws the film, then the data style runs over every
frame through the same engine (`--lens`). The first cut of this demo used `films/feelscold.board.film`
and was a poor pairing, not a poor mechanism: a poster-paint lens over chalk-on-blackboard art flattens
to one brown mass. The cutaway film suits it - flat HUD blocks, one object, big type - and the same data
file reads as painted paper there. One tuning pass went with the move: the ramp gained a sixth step and a
near-white top stop (a light-grey HUD over white panels collapsed to a single cream field at five), which
is the kind of change a data file makes cheap: edit one JSON value, re-run two commands.

## What changed in the tree

| file | what |
|---|---|
| `src/style_data.rs` | NEW. The loader: format, strict validation, runtime registry, `dump`. ~600 lines, no dependencies beyond the `serde_json` the crate already had. |
| `src/bin/style_plate.rs` | `--style-file`, `--styles-dir`, `--dump-json DIR`, `--lens IN --out OUT`, and `--list` gains a `source` column. Existing behaviour unchanged. |
| `src/main.rs` | The `bootstrap(&args)` call at the top of `main`. `mod style_data` comes from build.rs (every `src/style_*.rs` is auto-registered). |
| `src/style_styleset.rs` | `crate::style_facets::by_id` -> `crate::style_data::by_id`, two places. |
| `tools/style-data-parity.sh` | NEW. The one-command parity kit. |
| `tools/style-film.sh` | NEW. Render a film with a data style: draw, lens every frame, encode. |
| `styles/gouache.style.json` | NEW. The hand-authored style. |

Nothing else was edited. `style_facets.rs` is generated and was **not** hand-edited; `by_id` there is
untouched — the loader wraps it (`style_data::by_id` checks loaded styles first, then the table), so a
data file shadows a built-in row of the same id for one run and the merge cannot conflict with the sound
module or any other slice.

### Wiring it into `main.rs` (applied)

Three lines, all of them in this tree already:

```rust
// 1. `mod style_data` needs NO line: build.rs registers every src/style_*.rs, and a hand-written
//    `mod style_data;` collides with the generated registry (that cost one build).
// 2. first thing in main(), before the dispatch:
if let Err(e) = style_data::bootstrap(&args) { eprintln!("style file: {e}"); std::process::exit(2); }
// 3. in style_styleset.rs, wants() and run_ctx(): crate::style_facets::by_id -> crate::style_data::by_id
```

`bootstrap` reads `--style-file`, `--styles-dir`, `CUTE3D_STYLE_FILE` and `CUTE3D_STYLES_DIR`, so
`cute3d-render out.png --style gouache --styles-dir styles` works and every existing style keeps
working. Verified from this tree: the data style renders through the styleset dispatch (`STYLE gouache
720x1280 -> out.png`), a built-in style still renders, and a malformed file stops the run at exit 2
with the file and the path inside it named.

## Honest limits

- **11 styles still need code.** They are the ones where the drawing is a program. Closing that would
  mean an expression language in the format, which is a worse tool than the code it replaces.
- **Type is not pixel-comparable in the port** (four baked faces against the engine's CSS stacks), which
  is pre-existing and unchanged: no plate in this crate draws text, so the parity numbers are about
  geometry, tone, edges and texture, not letterforms.
- **The palette is not read by the plate path** (the plate draws no text and no overlay), which is why
  the tamper test moves the ground and the ramp instead. Overlays and passes do read the palette.
- The 25 data files used for the parity run are **dumped from the generated table**, so the run measures
  what the format can express against the table it must express. The hand-written `gouache` file is the
  proof that the format is authorable without that dump.

## Running it

    export CUTE3D_FONTS=$PWD/assets/fonts
    cargo build --release --bin style_plate
    bash tools/style-data-parity.sh            # the proof, one command
    ./target/release/style_plate --list        # every style, and where it came from
    ./target/release/style_plate --style-file styles/gouache.style.json --out gouache.png
