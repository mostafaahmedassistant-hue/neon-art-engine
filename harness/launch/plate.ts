// LAUNCH PLATE. The 0.18.0 launch kit's arithmetic and geometry, drawn as its own graph: the six time
// curves, a spring and a press trace, a camera move applied to a grid (zoom travels in log space, so
// the grid's spacing is the camera's own reading), an ink blot at three seeds, and the pointer at rest
// and pressed. NOT in this plate, because they are not geometry: plateLayer (which draws another whole
// film into a surface), drawChatFrame and every SANS/MONO text call (the engine's CSS font stack).
// This file IS the plate definition; the Rust kit_launch.rs draws the same calls in the same order.
import type { P } from "../../src/canvas-core/core";
import { clamp, ramp, inOut, out3, in3, expo, spring, press, camLerp, HOME, toScreen, blot, pointer, rr, type Cam } from "../../src/canvas-core/launchKit";

const W = 1080, H = 1080;
const c = (document.getElementById("c") as HTMLCanvasElement).getContext("2d")!;
c.setTransform(1, 0, 0, 1, 0, 0);
c.fillStyle = "#ece6da"; c.fillRect(0, 0, W, H);

const poly = (pts: [number, number][], col: string, w: number) => { c.strokeStyle = col; c.lineWidth = w; c.lineJoin = "round"; c.beginPath(); pts.forEach(([x, y], i) => (i ? c.lineTo(x, y) : c.moveTo(x, y))); c.stroke(); };
const curve = (f: (u: number) => number, x0: number, y0: number, w: number, h: number, col: string) =>
  poly(Array.from({ length: 61 }, (_, i) => [x0 + (i / 60) * w, y0 + h - f(i / 60) * h] as [number, number]), col, 3);

curve(inOut, 50, 60, 150, 140, "#d4622b");
curve(out3, 220, 60, 150, 140, "#1d1a16");
curve(in3, 390, 60, 150, 140, "#6f675c");
curve(expo, 560, 60, 150, 140, "#a9471a");
curve((u) => clamp(spring(u * 30, 0, 0.45, 0.72)), 730, 60, 150, 140, "#1d1a16");
curve((u) => clamp(press(u * 30, 6, 16)), 900, 60, 130, 140, "#6f675c");

// the camera move: home to a pushed-in view, the grid's spacing following the zoom
const A: Cam = HOME, B: Cam = { c: [1180, 470], z: 2.4 };
for (let i = 0; i <= 4; i++) {
  const cam = camLerp(A, B, i / 4);
  const s = cam.z;
  c.strokeStyle = "#a39a8c"; c.lineWidth = 1;
  for (let gx = 0; gx < 6; gx++) for (let gy = 0; gy < 3; gy++) {
    const p = toScreen(cam, [900 + gx * 60, 300 + gy * 60], W, 540);
    c.strokeRect(p[0] - 8 * s, p[1] - 8 * s, 16 * s, 16 * s);
  }
}

// the blot, three seeds, and the pointer at rest and pressed
[[260, 800, 120, 7], [520, 860, 90, 8], [820, 820, 110, 9]].forEach(([x, y, r, s]) => {
  const pts = blot([x, y] as P, r, s as number);
  c.fillStyle = "#1d1a16"; c.beginPath(); pts.forEach(([px, py], i) => (i ? c.lineTo(px, py) : c.moveTo(px, py))); c.closePath(); c.fill();
});
pointer(c, [300, 960], 0, 1.35);
pointer(c, [380, 960], 1, 1.35);
c.strokeStyle = "#6f675c"; c.lineWidth = 1.5; rr(c, 60, 700, 200, 120, 18); c.stroke();
rr(c, 640, 690, 120, 60, 12); c.fillStyle = "rgba(212,98,43,0.25)"; c.fill();

(window as any).__done = true;
