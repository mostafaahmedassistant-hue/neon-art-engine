// MATERIAL PLATE. The canonical still the Rust port of `episode-kit.material` is measured against.
// It is not a film: it is one composition that draws every primitive of the kit that is made of
// geometry and surface, in a fixed order, as a pure function of seconds - so the same (W, H, t)
// gives the same pixels in the browser and in the port, and a difference is a port defect rather
// than a tolerance. Text is deliberately absent: the headline, the pills and the captions are the
// text crate's job and are proven by the film, not by this plate.
//
//   node tools/still.mjs materialPlate --frame 15 --out out/materialPlate-0.5s.png
//
// Frame 15 at 30 fps is t = 0.5 s, the canonical comparison point (probe = false).
import type { Ctx, Env } from "./core";
import type { Film } from "./film";
import {
  MATERIALS, TAU, blobPoints, bubbles, crossSection, fizz, glow, gradientScene, lightRays,
  materialSpread, micelle, motes, proteinNetwork, scatterRays, seg, shadedBlob, shadedSphere,
  smoothPath, softShadow, speckle, surfactant, waterMolecule, wisps,
} from "./episode-kit.material";

export const PLATE_W = 1080, PLATE_H = 1920, PLATE_FPS = 30;
/** The plate's own time span: long enough for every `seg` to have a partial and a finished state. */
export const PLATE_SECONDS = 1.8;

/** The plate itself. Every number here is copied into the Rust port's `plate()`. */
export const plateDraw = (c: Ctx, t: number, W: number, H: number) => {
  // ---- ground: a gradient scene with the kit's own vignette
  gradientScene(c, W, H, [[0, "#0a1a33"], [0.52, "#123a52"], [1, "#07111f"]], 0.34);
  glow(c, 700, 330, 520, "#7fe3d0", 0.26);
  bubbles(c, t, 9173, W, H, 34, "#bfe9ff");

  // ---- 1. the lit sphere, with its shadow
  softShadow(c, 280, 690, 230, 40, 0.42);
  shadedSphere(c, 280, 470, 185, MATERIALS.copper);

  // ---- 2. the shaded organic mass, textured
  shadedBlob(c, blobPoints(760, 450, 175, 140, 41, 0.07, 18, t), MATERIALS.grease, { seed: 43, texture: 170 });

  // ---- 3. a copper plate with patina spreading over it (clip to the subject, seeded blotches)
  const slabBox: [number, number, number, number] = [90, 720, 380, 280];
  const slabPath = () => { c.beginPath(); c.roundRect(slabBox[0], slabBox[1], slabBox[2], slabBox[3], 44); };
  c.save(); slabPath(); c.clip();
  const cg = c.createLinearGradient(90, 720, 470, 1000);
  cg.addColorStop(0, "#e4a56a"); cg.addColorStop(0.42, MATERIALS.copper.mid); cg.addColorStop(1, "#8a4a24");
  c.fillStyle = cg; c.fillRect(90, 720, 380, 280);
  speckle(c, 11, 90, 720, 380, 280, [MATERIALS.copper.hi, MATERIALS.copper.lo, MATERIALS.copper.mid], 320, 7, 0.4);
  c.restore();
  materialSpread(c, slabPath, slabBox, seg(t, 0.0, 1.5), MATERIALS.patina, 71, { blotches: 170 });
  c.save(); slabPath(); c.strokeStyle = "rgba(11,58,48,0.7)"; c.lineWidth = 3; c.stroke(); c.restore();

  // ---- 4. the protein network: chains, sticky nodes, trapped water
  proteinNetwork(c, [540, 700, 480, 300], t, { chains: 5, seed: 97, grow: seg(t, 0.1, 1.2) });

  // ---- 5. the cross-section: stacked layers, each with its own texture and growth
  crossSection(c, 96, 1780, 888, [
    { h: 300, p: MATERIALS.copper, texture: 340, seed: 7 },
    { h: 90, p: MATERIALS.oxide, texture: 340, seed: 19, grow: seg(t, 0.15, 1.1) },
    { h: 110, p: MATERIALS.patina, texture: 380, seed: 29, grow: seg(t, 0.25, 1.45) },
  ]);

  // ---- 6. the micelle: grease visible inside, tails buried, heads out
  micelle(c, 800, 1080, 145, t, { n: 18, coat: seg(t, 0.2, 1.4) });

  // ---- 7. molecules: water, one surfactant on its own
  waterMolecule(c, 200, 1100, 30, 0.5);
  waterMolecule(c, 330, 1180, 24, 2.1);
  surfactant(c, 600, 1200, -0.6, 30, t);

  // ---- 8. light: rays through the medium, scatter off two hits, heat wisps
  lightRays(c, [[60, -40, 940, 780], [980, -20, 700, 620]], t, "#ffd166", 0.9);
  scatterRays(c, [[600, 1150], [880, 900]], t, { len: 300 });
  wisps(c, 600, 1010, 240, 180, t, 1, "#ffb35c", 5);

  // ---- 9. the ambient layers every material film carries
  motes(c, t, W, H, "#ffd166");
  fizz(c, t, W, H, "#ffffff", 40);
};

export const materialPlate: Film = {
  meta: {
    title: "Material kit plate", W: PLATE_W, H: PLATE_H, fps: PLATE_FPS, bpm: 60,
    durationFrames: Math.round(PLATE_SECONDS * PLATE_FPS), kind: "explainer", poster: 0,
  },
  assets: { images: {} },
  shots: [{
    id: "materialPlate", start: 0, end: Math.round(PLATE_SECONDS * PLATE_FPS),
    draw: (ctx, local, env: Env) => {
      ctx.setTransform(env.scale, 0, 0, env.scale, 0, 0);
      plateDraw(ctx, local / PLATE_FPS, PLATE_W, PLATE_H);
    },
  }],
};
