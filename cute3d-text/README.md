# cute3d-text

The text overlay of the cute3d story engine, as a Rust module for the offscreen
port. The JS engine draws the hook, the caption pill and the tag as DOM text
over a WebGL canvas; this crate draws the same strings, in the same face, at the
same sizes and positions, with the same stroke and shadow stack, straight into a
pixel buffer. No browser, no DOM, deterministic.

```
cute3d-text --text "Tools proof: post + Kenney + KayKit" --out caption.png
cute3d-text --hook "FOURTH KNOCK|SHE LIVED" --caption "Tools proof: post + Kenney + KayKit" \
            --tag EverydayStory --t 2.244 --out overlay.png --json
```

## What it reproduces

Every number below is read from `index.html` in the uploaded engine and was
checked against a headless-Chrome screenshot of the same frame (see
*Measured parity*).

| piece | source CSS | reproduced as |
|---|---|---|
| hook lines | `#hook{top:40px;width:720px}`, `.line{font:900 74px/0.98;letter-spacing:2px;color:#fff}` | one block per line, centred in 720px, baseline at `top + (0.98·74 − 104)/2 + 78` |
| hook second line | `.line2{color:#ffe066}` | per-line colour |
| hook outline | `-webkit-text-stroke:3px #2b6cb0` | 3px ring centred on the glyph outline (1.5px out, 1.5px in), painted over the fill, edges antialiased over one device pixel |
| hook shadows | `0 5px 0 #2b6cb0, 0 10px 0 rgba(43,108,176,.35), 0 14px 28px rgba(30,80,120,.35)` | three layers, cast from the fill, first shadow on top, blur radius ÷ 2 = Gaussian sigma |
| hook animation | `beatDriver`: `scale(popIn·breathe) rotate(±0.7°)`, origin `50% 40%` | `hook_transform(t, beat_start, hook_height)`; applied to the glyph mask at hi-res, so scaled text stays crisp |
| caption pill | `#caption{width:632px;bottom:54px;padding:14px 26px;border-radius:34px;background:rgba(255,255,255,.9);box-shadow:0 8px 24px rgba(30,80,120,.25)}` | 684×h pill, `x=18`, `y=1280−54−h`, `h = lines·38.75 + 28`, painted as the fractional box it is: each row carries the share of itself the box covers, so 66.75 and 105.5 both end on the browser's bottom edge |
| caption text | `font:800 31px/1.25;color:#24507a`, wraps at 632px | greedy wrap at spaces and hyphens, centred |
| tag | `#tag{bottom:14px;right:18px;font:700 19px;letter-spacing:2px;color:rgba(36,80,122,.65)}` | shrink-to-fit box, right-aligned to `x=702` |

Two CSS details that are easy to get wrong and are reproduced exactly:

* **letter-spacing includes the trailing space.** `FOURTH KNOCK` at 74px/2px is
  617.55px wide, not 593.55, and centred text therefore sits 1px left of true
  centre. That is what a browser does.
* **integer vertical metrics.** Blink rounds the face's ascent/descent to whole
  pixels before laying out the inline box: at 74px Poppins is 78 + 26 = 104 tall,
  at 31px it is 33 + 11 = 44, at 19px it is 20 + 7 = 27.

## Face and glyphs

The face is a **runtime input**. With no override, `Font::engine_default()`
resolves the engine's own overlay stack the way a browser on this machine does:
`"Arial Rounded MT Bold","Helvetica Rounded",Arial,sans-serif` at weights
700-900. On the render box (Debian, `fonts-liberation`) that lands on
**Liberation Sans Bold**, `/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf`
— measured, not assumed: its 74px advance for `FOURTH KNOCK` is 600.170px against
Chrome's 600.166px, and its baseline lands at 101.76px, the same pixel Chrome
uses. On macOS the same stack is Arial Rounded MT Bold, so the port renders
whatever the capture box's browser renders; pass that file with `--font`.

The candidate list is `ENGINE_FACE_CANDIDATES` (Liberation, Arial, the macOS
Arial Rounded paths). If none is installed the module falls back to the embedded
Poppins ExtraBold (SIL OFL 1.1, `fonts/poppins-800.ttf`, converted losslessly
from the engine's `vendor/fonts/poppins-latin-800-normal.woff2`) and says so.
`--font poppins` selects it explicitly. Poppins is the face the engine vendors
for blocky-mode captions/signs and paper mode, not for this overlay.

The CLI and the JSON report name the face used (`font: {family, source}`), so a
frame can always be traced to the face that drew it.

Shaping is rustybuzz (a HarfBuzz port), so kerning, ligatures and the face's
GPOS/GSUB are applied the way a browser applies them. Glyphs are rasterised by
glyph id from the shaped run, at 4× the device resolution, with the subpixel
phase of each pen position baked into the cache key: the **glyph atlas** is a
`BTreeMap<(glyph id, size, subpixel x, subpixel y), coverage bitmap>`, so it
never depends on hashing and the output never depends on iteration order.

Characters the face cannot draw are reported, not silently dropped
(`glyphs` rule in the gate report, `Render::unsupported`). The vendored latin
subset covers ASCII, Latin-1 and the typographic punctuation the films use
(’ ‘ “ ” – — … · •), and does not cover arrows (→) or non-Latin scripts.

## Gates

`gates::evaluate` applies the same measurements the engine's own gates check:

| rule | severity | what it measures |
|---|---|---|
| `clip` | error | ink inside the frame; no line wider than its box |
| `overlap` | error | blocks colliding with each other (a pill and its own text are one block) |
| `face_zone` | error | share of the face rect covered, fails above 25% (same threshold as `check.py`) |
| `glyphs` | error | characters with no glyph in the face |
| `safe_zone` | warning | blocks outside the Shorts safe area (default insets 5% left, 12% right, 6% top, 16% bottom; `--safe x0,y0,x1,y1` or `--safe none`) |

The face zone is a `Rect` you pass in (`--face x0,y0,x1,y1`), because only the
port knows where the actor's head projects. `check.py` derives it from the
actor bbox (`top − 0.16·h`, radius from the projected head), so pass that rect.

`safe_zone` is a warning, not a blocker: **the engine's own overlay sits inside
the Shorts UI strip.** The tag is 14px from the bottom and the caption 54px, both
inside the bottom ~16% where YouTube puts the title and buttons. The module
reproduces the engine exactly and reports the miss; moving the caption up is a
style change to the engine, not a porting bug.

## Measured parity

Same frame, same strings, same `t` as the proof scene in the zip
(`proof-tools/scene.js`, beat 0), rendered twice: once by the engine's own
`beatDriver` + `index.html` CSS in headless Chrome 159, once by this crate. Both
at 720×1280, transparent background, and both with the face the engine's CSS
actually resolves to on this box (Liberation Sans Bold). This is the shipped
configuration.

| block | ink px (JS / Rust) | mask IoU | ink differing by >32/255 | centroid offset (dy, dx) |
|---|---|---|---|---|
| caption text | 25200 / 25200 | **1.0000** | 0.00% | +0.05, −0.04 |
| caption (pill + text) | 59286 / 59250 | **0.9993** | 0.00% | +0.07, −0.02 |
| hook, both lines | 74661 / 74909 | 0.9836 | 6.21% | +0.78, +0.12 |
| — line 1 (white) | 39440 / 39043 | 0.9871 | 8.31% | +0.86, +0.12 |
| — line 2 (yellow) | 35221 / 35919 | 0.9797 | 3.90% | +0.28, +0.10 |
| tag | 3363 / 3298 | 0.9053 | 10.01% | +0.37, +0.03 |

For reference, forcing Poppins on both sides gives caption 0.9993, hook 0.9909,
tag 0.9616 — the same picture, different face.

The yellow second line gets its own check, because a blue stroke over a yellow
fill is where a paint-order mistake would show and white text would hide it.
Across `SHE LIVED` at the same frame:

| | stroke blue px | fill yellow px | blended edge px |
|---|---|---|---|
| JS | 6266 | 4932 | 1196 |
| Rust | 5769 (−7.9%) | 5213 (+5.7%) | 1129 |

Both sides paint the stroke over the fill — the blue band sits *inside* the
glyph edge on both — and both antialias that boundary. The 6–8% swing is the
ring sitting a fraction of a pixel further in than Blink's stroked outline,
which is the same residual the mask IoU shows. `tests/module.rs::
stroke_paints_over_the_fill_on_a_yellow_line` pins the paint order so it cannot
regress: it asserts a `blue → yellow → blue` run across a stem plus blended edge
pixels, which a stroke-under-fill renderer would fail.

Baseline: two separate Chrome launches of the same frame are pixel-identical
(IoU 1.0000), so those numbers are the module's distance from the reference, not
measurement noise. Chrome's ink count for the same frame did move by ~1% between
sessions (font cache state), which is why the tag lands between 0.96 and 0.98
depending on the run.

The caption is the case with a pill, a blur and no transform, and its type mask
is identical pixel for pixel. The hook's residual is the 3px stroke ring: Blink
rasterises the stroked outline itself, while this module derives the ring from a
signed distance field of the rasterised glyph, which costs about a pixel at the
stroke's outer edge. Its fill alone matches to 0.25px (white-pixel centroid
offset 0.14, 0.25).

On the real scene frame (SwiftShader WebGL, `proof-tools/index.html`), the two
frames are **bit-identical everywhere outside the overlay** (mean |Δ| 0.00 over
y 250–1100) and differ only where the overlay is drawn.

Determinism: two runs of the same spec are byte-identical (`sha256` in
`harness/parity_report.json`), and 24 frames at different `t` all differ, as they
must.

Cost, measured on one core with a warm `Renderer`: 0.2 ms for the tag, 6.6 ms
for the caption, 38.8 ms for the hook (three shadow layers, one with a 28px
blur, plus the stroke distance field), 45.8 ms for a full hook+caption+tag
frame. A film's 3D frame costs 600–950 ms on the same box, so the overlay is
5–8%. Without the mask cache the same frame is 68 ms; the cache holds the last 8
distinct strings, so a beat change re-rasterises once. Most of the hook's cost is
the 28px shadow blur, which is the one thing worth optimising if it ever
matters: the hook's shadow stack could be rendered once per beat and only the
transform applied per frame.

## API

```rust
use cute3d_text::{Font, cute3d_spec, Renderer, evaluate, shorts_safe_zone, save_png, POPPINS_800};

let font = Font::from_bytes(POPPINS_800.to_vec())?;
let mut r = Renderer::new(&font);              // keeps the atlas and mask cache

let spec = cute3d_spec(
    &font, 720, 1280,
    &["FOURTH KNOCK".into(), "SHE LIVED".into()],   // hook lines
    Some("Tools proof: post + Kenney + KayKit"),     // caption
    Some("EverydayStory"),                           // tag
    Some(2.244),                                     // t, or None for no transform
);
let out = r.render(&spec);                            // Render { frame, items, unsupported }
save_png(&out.frame, "overlay.png")?;                 // straight-alpha RGBA8

let gate = evaluate(&out.items, (720, 1280), shorts_safe_zone(720, 1280),
                    Some(face_rect), &out.unsupported);
```

Anything that is not the engine's own overlay can be built directly:
`OverlaySpec { items: vec![Item::Text(TextBlock { .. }), Item::Pill(Pill { .. })] }`
with per-block `TextStyleFull` (size, letter-spacing, line-height, align, colour,
stroke, shadows), `wrap`, and an optional affine `Transform`.

## Limits

* Latin text only in practice: shaping is real (HarfBuzz), but the vendored face
  has no coverage beyond Latin-1 + typographic punctuation. A face with the
  needed scripts can be passed with `--font`; nothing in the layout is
  Latin-specific, but it has not been tested with RTL or complex scripts.
* No hyphenation dictionary: wrapping breaks at spaces and after hyphens, like
  `white-space: normal` with `hyphens: none`.
* No font hinting. The 19px tag is where Chrome's stem snapping shows most
  (0.91 mask IoU with Liberation Sans, 0.96 with Poppins, thin-stroke alpha
  differences); at 31px and 74px it does not matter.
* Shadows are cast from the fill, not the stroke, which is what Blink does
  (measured: including the stroke dropped hook IoU from 0.984 to 0.964).

## Layout

```
src/font.rs     face loading, metrics, rustybuzz shaping
src/atlas.rs    glyph atlas keyed by (gid, size, subpixel phase)
src/layout.rs   CSS line breaking, baselines, letter-spacing, centring
src/raster.rs   premultiplied frames, coverage masks, blur, distance field, pill
src/overlay.rs  the cute3d overlay, transforms, Renderer with the mask cache
src/gates.rs    clip / overlap / face zone / safe zone / glyph coverage
src/main.rs     the CLI
tests/module.rs determinism, CSS geometry, wrapping, gates, baseline placement
```

`harness/` (the comparison rig, not part of the crate) holds: `shot.mjs` drives
headless Chrome over CDP for an exact 720×1280 transparent screenshot,
`overlay.html` reuses `index.html`'s CSS verbatim and the engine's own
`beatDriver`, `verify.py` renders both sides and writes `parity_report.json`,
and `compare.py` reports the per-region numbers.
