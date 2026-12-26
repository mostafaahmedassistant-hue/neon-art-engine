// The engine's own paintedOil kit, drawn through the engine's own modules: the reference the Rust
// plate is measured against. Same content as kit_paintedoil::plate at t = 0.5.
import { weave, oilStroke, fill } from "/tmp/engine/src/canvas-core/paintedOilKit";
import { blob, mix } from "/tmp/engine/src/canvas-core/gallery";

const W = 1080, H = 1080, T = 0.5;
const cv = document.createElement("canvas");
cv.width = W; cv.height = H;
document.body.appendChild(cv);
const ctx = cv.getContext("2d")!;
// the kit expects a Gfx-shaped object: `main` (the surface), `cur` (the 2D context), `env`
const g: any = {
  main: ctx,
  cur: ctx,
  env: { W, H, scale: 1, canvas: (w: number, h: number) => { const c = document.createElement("canvas"); c.width = w; c.height = h; return { ctx: c.getContext("2d")!, canvas: c }; }, cache: new Map() },
  touch: () => {},
  group: (_k: string, f: () => void, o: any = {}) => { ctx.save(); if (o.alpha != null) ctx.globalAlpha = o.alpha; f(); ctx.restore(); },
};
ctx.fillStyle = "#291c12"; ctx.fillRect(0, 0, W, H);
oilStroke(g, { ctrl: [[-60, H * 0.30], [W * 0.5, H * 0.22], [W + 60, H * 0.34]], w: 210, c0: "#4a3222", c1: "#2b1c12", load: 1, dry: 0.25, impasto: 0.35, alpha: 1, jit: 0.16, soft: 0.12, seed: 11 }, 1);
oilStroke(g, { ctrl: [[-40, H * 0.78], [W * 0.55, H * 0.74], [W + 40, H * 0.80]], w: 190, c0: "#a97a45", c1: "#8a5f34", load: 1, dry: 0.3, impasto: 0.3, alpha: 1, jit: 0.15, soft: 0.1, seed: 12 }, 1);
const shapes: [number, number, number, number, string, string][] = [
  [0.30, 0.42, 0.52, 0.72, "#b8471f", "#8d2f14"],
  [0.16, 0.62, 0.34, 0.86, "#7f9b3e", "#5d7329"],
  [0.46, 0.74, 0.62, 0.92, "#93b04a", "#6d8531"],
];
shapes.forEach(([bx, by, ex, ey, lo, hi], i) => {
  const x0 = bx * W, y0 = by * H, x1 = ex * W, y1 = ey * H;
  const region = blob((x0 + x1) / 2, (y0 + y1) / 2, (x1 - x0) / 2, (y1 - y0) / 2, 30 + i, 0.06, 18, 0);
  const strokes = fill({ region, step: 13, len: 62, w: 15, dir: () => 0.06, color: (x, y) => mix(lo, hi, Math.min(1, Math.max(0, (x / W) * 0.6 + (y / H) * 0.4))), seed: 40 + i, load: 1, dry: 0.3, impasto: 0.45, bend: 0.2, sweep: 0.35, jit: 0.16, soft: 0.12 });
  const travel = Math.min(1, Math.max(0, T * 2));
  for (const s of strokes) oilStroke(g, s, travel);
});
weave(g, 0.35);
document.title = "done";
