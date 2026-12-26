// SCRAPBOOK PLATE. The 0.18.0 scrapbook kit on one subject: a torn scrap lifted off the sheet with
// its fibres showing (tear, fibres, shadowOf), a scissor-cut label (scissor), a burin engraving
// (cutLine, engrave, dense) and a line of printed type struck one character at a time (typed,
// TYPEWRITER). This file IS the plate definition; the Rust kit_scrapbook.rs draws the same calls.
import { PENCIL, turn, type Env, type P } from "../../src/canvas-core/core";
import { Gfx } from "../../src/canvas-core/core";
import {
  tear, scissor, rect, path, fibres, shadowOf, typed, engrave, cutLine, dense, TYPEWRITER,
} from "../../src/canvas-core/scrapbookKit";

const W = 1080, H = 1080;
const canvas = document.getElementById("c") as HTMLCanvasElement;
const c = canvas.getContext("2d")!;
const env: Env = {
  W, H, scale: 1, cache: new Map(),
  canvas: (w: number, h: number) => { const el = document.createElement("canvas"); el.width = w; el.height = h; return { canvas: el, ctx: el.getContext("2d")! }; },
};
const g = new Gfx(c, env, 0, PENCIL);
c.setTransform(1, 0, 0, 1, 0, 0);
c.fillStyle = "#d8d0be"; c.fillRect(0, 0, W, H);

// ---------------------------------------------------------------- the torn scrap
const scrap = turn(rect(540, 560, 700, 720), 540, 560, -4);
const torn = tear(scrap, 5.5, 71, 0);
shadowOf(g, [torn], [10, 14], 14, 0.35);
c.fillStyle = "#efe4c9"; path(c, torn); c.fill();
fibres(c, torn, "#efe4c9", 72, 1, 0.22);

// ---------------------------------------------------------------- the scissor-cut label
const lab = turn(rect(340, 150, 430, 210), 430, 210, 3);
const cut = scissor(lab, 73, 0.7);
shadowOf(g, [cut], [7, 10], 10, 0.3);
c.fillStyle = "#e9d9b4"; path(c, cut); c.fill();
fibres(c, cut, "#e9d9b4", 74, 0.6, 0.16);
typed(c, "ANNO 1897", 300, 190, 34, "#3a2a18", 5);

// ---------------------------------------------------------------- the burin engraving on the scrap
const cuts = [];
// a stem, swelling in the middle and tapering at both ends
const stem: P[] = dense([[540, 960], [556, 880], [536, 800], [560, 720], [548, 640]], 2);
cuts.push(cutLine(stem, (_x, _y, i, n) => 2.6 * Math.pow(Math.sin(Math.PI * (i / (n - 1))), 0.6)));
// six leaves: each a short cut from the stem outward, thin at the tip
for (let k = 0; k < 6; k++) {
  const t = 0.18 + k * 0.13, y = 960 - t * 320, side = k % 2 ? 1 : -1;
  const leaf: P[] = dense([[548, y], [548 + side * 40, y - 22], [548 + side * 74, y - 52]], 2);
  cuts.push(cutLine(leaf, (_x, _y, i, n) => 2.0 * Math.pow(Math.sin(Math.PI * Math.min(1, i / (n - 1) * 1.15)), 0.7)));
}
engrave(c, cuts, 1, "#3b2a16");

// a ruled burin border round the scrap
const border: P[] = [[430, 470], [860, 470], [860, 960], [430, 960], [430, 470]];
const bcuts = [cutLine(border, (x, _y, _i, _n) => 0.9 + 0.5 * Math.sin(x * 0.05))];
engrave(c, bcuts, 1, "#5a4426");

(window as any).__done = true;
