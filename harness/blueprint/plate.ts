// BLUEPRINT plate: the driver the Rust kit_blueprint.rs reproduces mark for mark. 720x1280, t=0.5.
// A cyanotype sheet: the ground with its uneven exposure and fold lines, the ruled border with zone
// marks, a compass circle and a chain ring, a hand-ruled part with section lining, two dimensions
// with arrows and figures, a numbered balloon, a callout with its leader, and the inclined-gothic
// lettering that titles the plate.
import { Gfx } from "../../src/canvas-core/core";
import { kit, sheet, border, DRAFT, WHITE, CYAN, DIM } from "../../src/canvas-core/blueprintKit";

export const W = 720, H = 1280;
export const draw = (ctx: CanvasRenderingContext2D) => {
  const surface = (w: number, h: number) => { const c = document.createElement("canvas"); c.width = w; c.height = h; return { canvas: c, ctx: c.getContext("2d")! } as any; };
  const env: any = { W, H, scale: 1, cache: new Map(), canvas: surface, image: () => undefined, root: true };
  const g = new Gfx(ctx as any, env, 0, DRAFT), k = kit(g);
  sheet(k);
  border(k, 1);
  k.circle(360, 300, 90, 1.6, { seed: 5 });
  k.chainRing(360, 300, 150, 1.1, { seed: 7 });
  const part: [number, number][] = [[280, 560], [440, 560], [440, 700], [280, 700]];
  k.fill(part, CYAN, 0.25);
  k.hatch(part, 0.7, 9, 0.9, 11, { progress: 1 });
  k.pen([...part, part[0]], 1.8, { seed: 3, closed: true, taper: 0.4 });
  k.dim([280, 560], [440, 560], -40, "160", 21, 1, { cap: 11 });
  k.dim([440, 560], [440, 700], 40, "140", 31, 1, { cap: 11 });
  k.balloon("1", [470, 520], [430, 580], 41);
  k.callout("SECTION A-A", [120, 980], [330, 700], 51, "left", 1, 12);
  k.text("BLUEPRINT KIT", 120, 1080, { cap: 16, seed: 61 });
  void WHITE; void DIM;
};
