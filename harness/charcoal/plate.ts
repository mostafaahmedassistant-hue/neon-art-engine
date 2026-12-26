// The charcoal kit's driver plate, drawn by the ENGINE'S OWN 0.18.0 KIT. This is the source of
// harness/charcoal/engine-reference.png: it must draw exactly what `kit_charcoal::plate` draws in
// Rust, with the same numbers, so the pixel comparison measures the port and not the layout.
//
// Built and shot by `node harness/build-reference.mjs charcoal <path to 0.18.0 src/canvas-core>`.
import { Gfx, PENCIL, line, type Env, type P } from "./core";
import { blob, bounds, smooth } from "./gallery";
import { COMP, ERASE, INK, STUMP, VINE, dab, runPass, sideMarks, spiral, stick, zigzag, rubMark, type Step } from "./charcoalErasureKit";

const W = 720, H = 1280, T = 0.5;
const PAPER = "#f4efe4";

const mk = (w: number, h: number) => { const cv = document.createElement("canvas"); cv.width = w; cv.height = h; return { canvas: cv, ctx: cv.getContext("2d")! }; };
const main = mk(W, H);
main.ctx.fillStyle = PAPER; main.ctx.fillRect(0, 0, W, H);
const env: Env = { W, H, scale: 1, canvas: mk, cache: new Map() };
const g = new Gfx(main.ctx, env, 0, PENCIL);

const jug: P[] = [
  [300, 296], [252, 306], [216, 352], [203, 430], [206, 520],
  [215, 620], [225, 700], [241, 762], [272, 794], [318, 800],
  [357, 780], [377, 726], [387, 640], [392, 540], [388, 446],
  [368, 366], [336, 310],
];
const contour = smooth(jug, true, 10);
const table = line([40, 812], [680, 826], 7);
const toneRegion: P[] = [
  [318, 330], [386, 372], [398, 470], [396, 600], [382, 700],
  [356, 772], [322, 792], [318, 690], [314, 520],
];
const shadow = blob(372, 892, 246, 92, 61, 0.12, 18, 0);
const lift = spiral(300, 470, 18, 96, 2.4, 41);

const steps: Step[] = [];
steps.push({ o: VINE, m: [{ t: 1.0, d: (g, p) => stick(g, contour, 6.4, 3.2, 0.9, 11, p) }] });
steps.push({ o: COMP, m: [
  { t: 0.55, d: (g, p) => stick(g, contour, 3.4, 2.2, 0.95, 12, p) },
  { t: 0.45, d: (g, p) => stick(g, table, 5, 5, 0.8, 13, p, { rough: 0.9 }) },
] });
steps.push({ o: STUMP(7), m: sideMarks(toneRegion, { angle: -0.95, gap: 7.5, w: 11, alpha: 0.5, seed: 21 }) });
steps.push({ o: STUMP(9), m: zigzag(bounds(shadow), 9, 14, 31, 0).map((row) => rubMark(row, 26, 0.55, INK, [shadow])) });
steps.push({ o: ERASE(0.8, 2.6), m: [rubMark(lift, 22, 1, INK)] });
steps.push({ o: COMP, m: [{ t: 0.3, d: (g) => dab(g, 330, 384, 9, 7, -0.4, 0.8, 51) }] });

runPass(g, steps, T);
g.paper("ce_sheet", 0.55);

// hand the pixels to the page: the screenshot is of this canvas, at 1:1
document.body.appendChild(main.canvas);
(main.canvas as HTMLCanvasElement).id = "plate";
