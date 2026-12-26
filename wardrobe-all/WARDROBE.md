# Backgrounds & clothes (fitted, modifiable)
Assets: assets2d/backgrounds/*.png (CC0, neon-stylized), assets2d/clothes/ (SVG templates + duelist black-base PNGs + fitted/ specs & black-base layers), index assets2d/wardrobe.json, credits assets2d/CREDITS.md.
Tool: tools/wardrobe.py
- render(engine,bg,outfit,model,primary,secondary,accent,bg_tint,model_scale,outfit_scale,pose,width,length,flare)
- FITTED (2026-12-26): clothes are worn ON the character, not pasted in front. garment_layers() builds the torso garment from the model's torso+hips row-extents (smoothed, waist-shaped, neckline), sleeves from the dilated upper_arm/forearm masks (cuff stops before hand), hood behind garment/head. Layers composite in model z-order (garment after torso, sleeve after its arm, hands/weapon/head above). pose={'upper_arm_right':deg,'forearm_right':deg} rotates about model.json pivots; sleeves/hands/weapon follow the arm chain.
- Black/grayscale base + tint_outfit() recolors any color; details (pocket/zipper/collar/belt/plates/buttons) in secondary/accent, neon rim accent. Original cloth/cape part hidden while an outfit is worn (keep_cloth=True to keep).
- Outfits: hoodie/jacket/dress/robe/armor/suit. Size/shape: width/length/flare. Backgrounds: scale/crop/tint.
- Proof: python3 tools/wardrobe.py -> your_files/wardrobe-fitted-proof.jpg (blue hoodie, red jacket, sheet robe, sheet hoodie; arms moved, sleeves follow).
- Test: python3 tools/test_wardrobe_fitted.py (garment-on-torso coverage, recolor, sleeve-follows-rotation).
Limits: sheet-model parts are band cuts, so sleeves/garments there are smoother/boxier than duelist fits; head wedge artifacts in some sheet models are in the model, not the clothes.
