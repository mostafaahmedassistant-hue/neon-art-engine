// The sumi-e kit's driver plate, drawn by the ENGINE'S OWN 0.18.0 KIT: three strokes through its
// own brush(), at the same numbers as `kit_sumie::plate`.
//
// Built and shot by `node harness/build-reference.mjs sumieE <path to 0.18.0 src/canvas-core>`.
import { Gfx, PENCIL, type Env, type P } from "./core";
import { DAN, NONG, ZHONG, brush, type Brush } from "./sumiEKit";

const W = 720, H = 1280;
const mk = (w: number, h: number) => { const cv = document.createElement("canvas"); cv.width = w; cv.height = h; return { canvas: cv, ctx: cv.getContext("2d")! }; };
const main = mk(W, H);
main.ctx.fillStyle = "#f3ecdd"; main.ctx.fillRect(0, 0, W, H);
const env: Env = { W, H, scale: 1, canvas: mk, cache: new Map() };
const g = new Gfx(main.ctx, env, 0, PENCIL);

const wet: Brush = {
  ctrl: [[110, 300], [280, 250], [470, 330], [620, 300]] as P[], w: 54,
  press: [[0, 0.25], [0.15, 1.0], [0.8, 0.95], [1.0, 0.15]], ink: NONG, seed: 3,
  slow: [[0, 1.0], [1.0, 0.8]], bleed: 0.7,
};
brush(g, wet, 1, 1);

const dry: Brush = {
  ctrl: [[120, 520], [300, 470], [500, 560], [610, 500]] as P[], w: 46,
  press: [[0, 0.4], [0.2, 1.0], [1.0, 0.2]], ink: ZHONG, seed: 7,
  dry: 0.75, streak: true, split: 0.8,
};
brush(g, dry, 1, 1);

const pale: Brush = {
  ctrl: [[140, 760], [340, 720], [520, 790]] as P[], w: 96,
  press: [[0, 0.5], [0.5, 1.0], [1.0, 0.4]], ink: DAN, seed: 11,
  bleed: 1.0, wet: 0.8,
};
brush(g, pale, 1, 1);

document.body.appendChild(main.canvas);
(main.canvas as HTMLCanvasElement).id = "plate";
