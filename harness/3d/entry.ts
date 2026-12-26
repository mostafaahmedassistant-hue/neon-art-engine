// Page entry for the 3d plate harness: build the env the engine's Env contract asks for, draw a
// plate, hand back a PNG data URL. Nothing here decides any pixel.
import { drawPlate, N } from "./plate";
import { registerTypefaces } from "../../src/canvas-core/typefaces";

const makeEnv = (W: number, H: number) => {
  const surf = (w: number, h: number) => { const c = document.createElement("canvas"); c.width = w; c.height = h; return { canvas: c, ctx: c.getContext("2d")! }; };
  return {
    W, H, scale: 1,
    canvas: surf,
    webgl: (w: number, h: number) => { const c = document.createElement("canvas"); c.width = w; c.height = h; return c; },
    cache: new Map<string, unknown>(),
  };
};

let env: any = null;
(window as any).KIT3D = {
  async ready() { registerTypefaces(); await (document as any).fonts.ready; return N; },
  png(W: number, H: number, t: number, move: any) {
    if (!env || env.W !== W || env.H !== H) env = makeEnv(W, H);
    const out = document.createElement("canvas"); out.width = W; out.height = H;
    const ctx = out.getContext("2d")!;
    drawPlate(ctx as any, env, t, move);
    return out.toDataURL("image/png");
  },
};
