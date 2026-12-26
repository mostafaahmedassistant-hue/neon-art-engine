// The coloured-pencil kit's driver plate, drawn by the ENGINE'S OWN 0.18.0 KIT through its own
// `replay`. The still is every pass complete, which is the kit's own definition of one.
//
// Built and shot by `node harness/build-reference.mjs colouredpencil <path to 0.18.0 src/canvas-core>`.
import { type Env } from "./core";
import { smooth } from "./gallery";
import { Sheet, contour, dot, edgeDist, hatch, layLine, poly, union, replay } from "./colouredPencilKit";

const W = 720, H = 1280, D = 720;
const PAPER = "#f6f1e6", INK = "#2b2b33";

const mk = (w: number, h: number) => { const cv = document.createElement("canvas"); cv.width = w; cv.height = h; return { canvas: cv, ctx: cv.getContext("2d")! }; };
const main = mk(W, H);
const env: Env = { W, H, scale: 1, canvas: mk, cache: new Map() };

const body = [
  [248, 300], [248, 560], [262, 592], [300, 606], [400, 606],
  [438, 592], [452, 560], [452, 300], [430, 282], [270, 282],
];
const neck = [
  [318, 296], [322, 150], [332, 128], [368, 128], [378, 150], [382, 296],
];
const pear = [
  [560, 440], [610, 470], [634, 530], [620, 590], [572, 616],
  [522, 600], [496, 552], [502, 494], [528, 452],
];
const bottle = union(poly(smooth(body, true, 6)), poly(smooth(neck, true, 6)));
const pearR = poly(smooth(pear, true, 6));

const sheet = () => {
  const S = new Sheet();
  // 1. the lay-in
  S.pass("layin", 0);
  layLine(S, [70, 610], [660, 596], INK, 3, 1.2, 0.4);
  layLine(S, [300, 90], [300, 640], INK, 4, 1.0, 0.3);
  contour(S, body, { w: 2.2, col: INK, a: 0.55, seed: 7, seg: 70, closed: true });
  contour(S, neck, { w: 2.0, col: INK, a: 0.5, seed: 8, seg: 60, closed: true });
  contour(S, pear, { w: 2.0, col: INK, a: 0.5, seed: 9, seg: 60, closed: true });
  // 2. the shaded form
  S.pass("shade", 1);
  {
    const ed = edgeDist(body);
    hatch(S, bottle, { ang: -0.95, gap: 6, len: 30, w: 2.8, col: "#2e3a5c", a: 0.6, seed: 21, dens: (x, y) => 0.22 + 0.78 * Math.max(0, Math.min(1, 1 - ed(x, y) / 70)) });
    const ed2 = edgeDist(pear);
    hatch(S, pearR, { ang: 0.55, gap: 7, len: 24, w: 2.4, col: "#8a3a2e", a: 0.55, seed: 22, dens: (x, y) => 0.25 + 0.75 * Math.max(0, Math.min(1, 1 - ed2(x, y) / 55)) });
  }
  // 3. burnished
  S.pass("burnish", 2);
  hatch(S, bottle, { ang: -0.6, gap: 9, len: 44, w: 3.2, col: "#1d2438", a: 0.45, seed: 31 });
  // 4. the accents
  S.pass("accents", 1);
  contour(S, body, { w: 1.8, col: INK, a: 0.6, seed: 41, seg: 50, closed: true, skip: 0.25 });
  dot(S, 300, 170, 5, INK, 0.85, 1.2);
  dot(S, 640, 520, 4, INK, 0.8, 1.2);
  return S;
};

const R = {
  D, ang: -0.95, paper: PAPER, sheet,
  cues: [
    { pass: "layin", start: 0, end: 1 }, { pass: "shade", start: 1, end: 2 },
    { pass: "burnish", start: 2, end: 3 }, { pass: "accents", start: 3, end: 4 },
  ],
  key: "cp-plate", view: { zoom: 1, cx: D / 2, cy: D / 2 },
};
const rr = replay(R as any);
rr.draw(main.ctx, rr.total(), env);

document.body.appendChild(main.canvas);
(main.canvas as HTMLCanvasElement).id = "plate";
