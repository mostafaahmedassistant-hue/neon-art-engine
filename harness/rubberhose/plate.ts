// RUBBER HOSE plate: the driver kit_rubberhose.rs reproduces mark for mark. 720x1280, t=0.5.
// The scene is a z-ordered list of parts; fills are the back of the cel, the ink is the front and
// goes on its own layer; then the film print.
import { cb, qb, ell, capsule, rect, noodle, wob, schedule, paintFills, inkCel, filmPrint, type Part } from "../../src/canvas-core/rubberHoseKit";
import { fractal } from "../../src/canvas-core/core";

export const W = 720, H = 1280;
const c3 = (r: number, g: number, b: number, a = 1) => `rgba(${Math.round(r * 255)},${Math.round(g * 255)},${Math.round(b * 255)},${a})`;
const SKY = c3(0.93, 0.90, 0.82), CREAM = c3(0.96, 0.93, 0.85), RED = c3(0.80, 0.18, 0.15),
      BLUE = c3(0.16, 0.28, 0.42), OCHRE = c3(0.78, 0.58, 0.22), BROWN = c3(0.35, 0.24, 0.16);

const part = (): Part => ({ fills: [], outline: [], ow: 5, orank: 0, details: [], knock: true });
const withFill = (p: Part, pts: number[][], col: string, rank: number) => { p.fills.push({ pts: pts as any, col, rank }); return p; };
const withOutline = (p: Part, o: number[][][], w: number, rank: number) => { p.outline = o as any; p.ow = w; p.orank = rank; return p; };
const withDetail = (p: Part, pts: number[][], w: number, rank: number, closed = false) => { p.details.push({ pts: pts as any, w, rank, closed }); return p; };

export const scene = (w: number, h: number): Part[] => {
  const parts: Part[] = [];
  // the sheet behind everything
  const back = withFill(part(), rect(-20, -20, w + 20, h + 20), SKY, 0); back.knock = false; parts.push(back);
  // a sun, upper left, with its rays
  const sx = w * 0.24, sy = h * 0.20, sr = w * 0.13;
  let sun = withFill(part(), ell(sx, sy, sr, sr, 0, 40), OCHRE, 1);
  withOutline(sun, [ell(sx, sy, sr, sr, 0, 40)], 4, 1);
  for (let k = 0; k < 12; k++) {
    const a = (k / 12) * Math.PI * 2;
    const a0 = [sx + Math.cos(a) * sr * 1.22, sy + Math.sin(a) * sr * 1.22];
    const a1 = [sx + Math.cos(a) * sr * 1.62, sy + Math.sin(a) * sr * 1.62];
    withDetail(sun, wob([a0, a1] as any, 3.0, k + 3), 4, 1);
  }
  parts.push(sun);
  // the ground: a band with a rolling top edge
  const gy = h * 0.72, gp: number[][] = [];
  for (let i = 0; i <= 24; i++) { const x = -20 + (w + 40) * (i / 24); gp.push([x, gy + (fractal(700, x, 0, 0.004, 0.004, 2) - 0.5) * 46]); }
  gp.push([w + 20, h + 20]); gp.push([-20, h + 20]);
  const ground = withFill(part(), gp, OCHRE, 2); withOutline(ground, [gp], 4.5, 2); parts.push(ground);
  // the character
  const cx = w * 0.52, hip = [cx, h * 0.60];
  for (const s of [-1, 1]) {
    const foot = [cx + s * w * 0.16, h * 0.735];
    const leg = noodle(hip as any, foot as any, s * 14, 18);
    const shoe = capsule([foot[0] - s * 26, foot[1] + 10], [foot[0] + s * 44, foot[1] + 14], 15, 10);
    const lp = withFill(part(), capsule(hip as any, foot as any, 15, 10), BLUE, 3);
    withOutline(lp, [capsule(hip as any, foot as any, 15, 10)], 4, 3);
    withDetail(lp, wob(leg, 2.0, 11 + s), 3, 4); parts.push(lp);
    const sp = withFill(part(), shoe, BROWN, 5); withOutline(sp, [shoe], 4, 5); parts.push(sp);
  }
  const chest = [cx, h * 0.47];
  const tp = withFill(part(), capsule(hip as any, chest as any, 46, 14), RED, 6);
  withOutline(tp, [capsule(hip as any, chest as any, 46, 14)], 4.5, 6);
  withDetail(tp, wob([[cx - 30, h * 0.545], [cx + 30, h * 0.545]], 2.0, 21), 3, 7); parts.push(tp);
  for (const s of [-1, 1]) {
    const sh = [cx + s * 42, h * 0.475], hand = [cx + s * w * 0.20, h * 0.42];
    const arm = noodle(sh as any, hand as any, s * 22, 18);
    const ap = withFill(part(), capsule(sh as any, hand as any, 12, 10), RED, 8);
    withOutline(ap, [capsule(sh as any, hand as any, 12, 10)], 4, 8);
    withDetail(ap, wob(arm, 2.0, 31 + s), 3, 9); parts.push(ap);
    const glove = ell(hand[0], hand[1], 26, 22, s * 0.4, 24);
    const gpr = withFill(part(), glove, CREAM, 10); withOutline(gpr, [glove], 4, 10); parts.push(gpr);
  }
  const head = ell(cx, h * 0.345, 92, 84, 0, 44);
  const hp = withFill(part(), head, CREAM, 11); withOutline(hp, [head], 5, 11);
  withDetail(hp, wob(ell(cx - 32, h * 0.325, 9, 13, 0, 16), 1.5, 41), 3, 12, true);
  withDetail(hp, wob(ell(cx + 32, h * 0.325, 9, 13, 0, 16), 1.5, 42), 3, 12, true);
  withDetail(hp, wob(qb([cx - 34, h * 0.375], [cx, h * 0.415], [cx + 34, h * 0.375], 20), 1.5, 43), 3.2, 13);
  parts.push(hp);
  // a hat, so the silhouette reads at a glance
  const brim = capsule([cx - 104, h * 0.285], [cx + 104, h * 0.285], 11, 10);
  const crown = capsule([cx, h * 0.245], [cx, h * 0.285], 42, 12);
  const hat = withFill(part(), brim, BROWN, 14); withFill(hat, crown, BROWN, 14);
  withOutline(hat, [brim, crown], 4, 14); parts.push(hat);
  return parts;
};

export const draw = (ctx: CanvasRenderingContext2D) => {
  const surface = (w: number, h: number) => { const c = document.createElement("canvas"); c.width = w; c.height = h; return { canvas: c, ctx: c.getContext("2d")! } as any; };
  const env: any = { W, H, scale: 1, cache: new Map(), canvas: surface, image: () => undefined, root: true };
  const parts = scene(W, H);
  const { ink, fill } = schedule(parts);
  paintFills(ctx as any, parts, fill, 1);
  // the cel: the ink is the FRONT and knocks out only what is under the ink
  const il = surface(W, H);
  inkCel(il.ctx, parts, ink, 1);
  ctx.drawImage(il.canvas, 0, 0);
  filmPrint(ctx as any, env, 0);
};
