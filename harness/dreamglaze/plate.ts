// The dream-glaze kit's driver plate, drawn by the ENGINE'S OWN 0.18.0 KIT: two standing forms over
// a ground the picture paints itself, raised, lit by one sun, then the linen surface over everything.
//
// Built and shot by `node harness/build-reference.mjs dreamglaze <path to 0.18.0 src/canvas-core>`.
import { Gfx, PENCIL, type Env } from "./core";
import { OUT, cl, curve, ball, lin, paintForms, raise, ramp, surface, sunlight, tube, type C3, type Painter } from "./dreamGlazeKit";

const W = 720, H = 1280;

try {
  const mk = (w: number, h: number) => { const cv = document.createElement("canvas"); cv.width = w; cv.height = h; return { canvas: cv, ctx: cv.getContext("2d")! }; };
  const main = mk(W, H);
  const env: Env = { W, H, scale: 1, canvas: mk, cache: new Map() };
  const g = new Gfx(main.ctx, env, 0, PENCIL);

  // the sky and the ground, painted per pixel by the picture itself
  const img = main.ctx.createImageData(W, H), d = img.data;
  const tone = (v: number) => Math.round(255 * Math.pow(1 - Math.exp(-1.35 * Math.max(0, 7.0 * v)), 1 / 2.2));
  for (let y = 0; y < H; y++) {
    const fy = y / H;
    for (let x = 0; x < W; x++) {
      const col: C3 = [0, 0, 0];
      if (fy < 0.62) ramp([[0, lin("#243247")], [0.55, lin("#6d6a63")], [1, lin("#c9a184")]], cl(fy / 0.62), col);
      else ramp([[0, lin("#6a5a48")], [1, lin("#2b2119")]], cl((fy - 0.62) / 0.38), col);
      const i = (y * W + x) * 4;
      d[i] = tone(col[0]); d[i + 1] = tone(col[1]); d[i + 2] = tone(col[2]); d[i + 3] = 255;
    }
  }
  main.ctx.putImageData(img, 0, 0);

  const col = curve([[300, 1180, 46], [292, 900, 52], [312, 700, 44]], 14);
  const objs = [tube(col, 4, 1), ball([470, 980, 96], 2)];
  const R = raise(env, W, H, objs);
  const sun = sunlight([0.62, 0.55, 0.56]);
  const paint: Painter = (b, mat, x, y, hh, nx, ny, nz, a1, a2, e) => {
    const albedo: C3 = mat > 1.5 ? lin("#b9a184") : lin("#7a3a2c");
    const sh = sun.sunAt(b, x, y, hh);
    const ao = cl(e * 0.02 + 0.55);
    sun.light(albedo, nx, ny, nz, sh, ao, 0.35, 24);
    const hb = b.Hb[Math.min(b.DH - 1, y | 0) * b.DW + Math.min(b.DW - 1, x | 0)];
    const k = 1 - 0.25 * cl(hb / 40);
    for (let i = 0; i < 3; i++) OUT[i] *= k;
  };
  const { objL } = paintForms(env, R, paint);
  g.cur.drawImage(objL.canvas as CanvasImageSource, 0, 0);
  surface(g.cur, env, W, H);

  document.body.appendChild(main.canvas);
  (main.canvas as HTMLCanvasElement).id = "plate";
  document.title = "OK";
} catch (e: any) {
  document.title = "ERR " + (e && e.message) + " | " + String((e && e.stack) || "").split("\n").slice(1, 3).join(" | ");
}
