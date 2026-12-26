// BROKEN-COLOUR PLATE. The 0.18.0 broken-colour kit on one subject: a primed linen ground (weave,
// multiplied over the frame), then the three kinds of loaded brush mark on it - an opaque flat dab
// with its impasto ridge and groove (kind 0), a rigger line tapered at both ends (kind 1), and a thin
// scrubbed lay-in whose bristles skip so the ground shows between them (kind 2).
// This file IS the plate definition; the Rust kit_brokencolour.rs draws the same calls in the same order.
import { type Env } from "../../src/canvas-core/core";
import { brush, linen, mixC, type Mark } from "../../src/canvas-core/brokenColourKit";

const W = 1080, H = 1080;
const c = (document.getElementById("c") as HTMLCanvasElement).getContext("2d")!;
const env: Env = {
  W, H, scale: 1, cache: new Map(),
  canvas: (w: number, h: number) => { const el = document.createElement("canvas"); el.width = w; el.height = h; return { canvas: el, ctx: el.getContext("2d")! }; },
};
c.setTransform(1, 0, 0, 1, 0, 0);
c.fillStyle = "#efe6d2"; c.fillRect(0, 0, W, H);
linen(c, env, 0.75);

const RED: [number, number, number] = [186, 58, 44];
const BLUE: [number, number, number] = [44, 86, 150];
const OCHRE: [number, number, number] = [206, 150, 52];
const mark = (a: [number, number], b: [number, number], bend: number, w: number, rgb: [number, number, number], alpha: number, seed: number, kind: 0 | 1 | 2): Mark =>
  ({ a, b, bend, w, rgb, alpha, seed, kind });

brush(c, env, mark([180, 300], [430, 250], 0.22, 74, RED, 0.95, 11, 0));
brush(c, env, mark([470, 250], [700, 320], -0.18, 58, OCHRE, 0.9, 12, 0));
brush(c, env, mark([150, 470], [420, 520], 0.3, 34, BLUE, 0.85, 13, 0));
brush(c, env, mark([200, 640], [780, 560], -0.24, 9, RED, 0.95, 21, 1));
brush(c, env, mark([240, 720], [820, 780], 0.2, 6, BLUE, 0.9, 22, 1));
brush(c, env, mark([180, 880], [880, 820], 0.28, 62, mixC(OCHRE, RED, 0.45), 0.7, 31, 2));
brush(c, env, mark([220, 950], [840, 960], -0.16, 48, mixC(BLUE, OCHRE, 0.4), 0.65, 32, 2));

(window as any).__done = true;
