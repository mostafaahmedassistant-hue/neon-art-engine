// EMBROIDERY PLATE. The 0.18.0 embroidery kit's primitives exercised on one subject: a linen ground
// (linenLayer), a stem stitch, two fishbone leaves, a satin petal, a long-and-short shaded band, a
// split-stitch curve, a French-knot berry and a running-stitch border - then the shadow pass and the
// thread pass over the whole run (drawShadows, drawThreads). This file IS the plate definition; the
// Rust kit_embroidery.rs draws the same calls in the same order.
import { type Env, type P } from "../../src/canvas-core/core";
import { smooth } from "../../src/canvas-core/gallery";
import {
  linenLayer, drawShadows, drawThreads, stemStitch, splitStitch, runningStitch, satin, fishbone, longShort, knots, type St,
} from "../../src/canvas-core/embroideryKit";

const W = 1080, H = 1080;
const canvas = document.getElementById("c") as HTMLCanvasElement;
const c = canvas.getContext("2d")!;
const env: Env = {
  W, H, scale: 1, cache: new Map(),
  canvas: (w: number, h: number) => { const el = document.createElement("canvas"); el.width = w; el.height = h; return { canvas: el, ctx: el.getContext("2d")! }; },
};
const sine = (t: number) => Math.sin(Math.PI * Math.min(1, Math.max(0, t)));

// ---------------------------------------------------------------- ground
const L = linenLayer(env, "plate", 3.2, [244, 239, 226], () => 1);
c.setTransform(1, 0, 0, 1, 0, 0);
c.drawImage(L.canvas as CanvasImageSource, 0, 0);

// ---------------------------------------------------------------- the stitches, in painter order
const sts: St[] = [];
// border: running stitch round the plate
sts.push(...runningStitch([[60, 60], [1020, 60], [1020, 1020], [60, 1020], [60, 60]], 18, 12, 5, "#8a93a8"));
// stem: a wavy line up the middle
const stem: P[] = smooth([[540, 900], [566, 780], [512, 660], [548, 560], [540, 500]], false, 16);
sts.push(...stemStitch(stem, 24, 10, "#4e6b3c", 71));
// two fishbone leaves off the stem
sts.push(...fishbone([[540, 800], [455, 740], [408, 676]], (t) => 32 * sine(t), 6.5, 9, (side) => (side < 0 ? "#5f7f47" : "#3d5730")));
sts.push(...fishbone([[546, 700], [632, 640], [676, 578]], (t) => 32 * sine(t), 6.5, 9, (side) => (side < 0 ? "#5f7f47" : "#3d5730")));
// a satin petal, stitches laid across the axis
sts.push(...satin([[540, 500], [540, 430]], (t) => 62 * Math.pow(sine(t), 0.7), 5, 10, (_t, side) => (side < 0 ? "#c0503a" : "#a03a28"), { skew: 0.35 }));
// a long-and-short shaded band, one thread colour stepping into the next
sts.push(...longShort([[640, 880], [700, 880], [760, 880], [820, 880]], (p) => [p[0], 780], 6, 12, 8, ["#7d9440", "#9aa83c", "#c2b13a", "#d9b544"], 91));
// a split-stitch curve
sts.push(...splitStitch(smooth([[760, 300], [860, 380], [820, 470], [900, 540]], false, 12), 22, 9, "#6b4a7a", false));
// a French-knot berry
sts.push(...knots(300, 300, 92, 92, 11, (_u, v) => (v < 0 ? "#c9662a" : "#a84a1e"), 33));

// ---------------------------------------------------------------- the two passes
drawShadows(c, sts);
drawThreads(c, sts);

(window as any).__done = true;
