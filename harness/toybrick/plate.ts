// TOYBRICK plate: the driver the Rust kit_toybrick.rs reproduces mark for mark. 720x1280, t=0.5.
// Four parts, drawn in the kit's own painter order: a 2x4 base, a 1x2 on top of it, a 1x1 round
// beside, a 2x2 slab behind.
import { Cam, drawPart, order, type Part } from "../../src/canvas-core/toyBrickKit";

export const W = 720, H = 1280;
export const draw = (ctx: CanvasRenderingContext2D) => {
  ctx.fillStyle = "#f3f0e8"; ctx.fillRect(0, 0, W, H);
  const cam = new Cam(6.5, 250, 760), hair = 1.1 * cam.s;
  const parts: Part[] = [
    { id: 0, color: "#c91a09", kind: "prism", foot: [[0, 0], [2, 0], [2, 4], [0, 4]], y0: 0, h: 3, studs: true, step: 0 },
    { id: 1, color: "#0055bf", kind: "prism", foot: [[0, 0], [1, 0], [1, 2], [0, 2]], y0: 3, h: 3, studs: true, step: 0 },
    { id: 2, color: "#f2cd37", kind: "round", foot: [[2, 1]], y0: 0, h: 3, studs: true, step: 0 },
    { id: 3, color: "#237841", kind: "prism", foot: [[3, 0], [5, 0], [5, 2], [3, 2]], y0: 0, h: 1, studs: true, step: 0 },
  ];
  const list = parts.map((p) => ({ p, dy: 0 }));
  for (const i of order(list, cam)) drawPart(ctx as any, cam, parts[i], 0, hair);
};
