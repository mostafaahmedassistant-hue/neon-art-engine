# Describing a film in a file

`false-alarm.film` is the film the port already ships, written as a file instead of as code. Render
it with:

    CUTE3D_BLOCKY=1 cute3d-render frames/f.png --frames 688 --script examples/false-alarm.film

It produces byte-identical frames to the older `--film` plan format (`--film film.plan`), which is
kept so nothing that exists has to change.

## The format

One line per thing, `#` starts a comment, blank lines are ignored.

    title: The False Alarm      # optional, free text
    fps: 24                     # optional, informational for now
    scene: blocky               # optional, informational until scenes-per-shot land

    # one line per caption span
    shot <start> <end> <preset> <lens_in> <lens_out> <roll> <dist> <look> "caption"

    # one line per actor, any number of them; all exist for the whole film
    actor <name> <x> <z> <pose> <mood>

- `start` / `end` are frame numbers, end exclusive. They must be increasing and `end > start`.
- `preset` is one of `dutch-push-in`, `dolly-zoom`, `crane-pull-back`, `orbit-crane`, `tracking`.
- `lens_in` / `lens_out` are millimetres; the camera moves between them across the span.
- `roll` is radians; only the shot that asks for it should carry one.
- `dist` is the subject distance, `look` the height the camera looks at.
- `caption` is quoted, so it can contain spaces, commas and apostrophes.
- `actor`: `name` labels it (and must be unique), `x`/`z` place it in world units, `pose` is
  `stand`, `sit` or `walk`, `mood` is `calm`, `happy`, `sad` or `angry`. With no actor line the film
  gets the single default character at the origin, which is what every measured scene expects.

A bad file stops the render with the file name, the line number and what was wrong: an unknown
preset lists the ones that exist, a short shot line says how many fields it expected, and a span that
does not advance says which frames.
