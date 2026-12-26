# src/cut.rs - parity record against tools/track.mjs cut (and analyze)

Measured 25 Dec 2026. Toolchain: /workspace/.cargo (stable 1.101.0, release). JS oracle: the
anidoodle 0.18.0 tree at /downloads/work/js with `npm install --no-save --legacy-peer-deps
--omit=optional esbuild@0.25.12` (the same install MIX-PARITY.md needed). Inputs, both outputs and
the harness: /workspace/parity (gen.py makes the beds, cut_parity.py runs every case on both sides).

The beds are synthesised so the measurement has something to measure: a chord body, a kick on every
beat and a hat on the offbeat, a designed hard stop, and a silent tail. They are not music; what they
are is a track with a tempo, a bar grid, a stop and a real last note, which is what `cut` decides on.

    bed120  20 s, 120 bpm, stop 10.0 s for 0.5 s, last note 18.5 s, 1.5 s tail
    bed97   30 s, 97.3 bpm, 0.35 s pickup, stop 17.2 s for 0.6 s, last note 28.0 s
    bed140  16 s, 140 bpm, 1 s fade-in, last note 15.0 s
    short   1.2 s (under the 2 s a tempo needs)

## 1. The analysis, field for field - IDENTICAL

    node tools/track.mjs analyze <bed> --json      vs      cute3d-render analyze <bed> --json

All three beds: the JSON is byte-identical, every field - sr, durationS, bpm, tempoCandidates (bpm and
rel), beatS, beatsPerBar, barS, downbeatS, all 10 bars with their levels, every section, the key with
its confidence and runner-up, bodyDb, lastSoundS, tailS, every stop. Exit 0 both.

That is the harder half of the job and it is exact because the arithmetic is the JavaScript's: the
mono mix is rounded to f32 per sample (monoOf stores into a Float32Array), the one-pole kick filter
carries its state across blocks, the comb reads fractional positions with the same linear
interpolation, the coarse tempo search steps 0.5 bpm and the fine one 0.01 with the same accumulating
f64 loop, and the FFT's twiddles are built by the butterfly's own recurrence (cr,ci) <- (cr*wr - ci*wi,
cr*wi + ci*wr) rather than from cos(k*ang), because the recurrence is what its numbers are. The human
report (`fmtAnalysis`) is identical line for line too, including its padding.

One tempo worth naming: bed97 is written at 97.3 bpm and BOTH sides measure 72.97 (the comb prefers
the slower multiple). A disagreement would have shown up as a different bpm, bar grid and therefore
a different edit; they agree, which is the point of comparing the analysis before the wav.

## 2. The edit, sample for sample - IDENTICAL, worst difference 0.0

Every passing case below: both sides write the wav, then the wavs are read back as float32 and
compared sample by sample. `frames` is stereo frames (48000/s).

    case                     edit        frames      max |diff|   rms |diff|   cut.json
    secs (0-6.5, 8.5-18.5)   16.5 s      792,000     0.0          0.0          byte-identical
    fadeout (+ --fade-out 1.5) 14.5 s    696,000     0.0          0.0          byte-identical
    film-s12.5 (the board film's length) 792,000     0.0          0.0          byte-identical
    bed97 three joins        20.6619 s   991,771     0.0          0.0          byte-identical
    past-picture (WARN, PASS) 20.6619 s  991,771     0.0          0.0          byte-identical

Zero, not "small": the crossfade gains are sin/cos of the same arguments on both sides and the
accumulators are f32 in both (the JavaScript's Float32Arrays round every add; this port stores f32
per add for exactly that reason). A worst difference of 0.0 over ~1.6 million float samples means the
wav is the same file, and cut.json is the same bytes.

## 3. Refusals, word for word

    off-bar join      FAIL  segment 1 (0-7 s) ends 500 ms off a downbeat: end at bar 3 (6.500 s)
                      FAIL  segment 2 (9-18.5 s) starts 500 ms off a downbeat: start at bar 4 (8.500 s)
    outro early       FAIL  the outro stops at 16.5 s, before the track's last note at 18.5 s: end the
                            last segment on the track's own ending (cut whole bars earlier instead), or
                            fade it on purpose with fadeOutS
    past the note     FAIL  segment 2 (8.5-19.5 s) runs 1.00 s past the track's last note at 18.5 s, so
                            the edit carries silence; end it at 18.5 s (a brand launch film went silent
                            4 s early this way)
    music < picture   FAIL  the music is last heard at 16.50 s of the edit and the picture runs to 30.00
                            s: 13.50 s of silence at the end; add 7 bar(s) before the outro, or end the
                            picture with the music
    music > picture   WARN  the music plays 4.50 s past the picture; the mux would cut its ending
                            mid-note: drop 2 bar(s) before the outro, or extend the last shot by 4.50 s

All of those are identical character for character, with the same exit code (1) and the same
`VERDICT: REFUSED (nothing written)` / `VERDICT: PASS`. The thrown refusals match too:

    unreadable segment   track: cut: cannot read segment "0 6 foo" (write "from to" in seconds, or "bars a-b")
    no segment list      track: cut wants exactly one of --segs, --segs-file or --bars
    track too short      track: analyzeTrack: the track is 1.20 s; at least 2 s are needed to find a tempo
    a bar with a bad number  track: --bpm wants a number, got "x"

## 4. The film file, which the JavaScript cannot do here

`track.mjs cut --film <name>` loads the film's TypeScript module through esbuild, and that build fails
in this tree (it resolves `src/canvas-core/feelscold.ts` against `feelsCold.ts` - a case-sensitivity
fault in the reference, not in this port). So the reference for the film path is the length the film
states: `--film-s 12.5`, which is films/feelscold.board.film's own 375 frames at 30 fps.

    cute3d-render cut bed120.wav --segs "0:6.5, 8.5:18.5" --film films/feelscold.board.film -o a.wav
    cute3d-render cut bed120.wav --segs "0:6.5, 8.5:18.5" --film-s 12.5                       -o b.wav

a.wav and b.wav are the same bytes, so the .film is read and its length is the film's own. In the
binary `--film` takes the film FILE (`films/x.film`), not a module name: a .film is the format this
tree renders from, and it carries its fps and its shots' end frames.

## 5. Deliberate differences

1. The usage line names this binary (`cute3d-render cut ...`) and `--film` takes a `.film` path, as
   above. Nothing else in the interface differs.
2. `--end-tol` and `--xfade` and `--downbeat` exist on both sides with the same defaults (0.5 s,
   12 ms, and the kick-drum guess).
3. `analyze` prints the same JSON for `--json` and writes the same file for `--out`, with the
   JavaScript's 1-space indentation and its integer form (7, never 7.0).

## 6. What the module is

src/cut.rs, one file, registered with `mod cut;` and a 3-line dispatch block in main.rs. Entry points:
`pub fn cut_file(&CutRequest) -> Result<CutOutput, String>`, `pub fn analyze_file(&str, &AnalyzeOptsIn)
-> Result<Analysis, String>`, `pub fn analyze_track(&[f32], &[f32], usize, &AnalyzeOpts)`, and
`dispatch`. Not ported here on purpose: `master` (loudnorm, the limiter, the true peak read back from
the encoded file - that is `encode` in this binary, src/sidecar.rs) and `mix` (its own module).

`film_sheet` in src/cues.rs went from private to `pub(crate)` so `cut` reads a .film's length through
the same parser the cue sheet uses; `Cue` likewise. Nothing else outside this module changed.
