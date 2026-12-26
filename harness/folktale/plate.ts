// FOLK-TALE PLATE. The 0.18.0 folkTale kit's depth grammar on one subject: bare graphite at the
// back (pencil, sketch, lineLeaf), a mid-distance painted band that thins out into the drawing
// (gouache with dry-brush drags and mottle, faded through a gradient mask), a brush front sweeping
// the far field (reveal), and opaque foreground petals and a disc (petal, gouache, stroke).
// This file IS the plate definition; the Rust kit_folktale.rs draws the same calls in the same order.
import { PENCIL, type Env, type P } from "../../src/canvas-core/core";
import { Gfx } from "../../src/canvas-core/core";
import {
  PAPER, pencil, sketch, gouache, reveal, faded, ramp, stroke, petal, lineLeaf, type Box, type Line,
} from "../../src/canvas-core/folkTaleKit";

const W = 1080, H = 1080;
const canvas = document.getElementById("c") as HTMLCanvasElement;
const c = canvas.getContext("2d")!;
const env: Env = {
  W, H, scale: 1, cache: new Map(),
  canvas: (w: number, h: number) => { const el = document.createElement("canvas"); el.width = w; el.height = h; return { canvas: el, ctx: el.getContext("2d")! }; },
};
const g = new Gfx(c, env, 0, PENCIL);
const rad = (d: number) => (d * Math.PI) / 180;

// ---------------------------------------------------------------- the cream sheet
c.setTransform(1, 0, 0, 1, 0, 0);
c.fillStyle = PAPER; c.fillRect(0, 0, W, H);

// ---------------------------------------------------------------- back: the drawing itself
const hills: Line[] = [
  { pts: [[-20, 520], [160, 470], [330, 495], [520, 455], [700, 480], [880, 450], [1100, 470]], seed: 11, w: 1.2, a: 0.6 },
  { pts: [[-20, 560], [200, 540], [420, 555], [640, 535], [860, 552], [1100, 540]], seed: 12, w: 0.9, a: 0.45 },
];
sketch(c, hills, 1);
pencil(c, { pts: [[300, 500], [300, 400], [372, 352], [444, 400], [444, 500], [300, 500]], seed: 13, w: 1.2, a: 0.7, closed: true }, 1);
pencil(c, { pts: [[336, 500], [336, 452], [372, 452], [372, 500]], seed: 14, w: 1.0, a: 0.6 }, 1);
lineLeaf(c, { x: 190, y: 512, a: rad(-64), len: 132, wid: 58, col: "#7f8f5a", seed: 5 }, 1);

// ---------------------------------------------------------------- middle: paint that thins out
// a wash band on the scratch sheet, dissolved upward into the bare drawing
faded(g, [0, 430, 1080, 620], (m) => ramp(m, [0, 430, 1080, 620], [0, 620], [0, 430], [[0, 1], [0.55, 0.75], [1, 0]]), (s) => {
  gouache(s, [[-20, 600], [180, 560], [400, 585], [620, 555], [860, 580], [1100, 560], [1100, 700], [-20, 700]], "#a8b271", {
    seed: 21, tex: { cols: ["#9aa765", "#b7c07f"], n: 44, len: 64, w: 13, ang: 0.08, jit: 0.3, a: 0.3 }, mottle: { cols: ["#8f9b5c", "#c2c98d"], n: 34, r: 17, a: 0.34 }, rim: "#7d8a4e", rimW: 2, rimA: 0.3, wob: 5,
  });
});

// ---------------------------------------------------------------- the brush front over the far field
reveal(c, [0, 600, 1080, 760], rad(6), 0.82, 44, () => {
  gouache(c, [[-20, 700], [240, 672], [520, 700], [780, 668], [1100, 692], [1100, 800], [-20, 800]], "#8fa25e", {
    seed: 31, tex: { cols: ["#84975a", "#a3b374"], n: 30, len: 58, w: 11, ang: 0.12, jit: 0.3, a: 0.26 }, mottle: { cols: ["#76874e", "#aebd7d"], n: 24, r: 15, a: 0.3 },
  });
});

// ---------------------------------------------------------------- foreground: petals and a disc
const cx = 720, cy = 800;
for (let i = 0; i < 8; i++) {
  const ang = (i / 8) * Math.PI * 2 - 0.35;
  petal(c, cx, cy, ang, 44, 190, 96, "#e8a33a", "#c07a1c", 100 + i, 1, 1);
}
gouache(c, [[cx - 46, cy], [cx, cy - 46], [cx + 46, cy], [cx, cy + 46]], "#5a3a16", { seed: 41, mottle: { cols: ["#6d4a1e", "#3f2810"], n: 40, r: 9, a: 0.5 }, rim: "#2d1d0b", rimW: 2, rimA: 0.5 });
stroke(c, [[cx, cy + 40], [cx - 18, cy + 190], [cx + 6, cy + 330]], 14, 7, "#6f8a44", 1, 1);
for (let i = 0; i < 3; i++) petal(c, 250, 900, -2.2 + i * 0.42, 24, 120, 62, "#d98a3c", "#a85c1c", 210 + i, 1, 0.95);

(window as any).__done = true;
