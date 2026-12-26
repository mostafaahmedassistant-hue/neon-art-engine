# الشخصيات (اكتب الاسم زي ما هو في `issen actor`)

- `blue-duelist`
- `red-duelist`
- `sheet04-01-thin-tall`
- `sheet04-02-fat`
- `sheet04-03-muscular-tall`
- `sheet04-04-child`
- `sheet04-05-slim-woman`
- `sheet04-06-curvy-woman`
- `sheet04-07-elder-hunched`
- `sheet04-08-stocky-muscular`
- `sheet05-01-pregnant`
- `sheet05-02-wheelchair`
- `sheet05-03-tall-dress`
- `sheet05-04-short-fat`
- `sheet05-05-runner`
- `sheet05-06-average-man`
- `sheet05-07-backpack-girl`
- `sheet05-08-muscular`
- `sheet05-09-hunched-belly`
- `sheet05-10-toddler`
- `sheet06-01-sumo`
- `sheet06-02-ballerina`
- `sheet06-03-basketball-tall`
- `sheet06-04-grandmother`
- `sheet06-05-bodybuilder-woman`
- `sheet06-06-slouch-teen`
- `sheet06-07-crutches`
- `sheet06-08-robe-woman`
- `sheet06-09-dwarf`
- `sheet06-10-big-round-head`
- `sheet07-01-boxer`
- `sheet07-02-thin-old-cane`
- `sheet07-03-fat-tall`
- `sheet07-04-small-girl`
- `sheet07-05-swimmer-woman`
- `sheet07-06-prosthetic-man`
- `sheet07-07-short-fat-round`
- `sheet07-08-broad-hips-woman`
- `sheet07-09-lanky-man`
- `sheet07-10-baby-crawling`
- `sheet08-01-chef`
- `sheet08-02-doctor`
- `sheet08-03-farmer`
- `sheet08-04-bride`
- `sheet08-05-soldier`
- `sheet08-06-monk`
- `sheet08-07-clown`
- `sheet08-08-astronaut`
- `sheet08-09-witch`
- `sheet08-10-king`
- `sheet09-01-pirate`
- `sheet09-02-dancer`
- `sheet09-03-ball-man`
- `sheet09-04-twins`
- `sheet09-05-giant`
- `sheet09-06-tiny-woman`
- `sheet09-07-suit-man`
- `sheet09-08-suit-woman`
- `sheet09-09-walker-elder`
- `sheet09-10-skateboard-youth`

## Ghost-hand fix (2026-12-27, BoneDry trial)
Cause: sheet model parts are overlapping horizontal strips, so hand pixels exist in upper_arm+forearm+hand (pirate: 61,112 duplicated px left, 42,102 right) and baked into torso/cloth; BoneDry single-mesh skinning also dragged the coat. Fix in `tools/clean_model_parts.py`: clip each limb part to a capsule around its own bone segment, partition overlaps to the nearest segment (duplication -> 0), erase baked arm/hand from underlayers with nearest-fill, strip baked background panel. Pirate parts cleaned in place; rigid single-bone segment motion then shows one hand, coat static. BoneDry itself not integrated: its SVG silhouette render is crude vs our PNG parts; algorithm integrated instead.

## All-60 clean (2026-12-27)
`tools/clean_model_parts.py --all` generalized from pirate: arm pixels partitioned to nearest bone (overlap 4,537,213 -> 0 across 60), baked arm/hand duplicates erased from torso/cloth/hips (20,058,410 px), background wedges/panels outside rim silhouette removed (49,994,710 px across duplicated part strips; guard skips bg removal when flood would leak into body, e.g. baby-crawling/fat/elder panel remnants remain). Engine parts + body.png regenerated from cleaned full-size models. Audit: neon-models/clean-audit.jsonl.
