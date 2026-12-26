# Cues: the Rust port against the JavaScript original

`src/cues.rs` (`cute3d-render cues ...`) ported from `tools/cues.mjs` and the two pure functions it
borrows from `src/canvas-core/cues.ts`, `sheetCues` and `diffSheets` (with `diffCues` under it).

Both tools were run on the same films, from the same engine tree, writing to different `--out` paths,
and the written sheets and the printed lines compared.

| case | what it is | result |
| --- | --- | --- |
| launchExample | 46 cues, 30 fps | cue sheet byte-identical, stdout identical, exit 0 both |
| launchExampleClean | 33 cues, 60 fps | byte-identical, stdout identical, exit 0 both |
| launchExampleBrand | 19 cues, 60 fps | byte-identical, stdout identical, exit 0 both |
| launchExampleCleanChat | 24 cues, 60 fps | byte-identical, stdout identical, exit 0 both |
| `--check` on the sheet just written | nothing moved | identical ("CUES <film>: N cues match <sheet>" / VERDICT: PASS), exit 0 both |
| `--check` against an edited sheet | fps 24, length 999, a cue moved, a sound changed, a sync mark added, one cue removed, one added | identical line for line, VERDICT: FAIL, exit 1 both |
| a film with no cues (cheetahDusk) | the JavaScript's own sentence about `withCues` | identical, exit 2 both |

## The one deliberate difference

The `--check` FAIL text ends with a fix-it hint. `cues.mjs` prints:

    fix: node tools/cues.mjs <film> --out <sheet> and rebuild the mix (node tools/track.mjs mix ...)

and the port prints:

    fix: cute3d-render cues <film> --cues <cues.json> --out <sheet>, then rebuild the mix (the mix step is still the engine's: node tools/track.mjs mix ...)

That line differs on purpose. In a tree with no Node, the JavaScript's own sentence sends a person to
a command that cannot run. The verdict, the diagnosis and every check line above it stay
byte-identical, so a comparison of the two outputs shows exactly one difference, and this is why.

## What is not ported, and why it is not an approximation

`cueSheet`, `cueFrame`, `withCues` and `invertRemap` resolve a cue declared as a SCENE time through
the film's time maps. Those maps are functions in TypeScript, and by the time a film object exists the
resolution has already happened: `film.cues` is the finished sheet. The binary therefore needs only
the data half, which is all that is ported here.

The limit, in the module header and here: the binary carries no bundler, so a film's cues come in as
JSON with `--cues` (the cues array, a film object with `cues`, or one with `meta`). Without it the
command fails at exit 1 saying so, never quietly writes an empty sheet.
