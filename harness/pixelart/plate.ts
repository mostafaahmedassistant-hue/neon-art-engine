// PIXELART plate: the driver the Rust kit_pixelart.rs reproduces mark for mark. 720x1280, a 36x64
// grid, three passes (blocking, cleanup+shading, highlights), then blit of the finished picture.
import { PixelDraft, limb, celPlan, blit } from "../../src/canvas-core/pixelArtKit";

export const W = 720, H = 1280;
const G = 36, HH = 64;
const palette = ["#12161d", "#2b3a4a", "#4a6d8c", "#8fb8d4", "#e8e2d0", "#d94f3d", "#f2b134", "#3f8f5a"];

export const draw = (ctx: CanvasRenderingContext2D) => {
  const d = new PixelDraft(G, HH, 0);
  d.setPass(0);
  d.begin("fill");
  d.rect(0, 0, G, HH, 1); // the ground band: the whole grid is painted
  const limbPts: [number, number][] = [[10, 46], [12, 34], [15, 24], [18, 16]];
  for (const i of PixelDraft.cover(limb(limbPts, 4, 1.5), G, HH)) d.px(i % G, Math.floor(i / G), 2);
  d.rect(16, 10, 10, 10, 4);
  d.end();
  d.setPass(1);
  d.begin("pencil");
  d.line(18, 12, 24, 18, 3);
  d.line(18, 16, 24, 12, 1);
  d.end();
  d.begin("cluster");
  for (let y = 40; y < 56; y++) for (let x = 6; x < 14; x++) if (PixelDraft.dith(x, y, 2)) d.px(x, y, 1);
  d.end();
  d.setPass(2);
  d.begin("pencil");
  d.line(17, 11, 21, 11, 6);
  d.line(8, 44, 10, 40, 7);
  d.end();
  d.end();
  const plan = celPlan(d, [6, 5, 4], 2);
  const buf = new Uint8Array(G * HH);
  for (const op of d.ops.slice(0, plan[plan.length - 1])) { buf[Math.floor(op / 16)] = op % 16; }
  blit(ctx as any, buf, G, HH, palette, W, H, "#0b0e12");
};
