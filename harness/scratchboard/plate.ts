// The scratchboard kit's driver plate, drawn by the ENGINE'S OWN 0.18.0 KIT. The kit exports the
// four fields (part, tone, ang, len); the cut is the plate's, and it is the same cut on both sides.
//
// Built and shot by `node harness/build-reference.mjs scratchboard <path to 0.18.0 src/canvas-core>`.
import { type P } from "./core";
import { lynxField } from "./scratchboardKit";

const W = 720, H = 1280;
const BOARD = "#0c0b0a", CLAY = "#ebe5d8";
const DESIGN_W = 1080, DESIGN_H = 1920, OX = 180, OY = 110;

const cv = document.createElement("canvas");
cv.width = W; cv.height = H;
const ctx = cv.getContext("2d")!;
ctx.fillStyle = BOARD; ctx.fillRect(0, 0, W, H);

const F = lynxField(DESIGN_W, DESIGN_H);
const clamp = (v: number, a = 0, b = 1) => (v < a ? a : v > b ? b : v);
const idx = (x: number, y: number) => Math.max(0, Math.min(F.gh - 1, Math.floor(y / F.G))) * F.gw + Math.max(0, Math.min(F.gw - 1, Math.floor(x / F.G)));
const bil = (arr: Float32Array, x: number, y: number) => {
  const fx = x / F.G - 0.5, fy = y / F.G - 0.5;
  const i = Math.max(0, Math.min(F.gw - 2, Math.floor(fx))), j = Math.max(0, Math.min(F.gh - 2, Math.floor(fy)));
  const a = clamp(fx - i), b = clamp(fy - j), q = j * F.gw + i;
  return (arr[q] * (1 - a) + arr[q + 1] * a) * (1 - b) + (arr[q + F.gw] * (1 - a) + arr[q + F.gw + 1] * a) * b;
};
const partAt = (x: number, y: number) => F.part[idx(x, y)];
const toneAt = (x: number, y: number) => (partAt(x, y) ? bil(F.tone, x, y) : 0);
const lenAt = (x: number, y: number) => bil(F.len, x, y);
const dir = (x: number, y: number): P => {
  const fx = x / F.G - 0.5, fy = y / F.G - 0.5;
  const i = Math.max(0, Math.min(F.gw - 2, Math.floor(fx))), j = Math.max(0, Math.min(F.gh - 2, Math.floor(fy)));
  const a = clamp(fx - i), b = clamp(fy - j), q = j * F.gw + i;
  let cx = 0, cy = 0;
  [[q, (1 - a) * (1 - b)], [q + 1, a * (1 - b)], [q + F.gw, (1 - a) * b], [q + F.gw + 1, a * b]].forEach(([k, w]) => {
    if (F.part[k]) { cx += Math.cos(F.ang[k]) * w; cy += Math.sin(F.ang[k]) * w; }
  });
  const l = Math.hypot(cx, cy) || 1;
  return [cx / l, cy / l];
};

// one cut flick: a tapered ribbon, widest where the knife bites in
const flick = (a: P, b: P, w: number, alpha: number) => {
  const dx = b[0] - a[0], dy = b[1] - a[1], l = Math.hypot(dx, dy);
  if (l < 0.3) return;
  const nx = -dy / l, ny = dx / l, steps = 4, left: P[] = [], right: P[] = [];
  for (let i = 0; i <= steps; i++) {
    const t = i / steps, px = a[0] + dx * t, py = a[1] + dy * t;
    const prof = Math.max(0.08, Math.min(1, Math.min(t / 0.3, (1 - t) / 0.55)));
    const h = (w * prof) / 2;
    left.push([px + nx * h, py + ny * h]);
    right.push([px - nx * h, py - ny * h]);
  }
  right.reverse();
  ctx.globalAlpha = alpha;
  ctx.fillStyle = CLAY;
  ctx.beginPath();
  const all = [...left, ...right];
  all.forEach(([x, y], i) => (i ? ctx.lineTo(x, y) : ctx.moveTo(x, y)));
  ctx.closePath();
  ctx.fill();
  ctx.globalAlpha = 1;
};

const STEP = 4;
for (let fy = 0; fy < H; fy += STEP) {
  for (let fx = 0; fx < W; fx += STEP) {
    const x = fx + OX, y = fy + OY, tone = toneAt(x, y);
    if (tone <= 0.02) continue;
    const d = dir(x, y);
    const ln = Math.max(2, Math.min(20, lenAt(x, y) * 0.85));
    const ww = 2.2 + 2.4 * tone, a = 0.30 + 0.60 * tone, o = Math.min(ln * 0.35, 6);
    flick([fx - d[0] * o, fy - d[1] * o], [fx + d[0] * (ln - o), fy + d[1] * (ln - o)], ww, a);
  }
}

document.body.appendChild(cv);
cv.id = "plate";
