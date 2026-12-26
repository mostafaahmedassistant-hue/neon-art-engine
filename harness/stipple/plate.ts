// The stipple kit's driver plate, drawn by the ENGINE'S OWN 0.18.0 KIT: its tone raster, cut into
// dots by the plate (the same cut on both sides).
//
// Built and shot by `node harness/build-reference.mjs stipple <path to 0.18.0 src/canvas-core>`.
import { shellTone } from "./stippleKit";

const W = 720, H = 1280;
const INK = "#15120e", PAPER = "#fbfaf5";

const cv = document.createElement("canvas"); cv.width = W; cv.height = H;
const ctx = cv.getContext("2d")!;
ctx.fillStyle = PAPER; ctx.fillRect(0, 0, W, H);

const tone = shellTone(W, H).raster;
const clamp = (v: number, a = 0, b = 1) => (v < a ? a : v > b ? b : v);
const STEP = 3, DOT = 1.22;

for (let y = 0; y < H; y += STEP) {
  for (let x = 0; x < W; x += STEP) {
    const t = tone[y * W + x];
    const keep = clamp((t - 0.02) * 1.15);
    if (!(keep > 0)) continue;
    const jx = Math.abs((Math.sin(x * 12.9898 + y * 78.233) * 43758.5453) % 1);
    const jy = Math.abs((Math.sin(x * 39.3468 + y * 11.135) * 24634.6345) % 1);
    if (!(jx < keep)) continue;
    const cx = x + jy * 2, cy = y + jx * 2, r = DOT * (0.75 + 0.5 * jy);
    ctx.globalAlpha = 0.55 + 0.45 * t;
    ctx.fillStyle = INK;
    ctx.beginPath();
    ctx.moveTo(cx + r, cy);
    for (let k = 1; k <= 12; k++) { const a = (k / 12) * Math.PI * 2; ctx.lineTo(cx + Math.cos(a) * r, cy + Math.sin(a) * r); }
    ctx.closePath();
    ctx.fill();
  }
}
ctx.globalAlpha = 1;

document.body.appendChild(cv);
cv.id = "plate";
