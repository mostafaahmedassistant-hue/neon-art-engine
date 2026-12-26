// The woodcut kit's driver plate, drawn by the ENGINE'S OWN 0.18.0 KIT.
//
// Built and shot by `node harness/build-reference.mjs woodcut <path to 0.18.0 src/canvas-core>`.
import { Gfx, PENCIL, type Env, type P } from "./core";
import { WASHI, bokashi, carved, fillAll, gouged, grain, washi } from "./woodcutKit";

const W = 720, H = 1280;
const mk = (w: number, h: number) => { const cv = document.createElement("canvas"); cv.width = w; cv.height = h; return { canvas: cv, ctx: cv.getContext("2d")! }; };
const main = mk(W, H);
const env: Env = { W, H, scale: 1, canvas: mk, cache: new Map() };
const g = new Gfx(main.ctx, env, 0, PENCIL);

// 1. the sheet: kozo paper
const paper = washi(env);
g.cur.drawImage(paper.canvas as CanvasImageSource, 0, 0);

// 2. the bokashi sky
bokashi(g.cur, 0, 720, 0, 330, "#2f4a63", 7);

// 3. the hill: its own block, the plank's grain knocked out of the block
const hill: P[] = [
  [-20, 780], [120, 640], [230, 700], [330, 560], [430, 660],
  [540, 580], [660, 700], [740, 660], [740, 1000], [-20, 1000],
];
const block = gouged(hill, 11, true, 1.6);
{
  const L = env.canvas(W, H);
  fillAll(L.ctx, [block], "#3c5a70");
  grain(L.ctx, env, 0.55, [0, 0], 0);
  g.cur.drawImage(L.canvas as CanvasImageSource, 0, 0);
}

// 4. the keyblock: the knife's line over the ridge
const ridge: P[] = [
  [-10, 782], [120, 642], [230, 702], [330, 562], [430, 662],
  [540, 582], [660, 702], [735, 662],
];
fillAll(g.cur, [carved(ridge, 3.4, 21)], "#120f0c");

// 5. the seal
const seal: P[] = [[560, 850], [660, 850], [660, 950], [560, 950]];
fillAll(g.cur, [gouged(seal, 13, true, 1.2)], "#b03a2e");
fillAll(g.cur, [[[585, 880], [635, 880], [635, 890], [585, 890]]], WASHI);

document.body.appendChild(main.canvas);
(main.canvas as HTMLCanvasElement).id = "plate";
