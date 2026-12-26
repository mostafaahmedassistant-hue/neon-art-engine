// ISOMETRIC plate: the driver the Rust kit_isometric.rs reproduces mark for mark.
// 720x1280, t=0.5, probe off. Ground, one camera, three boxes, a flat plane and crisp edges.
import { Iso } from "../../src/canvas-core/isometricKit";

export const W = 720, H = 1280;
export const draw = (ctx: CanvasRenderingContext2D) => {
  ctx.fillStyle = "#f3f0e8"; ctx.fillRect(0, 0, W, H);
  const iso = new Iso(ctx as any, 108, 330, 700);
  const A = { top: "#dfe7ef", left: "#a9bed2", right: "#7f9ab4" };
  const B = { top: "#f0d9b5", left: "#d4b184", right: "#b08a5e" };
  const C = { top: "#d9e8d2", left: "#a9c8a0", right: "#7fa176" };
  iso.line(iso.p(-0.6, 1.2, 0), iso.p(4.2, 1.2, 0), "#5c6a76", 1.6, 0.55);
  iso.make(iso.boxFaces(0, 0, 0, 2, 2, 1, A), 1, "#ffffff");
  iso.make(iso.boxFaces(0.25, 0.25, 1, 1.25, 1.25, 2.6, B), 1, "#ffffff");
  iso.make(iso.boxFaces(2, 0, 0, 3, 1.6, 1.4, C), 1, "#ffffff");
  iso.face([[3.2, 0.4, 0], [4, 0.4, 0], [4, 1.2, 0], [3.2, 1.2, 0]], "#cfd8e0", 0.9);
  const e = (a: [number, number, number], b: [number, number, number], c: string, w: number) => iso.line(iso.p(...a), iso.p(...b), c, w);
  e([0, 0, 1], [2, 0, 1], "#4c5b68", 1.2);
  e([2, 0, 1], [2, 2, 1], "#4c5b68", 1.2);
  e([0.25, 0.25, 2.6], [1.25, 0.25, 2.6], "#4c5b68", 1.2);
};
