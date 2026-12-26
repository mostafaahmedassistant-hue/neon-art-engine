# Wardrobe — all clothes in one place

Black-base recolor: outfit PNGs are black/grayscale bases. Tint/multiply by any color to recolor (engine `tint_outfit()` in `code/wardrobe.py`); SVG templates use black fill + neon stroke, change fill/stroke colors directly.

## clothes/
- `duelist-blue-outfit-black.png`, `duelist-red-outfit-black.png` — outfits extracted from the blue/red duelist drawings, black base.
- `hoodie.svg`, `jacket.svg`, `dress.svg`, `robe.svg`, `armor.svg`, `suit.svg` — 6 parametric SVG templates (width/length/flare/colors).
- `fitted/blue-duelist/{hoodie,jacket,robe}/` and `fitted/red-duelist/{hoodie,jacket,robe}/` — fitted black-base layers: `garment_torso-black.png`, `sleeve_upper_arm_left/right-black.png`, `sleeve_forearm_left/right-black.png`, hoodie also `hood-black.png`. Same canvas/pivots as the model parts.
- `fitted/fitted-outfits.json` — fitted outfit specs. `fitted/proof-fitted.jpg` — proof.

## model-cloth-parts/
- 60 files `<model>-cloth.png` — the cloth part cut from every neon model (blue/red + sheet04-09 characters), original colors.

## code/
- `wardrobe.py` — fitted garment building, tint_outfit recolor, render. `test_wardrobe_fitted.py` — tests.

## Index / docs
- `wardrobe.json` — backgrounds+clothes index. `WARDROBE.md` — engine wardrobe notes.
- `contact-sheet.jpg` — duelist outfits + 6 SVG templates + fitted torsos. `model-cloth-contact-sheet.jpg` — all 60 model cloth parts.
