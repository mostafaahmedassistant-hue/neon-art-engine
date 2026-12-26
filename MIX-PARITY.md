# src/mix.rs - parity record against tools/track.mjs mix

Measured 25 Dec 2026. Inputs and both outputs: /workspace/parity. No mastering on either side
(track.mjs mix only, compared on the wav), so a fault in the master/check work cannot look like a
fault here.

Toolchain: /workspace/.cargo/bin (RUSTUP_HOME=/workspace/.rustup, CARGO_HOME=/workspace/.cargo),
stable 1.101. JS oracle: `npm install --no-save --legacy-peer-deps --omit=optional esbuild@0.25.12`
in the engine tree (the full `npm install` fails: react-motion wants react 16, the engine pins 19).

## 1. Tap-only film (10 s, 300 frames, 4 tap cues) - PROVEN

    node tools/track.mjs mix --music bed.wav --cues cues.json -o js.wav --stem js_sfx.wav
    cute3d-render mix --music bed.wav --cues cues.json -o rs.wav --stem rs_sfx.wav

- effects stem: 353 of 960,000 samples differ, max |diff| 5.82e-11 (-204.7 dBFS), RMS -264.5 dBFS
- mix: peak identical (0.846253 / -1.45 dBFS), max |diff| 1.09e-05 (-99.3 dBFS), RMS -110.7 dBFS
- mix.json: identical except lufs (-25.9707869 vs -25.9711751, 0.0004 LU)
- report: identical except one rounded pitch figure (tap:thump 0.10 vs 0.09)

Why the mix differs where the stem does not: deliver() measures the integrated loudness, sets a
static gain from it and runs the smooth limiter. A 0.0004 LU difference in that measurement (V8's
fdlibm transcendentals against glibc's) becomes a ~1e-5 gain on every sample of the bed. Same peak,
same dBTP, LUFS equal to 3 decimals.

## 2. One of each renderable kind (30 s, 900 frames, 43 cues) - NOT PROVEN

Both sides PASS and the margins are identical line for line (21.4 / 21.1 / 20.7 / 28.2 / 25.6 ...),
but the stems diverge materially, so some of the kinds added after the tap family are wrong:

    max |diff| in the effects stem, per cue neighbourhood
      1.027  brick:clack, brick:snap, brick:tumble
      0.933  click, pop-in, whoosh-short, thread:pierce, thread:stitch
      0.854  typing, sub-drop, toggle-on, toggle-off
      0.770  whoosh-long
      0.663  paper:slide
      0.058  whoosh:deep, whoosh:fast
      0.035  tap:tickHi, pop:tiny, swish:in
      3.6e-12 tap:tick

Next step: render ONE kind per film, both sides, and compare (the 2 s windows above overlap, so
this list is a neighbourhood, not a per-kind verdict). The suspects to open first: brick (BRICK
partials / clack), click+pop-in+whoosh-short (makePhysics' `click` and the whoosh hit correction),
thread (the pull sweep), typing (the models), paper:slide.

pitch salience is measured on the signal, so a wrong waveform shows up there too: tick:key 0.11
(JS) vs 0.13, pop:pop 0.20 vs 0.14, pop:cork 0.52 vs 0.39 - and pop:cork crosses the 0.5 line, so
it FAILS on the JS side and passes here. That is a verdict-flipping divergence, not a rounding.

## 3. Refusals match

- ink:plip: flagged by BOTH, pitch salience 0.73 in both, same sentence.
- a tuned kind under a track (chime, riser:tonal, press:confirm, impact:bloom): refused by both in
  checkTrackCues with the JavaScript's own words.
- dark-riser maps to riser:soft (tuned) and is refused by both with the same "is tuned and needs a
  key" sentence.
- track.mjs mix never passes bpm into the plan, so a tempo-synced cue (riser) cannot be mixed by the
  JavaScript at all: "cue #30 (riser:air) is tempo-synced: set plan.bpm". The cue sheet's bpm (this
  port's answer to the format question) is what makes that possible; a .film is untouched.

## What the module is

src/mix.rs, one file, registered with `mod mix;` plus the usual 4-line dispatch block in main.rs.
Entry points: `pub fn mix_files(&MixRequest) -> Result<MixOutput, String>`, `pub fn dispatch`, and
`cute3d-render mix --music cut.wav --cues cues.json [--sounds map.json] -o mix.wav [--stem sfx.wav]
[--bpm N] [--beat-zero S] [--beats-per-bar N]`. Not ported here on purpose: `cut` (analyze/planCut/
renderCut) and `master`.

## 4. Per-kind, one cue per film (30 s, cue at frame 90, bed.wav) - measured 25 Dec 04:11

Each line is the max |diff| between the JS and the Rust effects stem for that one kind, and both
peaks, so a gain error and a shape error are told apart:

    kind             max|diff|    js peak   rs peak
    tap:tick         1.16e-10     0.4519    0.4519   exact
    typing           4.66e-10     0.3073    0.3073   exact
    swish:in         2.77e-02     0.3791    0.3871
    thread:stitch    6.45e-02     0.3485    0.3394
    pop-in           1.12e-01     0.3348    0.3384
    tick:key         4.68e-01     0.2455    0.2640
    click            5.07e-01     0.2852    0.2910
    sub-drop         5.25e-01     0.8913    0.8868
    whoosh-short     5.69e-01     0.3766    0.3928
    thread:pierce    5.78e-01     0.3250    0.3569
    brick:snap       6.56e-01     0.3320    0.3505
    whoosh-long      7.11e-01     0.4884    0.5062
    toggle-on        7.64e-01     0.4949    0.3025
    toggle-off       7.86e-01     0.4618    0.3648
    paper:slide      8.06e-01     0.4237    0.4091
    brick:clack      9.40e-01     0.5003    0.5216
    brick:tumble     1.12e+00     0.6228    0.5606

What this says: the peaks are close (so it is not a level/calibration bug) and the waveforms differ
(so it is a shape bug). kinds with no reverb and no transient shaper are exact (tap:tick, typing
which uses small_room with fixed parameters). Suspects, in order: punch() applied to a bus that
already contains a long tail, space()'s per-trigger jitter (three rng draws) against the JS's order,
and the physical kinds' click()/strike() rng order. pop:cork crosses the 0.5 pitch line (0.52 JS vs
0.39 here) and is the one verdict-flipping case: fix it first.

## 5. A cue that snaps to the beat grid, under the reference

    cue sheet with bpm 120, cue "tap:tock snap=beat" at frame 37
    JS:    track: sfx plan: cue #0 (tap:tock "s" @ frame 37): snap/beats need a bpm (plan.bpm)   FAIL
    Rust:  PASS (reads bpm from the cue sheet)
    Rust, same cue with no bpm anywhere: refuses, and the sentence says to put bpm in the cue sheet

So the JavaScript cannot mix a tempo-synced cue AT ALL, not even when the cue sheet carries a tempo,
because tools/track.mjs mix builds the plan without bpm. It fails loudly (never a silent 120), so
this port's refusal is the same refusal; the cue-sheet bpm adds the route the reference never had.
The film format is not touched.

## 6. How to compare a kind the mix refuses (the next run starts here)

pop:cork cannot be compared through `mix` at all: its pitch salience is 0.52 on the JS side, so
track.mjs refuses the film and writes nothing, while this port measures 0.39 and writes the wav.
That is the verdict flip, and it also means the waveform has to be compared one level down.

The reference exposes the renderer: `loadTrack()` in tools/track.mjs bundles src/canvas-core/music
and re-exports `renderSfx`, `sfxInfo`, `sfxVariants` (and `writeWav`), so a five-line node script
renders one kind to a wav with no cue sheet and no pitch gate:

    import { loadTrack, writeWav } from "./tools/track.mjs";
    const T = await loadTrack();
    const s = T.renderSfx("pop", { variant: "cork", seed: 1 }, 48000);
    writeWav("/tmp/js-cork.wav", s.L, s.R);

The Rust side needs the same door. A `mix-kit <kind>[:variant] [--seed N] [--pitch N] [-o out.wav]`
subcommand over `render_sfx` (about 15 lines in mix.rs) would let the two be compared directly, and
that is the first thing to add next run - it turns every remaining kind into a one-command check
instead of a film.

Then the order the numbers ask for: pop:cork (verdict flip), brick (clack/snap/tumble), click,
pop-in, whoosh-short/long, thread:pierce, toggle-on/off, paper:slide, tick:key, sub-drop. The two
exact ones (tap:tick 1.2e-10, typing 4.7e-10) show that finish(), small_room() with fixed parameters,
modal(), burst() and the level calibration are right; what is wrong is somewhere in the hand-built
kinds that call space() and punch(), most likely an rng draw landing in a different order.

## 7. pop:cork, one level down (the mix-kit door, added 25 Dec 04:12)

    cute3d-render mix-kit pop:cork -o rs-cork.wav
    node kit.mjs pop:cork js-cork.wav        # kit.mjs: loadTrack() + renderSfx + writeWav

    JS   18482 frames, hit 0, window [0, 1440), lufs -16.88
    Rust 17894 frames, hit 0, window (0, 1440), lufs -16.88, salience 0.37 at 428.6 Hz, rings 44 ms

The level calibration matches exactly (-16.88 LUFS both) and so does the speaking window, so the
divergence is not gain and not the window. The waveform differs from sample 0 and the difference
decays with the transient: 1.09e-01 over the first 50 ms, 1.7e-02 over 50-100 ms, 6.9e-03, 3.1e-03,
1.1e-03, 5.0e-04, 1.8e-04, and 7.4e-05 by 350 ms. The tail matches to 3e-08. That is the attack
stage of the sound, not the room: a slightly different first few milliseconds is what moves the pitch
salience across the 0.5 line (0.52 JS, 0.37 here).

So the hunt is in what happens before the room - the chirp's rate/decay draws, the burst, or the
transient shaper's gain on the first samples - and it is the same hunt for every divergent kind,
since they all diverge the same way. `mix-kit` makes each one a one-command check now.

## 8. After the three shared fixes (25 Dec 05:11) - the whole kit is exact

Fixes, all in shared code, none of them a tuning:
1. modal(): glide_tau defaulted to 0.0 in Rust where the JS defaults it to 0.01, so at t = 0 the phase
   step was a NaN, f64::min ignored it, and every mode carried a fixed phase offset for its life. This
   was the attack-stage symptom: the difference started at sample 0 and decayed with the transient.
2. small_room(): the diffuser drew lens[c] and flip[c] interleaved (the JS draws all eight lens, then
   all eight flips, then the shuffle), and the feedback network drew modHz/modPh/modAmt per channel
   where the JS builds three whole arrays in turn.
3. make_impact(): the sub oscillator's base frequency was missing the pitch factor (* P).

Three more found afterwards, all argument-order or routing, all mine:
4. paper:rustle and thread:pierce rendered their gain/pan rng draws BEFORE the burst that draws the
   noise; the JS evaluates the burst first.
5. ink:bloom draws its jitter INSIDE the chirp's frequency function, once per sample, not once.
6. the legacy-routing condition: the JS is `(!o.sfxVersion || !defaultPhysical.includes(kind))`, which
   I had collapsed to `!sfxVersion && !defaultPhysical`. With sfxVersion undefined (every film), that
   made toggle-on/off, whoosh-short and whoosh-long render as their physical selves instead of routing
   to press:soft, whoosh:fast and whoosh:soft. That is a routing bug, and no amount of DSP matching
   would have fixed it.

PER-KIND, all 50 kinds and variants (default variant, seed 1, JS renderSfx against mix-kit):
    exact 50 of 50, worst 2.98e-08 (impact:soft; V8's Math.tanh against glibc's on a few inputs)
    before these fixes: 19 of 50.

A FILM, 43 cues over a 30 s bed, both sides, no mastering:
    effects stem  max |diff| 1.49e-08 (-156.5 dBFS)
    mix           max |diff| 1.07e-04 (-79.4 dBFS), identical peak and dBTP
    mix.json      identical except lufs and dbtp (-15.727854 vs -15.728281, -1.4499661 vs -1.4499662)
    report        10 lines differ, every one of them a rounded pitch-salience figure (0.20 vs 0.21),
                  never a margin, never a verdict

Regressions from the shared fixes: none. tap:tick stayed at 2.9e-11 through the modal fix, whoosh and
swish stayed exact through the room fix, and click / pop-in / cut-hit stayed exact through the routing
fix (they were already routed correctly; the routing bug only affected the four defaultPhysical kinds).

## 9. Refusals, word for word (25 Dec 05:14)

    tuned kind under a track (chime:bell)
      JS: track: track mix: cue #0 chime:bell "c" is tuned to a key, and the music here is a track the
          engine did not write: under someone else's music, effects are transients, never notes. Use
          tap:tock (or another tap variant), or set pitched: "<why this note belongs>"
      RS: identical, character for character
    unknown kind (nope:tick)
      JS: track: sound "nope:tick": unknown kind "nope" (kinds: tick, press, pop, ... toggle-off)
      RS: identical, including the kind list in the same order
    a cue that snaps with no tempo
      JS: track: sfx plan: cue #0 (tap:tock "c" @ frame 37): snap/beats need a bpm (plan.bpm)
      RS: track: mix: a cue snaps to the beat grid and no tempo is given. A .film cannot state a tempo:
          put "bpm" (with "beatZeroS" and "beatsPerBar") in the cue sheet, or pass --bpm. There is no
          default, because a wrong tempo puts every cue in the wrong place.
      DIFFERENT ON PURPOSE, and the difference is the point: the reference refuses with no route out,
      because track.mjs mix never passes bpm into the plan; this port names where the tempo goes. Same
      refusal, one of them actionable.

## 10. Numbers in mix.json

JSON.stringify writes 7 where serde_json writes 7.0, so a `quiet` range read from a cut.json made the
two mix.json files differ by that one character. Fixed: integral numbers are written without a decimal
point. Proved on a cue sheet with a sounds map (an exact name and a `prefix*`), a `sound: "none"` cue
and a cut.json quiet range: mix.json is now byte-identical except the lufs value.

## 11. Scale: 60 s, 200 cues, and the frame range check (25 Dec 05:16)

    both sides, no mastering, bed60.wav, 200 cues over 1800 frames
    effects stem  max |diff| 1.49e-08 (-156.5 dBFS)
    mix           max |diff| 1.05e-04 (-79.6 dBFS), identical peak and dBTP
    mix.json      identical except lufs (-14.910850 vs -14.911038)
    report        28 lines differ, all rounded pitch-salience figures; no margin and no verdict differs
    wall clock    JS 13.36 s, this binary 7.30 s (both including ffmpeg decoding the bed)

Found on the way, and fixed: a cue whose frame is past the film's last frame. The reference refuses
with `sfx plan: cue #128 (tap:thump "c128" @ frame 1807): frame must be 0..1799`; this port wrote the
file. Now it refuses with the same sentence, character for character.

The archive ships no film that declares cues (`node tools/cues.mjs <film>` exits 2 for every film in
it), so the film-level proof is the synthetic cue sheets: the 4-cue tap case, the 43-cue one, and
this 200-cue one. When a real film with cues exists, `parity/run-table.sh` and the same two commands
prove it in a minute.
