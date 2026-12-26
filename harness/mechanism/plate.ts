// MECHANISM plate: the driver the Rust kit_mechanism.rs reproduces mark for mark. 720x1280, t=0.5.
// The kit's own reference hand (flatHand), one free-angle axonometric camera, a bearing block:
// a cast base plate, a turned boss with section seams, a brass lever arm, a small boss on it.
import { Cam, setHand, setReveal, flatHand, box, prism, circle, hull, tone, Material } from "../../src/canvas-core/mechanismKit";

export const W = 720, H = 1280;
export const draw = (ctx: CanvasRenderingContext2D) => {
  setHand(flatHand());
  setReveal(1, 1, "#f3f0e8");
  const hand = flatHand();
  hand.sheet(ctx as any, W, H);
  hand.frame(ctx as any, W, H, 1);
  const cam = new Cam(38, 32, 6.6, 330, 700);
  const steel: Material = { ramp: ["#5c6672", "#79848f", "#98a2ac", "#b8c0c8", "#dbe1e6"], ink: "#20262c", seam: "#3d454d" };
  const brass: Material = { ramp: ["#7a5c1e", "#a07c2a", "#c39a3c", "#dcb95e", "#f0d99a"], ink: "#33280c", seam: "#5a4715" };
  const cast: Material = { ramp: ["#4a4a4a", "#6a6a6a", "#8a8a8a", "#aaaaaa", "#cccccc"], ink: "#1c1c1c", seam: "#3a3a3a" };
  box(ctx as any, cam, 0, 0, 0, 90, 60, 14, cast, { bevel: 2, r: 6 });
  prism(ctx as any, cam, circle(45, 30, 22, 40), 14, 26, steel, { seams: [8, 20], bevel: 1.5 });
  box(ctx as any, cam, 55, 18, 14, 40, 16, 10, brass, {});
  prism(ctx as any, cam, circle(75, 26, 9, 32), 24, 8, steel, {});
  hand.text(ctx as any, "FIG 3", 90, 1080, { cap: 22 });
  hand.text(ctx as any, "BEARING BLOCK", 90, 1120, { cap: 14, soft: true });
  void hull; void tone;
};
