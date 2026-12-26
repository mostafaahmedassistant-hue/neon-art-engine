# Handoff notes

## Encoding (26 Dec)
- Never pass `-shortest` when muxing a master. It trimmed case-closed v18 to the audio's
  length (641 frames, 26.874 s instead of 648, 27.000 s). Encode the full frame range and let
  the audio end early.
- Vertical master encode: `ffmpeg -y -framerate 24 -i frames/v_%04d.png -i audio.mp4 -map 0:v
  -map 1:a -c:v libx264 -preset medium -crf 18 -pix_fmt yuv420p -c:a copy out.mp4`.
- Verify with `ffprobe -count_frames`: frames, duration, 1080x1920, 24 fps.

## Render cost (26 Dec)
- 1080x1920 vertical: ~0.8-1.0 s/frame single process. 1920x1080: ~1.05 s/frame.
- Do not launch more than one render at a time: stray processes from a killed call slow the next
  one to 1.6 s/frame.

## A frame-identity check that lies
- A caption change can re-break a shot you did not predict. Copying v17 frames for "unchanged"
  shots shipped a master with two caption breaks. Check one frame per shot against the old
  master before reusing frames.

## fire-on-the-corner.2d.film (step 6 of the 2D spec) - state at 26 Dec 02:29

Lives at films/fire-on-the-corner.2d.film. It is a DRAFT: the author wrote it against a grammar
it believed existed (it names films/fire-demo.2d.film as its source; no such file is in the tree).
Fix the film to the real grammar, not the grammar to the film, except where the film genuinely
needs a new capability: the sprite pass, the barrel prop, `says ... from <n>`, the closeup eye
anchor. Report which of the 12 shots had to change.

Engine work outstanding:
- `vfx sprite fire <f0> <f1> <x> <y> <scale> glow <a> prop barrel` - no sprite pass exists (vfx
  allow-list is fog / shaft / vignette). Draw the fire procedurally in our own style. Do NOT
  import an external fire sprite: licence rule (nothing that blocks commercial video ships).
- No prop system either; `prop barrel` has nothing to draw it.
- `closeup kai eye`: make the eye anchor, fall back to face when the anchor is not an asset name.
- `says <wav> from <n>` is shot-relative; ranges on expr/blink are ABSOLUTE film frames
  (shot 3 carries `expr 280`, not `expr 64`). Check the loader agrees before trusting a render.
- `wide <x> <y>` rides the room char lines with the values proved tonight (0.32 / 0.93 style).
  The street and station landscape ground lines are NOT set - the author could not read them.

The five on-camera lines (his film's dialogue, cleared to dub verbatim), shot order:
- shot 5, Sara: "Forty days. Why are you still here?"
- shot 6, Kai: "I was the one who stopped. That's all I did."
- shot 9, Sara: "They found the car. Come and identify it."
- shot 10, Kai: "I never looked at the car. I looked at him."
- shot 11, Sara: "Then tell me what you saw. Every word."
Sara's three need a Kokoro FEMALE voice - a calmer, lower register that sits next to George,
not a bright one. Pick one, dub, and name the voice in the report. Never dub her in George.
The five wavs the film names (assets2d/vo/opl-*.wav) do not exist; assets2d/vo holds only
case-closed.wav and omar.wav. Generate them from the lines above.

THE FIRE IS NOT RECOVERABLE FROM ELSEWHERE: the fire agent's work was never merged (checked the
22:26 and 21:00 art2d diffs - no fire or barrel reference) and its sandbox is gone. Draw it.

## Process rule (from main, 26 Dec)
No task agent is deleted until its patch is in hand, whatever it reports about its own binary.

## The sprite fire (26 Dec)
- `vfx sprite fire <f0> <f1> <x> <y> <scale> glow <a> prop barrel`, absolute film frames, x/y as
  fractions of the frame. Drawn, never imported: no external fire asset (licence rule).
- SCALE IS A COMPOSITION DECISION, NOT A DETAIL. The values that read as a fire in a barrel:
  sprite at y 0.90 with scale 2.05 in shot 1. Below about 1.8 it disappears into the pavement;
  above about 2.4 it stops being a fire in a barrel and becomes a bonfire. At 2.6 the tongues
  fanned out sideways and the tips read as spikes.
- THE SILHOUETTE IS THE THING THAT TOOK TWO PASSES: the two shortest tongues are domed, the three
  tall ones are pointed. Uniform tips read as scalloped at any size; mixed tips read as fire.
- A fire this size lights what is near it: the pass draws a wide warm wash plus a tighter one in
  draw_fx_front, measured at +28 red on the near side of a figure and +4 on the far side.
- The barrel's rim must stay inside the bottom edge. The rim is what says "barrel fire" rather
  than "bonfire on the ground".

## The fx rule and sprites (26 Dec)
- The `fx` check used to treat every vfx pass as amount + colour, so sprite passes failed as
  "amount 0.00, colour". It now knows a sprite's contract: a name, scale > 0, glow in 0..1, a
  range inside its own shot, a position inside the frame. That is the rule learning what it is
  measuring, NOT a threshold moved to pass a frame - do not read it as a loosened gate.

## fire-on-the-corner: state
- 12 shots, 1296 frames, 54.0 s, 24 fps. Checks clean (12 shots, 0 failing rules).
- Corner shots (1, 4, 5, 6, 12) are on station_day, not road_day: the story is one corner outside
  the station. The room shots stay on room_window.
- Shot 1 is composed for the fire: char kai at 0.62 / 0.9155 scale 0.66, sprite at 0.30 / 0.90
  scale 2.05.
- Voices: assets2d/vo/opl-05/06/09/10/11-*.wav, 22050 Hz mono 16-bit, generated with Kokoro
  (bf_emma for Sara, bm_george for Kai - the same voice as the narration, by construction).

## Fix pass 2026-12-26 (Muse)
- kit_mechanism static mut REVEAL (UB warning) -> Mutex. Build+tests pass (19+6).
- Added tools/anime_helpers.py (consistency/interpolate/colorize) + test, see ANIME-STACK.md.
