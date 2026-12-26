// HALFTONE plate: the driver the Rust kit_halftone.rs reproduces mark for mark. 720x1280, t=0.5.
// Sheet, then the painted original held as two separations, then the black plate screened at 45
// degrees and the spot at 15, then the press starved a little.
import { newTone, over, screenDots, plateLayer, newsprint, starve, toneAt, type Tone, type Layer, type Env } from "../../src/canvas-core/halftoneKit";

export const W = 720, H = 1280;
export const draw = (ctx: CanvasRenderingContext2D) => {
  const surface = (w: number, h: number) => { const c = document.createElement("canvas"); c.width = w; c.height = h; return { canvas: c, ctx: c.getContext("2d")! } as any; };
  const env: any = { W, H, scale: 1, cache: new Map(), canvas: surface, image: () => undefined, root: true };
  // THE SHEET. newsprint() returns a layer; it does not paint into anything. Draw it.
  const paper: Layer = newsprint(env, "newsprint");
  ctx.drawImage(paper.canvas, 0, 0);
  // the original: a lit sphere over a floor, painted in k/s
  const tw = 180, th = 320, tone: Tone = newTone(tw, th, W, H);
  const paint = surface(tw, th);
  const d = paint.ctx.getImageData(0, 0, tw, th), px = d.data;
  for (let j = 0; j < th; j++) for (let i = 0; i < tw; i++) {
    const x = (i + 0.5) / tw, y = (j + 0.5) / th, dx = (x - 0.5) * 2.2, dy = (y - 0.36) * 2.2, dd = Math.hypot(dx, dy), q = (j * tw + i) * 4;
    if (dd < 0.42) { const lit = Math.max(0, Math.min(1, 1 - dd * 1.05)); px[q] = Math.round(Math.max(0, 0.82 - lit * 0.72) * 255); px[q + 1] = Math.round(lit * 0.55 * 255); px[q + 2] = 255; px[q + 3] = 255; }
    else if (y > 0.62) { px[q] = Math.round(Math.min(0.42, 0.16 + (y - 0.62) * 0.45) * 255); px[q + 1] = 0; px[q + 2] = 2 * 255; px[q + 3] = 255; }
  }
  paint.ctx.putImageData(d, 0, 0);
  over(tone, paint);
  // the two plates
  const dotsK = screenDots({ x0: 0, y0: 0, x1: W, y1: H }, 6.5, 45, (x: number, y: number) => toneAt(tone, tone.k, x, y), 0.55, 0.02);
  const dotsS = screenDots({ x0: 0, y0: 0, x1: W, y1: H }, 7.4, 15, (x: number, y: number) => toneAt(tone, tone.s, x, y), 0.45, 0.02);
  const black = plateLayer(env, "hl:black", dotsK, "rgba(26,23,23,1)", 3, 11);
  const spot = plateLayer(env, "hl:spot", dotsS, "rgba(204,46,38,1)", 3, 23);
  ctx.drawImage(black.canvas, 0, 0); ctx.drawImage(spot.canvas, 0, 0);
  // the press coming up to colour
  starve(ctx as any, env, [0, 0, W, H], 0.10, [0, 0]);
  (globalThis as any).__dots = [dotsK.length, dotsS.length];
};
