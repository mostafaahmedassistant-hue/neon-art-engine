# Anime stack (12 repos) - what was added, what was rejected
Added (lightweight, code-drawn, no GPU): tools/anime_helpers.py + test
- Character consistency palette check (sheet/ControlNet idea, code version): `consistency frame.png '#hex'...`
- Frame interpolation crossfade (Practical-RIFE idea, cheap blend, NOT optical flow): `interpolate a.png b.png prefix steps`
- Palette-reference line-art coloring (AniDoc idea, seed regions): `colorize line.png palette.json out.png`
- Storyboard/shotlist: already in engine (authoring/director + fountain), not duplicated.
Rejected: ControlNet/ComfyUI/ToonCrafter/AnimateDiff/Wan2.x/Real-ESRGAN (GPU/heavy models, region/quota), OpenToonz/Krita/Blender (manual GUI, no computer), RIFE proper (model weights/GPU).
