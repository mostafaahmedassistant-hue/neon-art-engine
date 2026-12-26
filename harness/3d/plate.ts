// HARNESS PLATE - 3D. The reference scene the Rust kit_3d plate is measured against, drawn by the
// ENGINE'S OWN 0.18.0 modules (canvas-core/episode-kit.3d.ts + three-core/{stage,camera,moves}).
//
// One scene exercises every part builder the kit has (box, cylinder, pipe, tank, disc, gear,
// extrude, lathe), the stage (dark ground, one key + hemisphere, shadows off) and the 2D overlay
// (title bar + caption bar). The camera is one of the kit's six named moves, and the move is what
// the plate's time parameter drives, so t=0 and t=1 are different pictures for a real reason.
//
// Deterministic: no clock, no Math.random, no environment. Frame = round(t * (N - 1)).
import type { Ctx, Env } from "../../src/canvas-core/core";
import {
  PALETTE, box, cylinder, disc, draw3dShot, drawCaption3d, drawTitle3d, extrude, gear, lathe,
  move3d, pipe, scene3d, tank, type Scene3d,
} from "../../src/canvas-core/episode-kit.3d";
import type { MoveId } from "../../src/three-core/moves";

/** Frames in the driver plate's move. t=0.5 lands on frame 47.5 -> 48 (see frameAt). */
export const N = 96;
export const TITLE = "Pump house";
export const CAPTION = "The kit's eight parts, one light, one camera move.";
const CENTER: [number, number, number] = [0.2, 1.5, 0];

/** The scene, built exactly as a film would build it. `memo` is the engine's per-page cache; here
 *  the builder is called once and the result kept, which is the same picture. */
const build = (): Scene3d => {
  const s = scene3d({ keyPos: [7, 11, 8], key: 2.4, hemi: 0.85, fov: 35 });
  const add = (...ps: { mesh: any }[]) => ps.forEach((p) => s.subject.add(p.mesh));
  add(
    box("plinth", 10, 0.4, 7, { color: "#2c3038", pos: [0, 0.2, 0], rough: 0.9 }),
    box("body", 2.4, 1.5, 1.6, { color: "#39414a", pos: [0.2, 1.15, 0.9], rough: 0.6 }),
    tank("vat", 2.0, 2.6, 0.09, { color: PALETTE.steel, pos: [-2.6, 0.4, 0], rough: 0.45, metal: 0.15, seg: 36 }),
    disc("vatWater", 1.88, 0.1, { color: PALETTE.water, pos: [-2.6, 2.35, 0], rough: 0.22, seg: 40 }),
    pipe("mainPipe", 0.22, 0.15, 3.2, { color: PALETTE.copper, pos: [0.2, 1.9, 0], axis: "x", rough: 0.35, metal: 0.55, seg: 28 }),
    disc("valve", 0.62, 0.16, { color: PALETTE.brass, pos: [1.9, 1.9, 0], rot: [Math.PI / 2, 0, 0], rough: 0.4, metal: 0.4, seg: 40 }),
    gear("gear", 0.95, 14, 0.16, 0.28, { color: PALETTE.steelDark, pos: [2.6, 0.54, -1.8], rough: 0.45, metal: 0.3 }),
    cylinder("stack", 0.28, 2.2, { color: PALETTE.steelDark, pos: [2.9, 1.5, 0.9], rTop: 0.22, rough: 0.5, metal: 0.25, seg: 32 }),
    lathe("dome", [[0, 0], [1.0, 0.05], [0.92, 0.55], [0.55, 0.95], [0, 1.05]], { color: PALETTE.stone, pos: [-2.6, 3.0, 0], rough: 0.6, seg: 36 }),
    extrude("bracket", [[-0.8, -0.35], [-0.2, -0.35], [-0.2, 0.35], [0.8, 0.35], [0.8, 0.75], [-0.8, 0.75]], 0.5,
      { color: PALETTE.cold, pos: [0.2, 0.75, -2.2], rot: [0, 0.5, 0], rough: 0.5 }),
  );
  return s;
};

let kept: Scene3d | null = null;
const stage = (): Scene3d => (kept ??= build());

/** The six moves, each with the numbers the plate uses. orbit is the driver plate's move. */
export const MOVES_PLATE: Record<MoveId, Record<string, number>> = {
  orbit: { angleFrom: -30, angleTo: 20, radius: 26, height: 9.5, fov: 38 },
  pushIn: { amount: 0.3, angle: 25, radius: 26, height: 9, fov: 38 },
  panReveal: { leadDeg: 30, angle: 12, radius: 26, height: 9, fov: 38 },
  arcRise: { arcDeg: 46, rise: 3.2, angle: -28, radius: 25, height: 6.5, fov: 38 },
  topDownReveal: { pitchFrom: 46, pitchTo: 88, azimuth: 6, radius: 26, fov: 38 },
  objectSpin: { turns: 1, angle: 20, radius: 26, height: 9, fov: 38, ease: 1 },
};

export const frameAt = (t: number) => Math.round(Math.max(0, Math.min(1, t)) * (N - 1));

/** One plate frame: the scene through `id`'s move at frame `frame`, then title and caption. */
export const drawPlate = (ctx: Ctx, env: Env, t: number, id: MoveId = "orbit") => {
  const f = frameAt(t);
  const s = stage();
  const mv = move3d(id, MOVES_PLATE[id], { center: CENTER, from: 0, to: N - 1 });
  draw3dShot(ctx, env, s, { frame: f, camera: mv, ss: 1 });
  drawCaption3d(ctx, env, CAPTION);
  drawTitle3d(ctx, env, TITLE);
};
