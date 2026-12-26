// BRAND PLATE. The 0.18.0 brand kit on one subject: an exported mark drawn from its own path strings
// (a ring of two circles, filled even-odd with a linear gradient), a diamond part carrying its own
// exported matrix, a bar part clipped to a rounded rect, the mark placed at two sizes, a lockup whose
// parts rise into place, and a dot tiled along the bottom as a frieze.
// This file IS the plate definition; the Rust kit_brand.rs draws the same calls in the same order.
import type { Ctx } from "../../src/canvas-core/core";
import { drawEl, placeEl, riseIn, tileX, type BrandElement } from "../../src/canvas-core/brandKit";

const W = 1080, H = 1080;
const c = (document.getElementById("c") as HTMLCanvasElement).getContext("2d")!;
c.setTransform(1, 0, 0, 1, 0, 0);

const RING = "M 100.000 16.000 C 146.392 16.000 184.000 53.608 184.000 100.000 C 184.000 146.392 146.392 184.000 100.000 184.000 C 53.608 184.000 16.000 146.392 16.000 100.000 C 16.000 53.608 53.608 16.000 100.000 16.000 Z M 100.000 48.000 C 128.719 48.000 152.000 71.281 152.000 100.000 C 152.000 128.719 128.719 152.000 100.000 152.000 C 71.281 152.000 48.000 128.719 48.000 100.000 C 48.000 71.281 71.281 48.000 100.000 48.000 Z";
const DOT = "M 20.000 4.000 C 28.837 4.000 36.000 11.163 36.000 20.000 C 36.000 28.837 28.837 36.000 20.000 36.000 C 11.163 36.000 4.000 28.837 4.000 20.000 C 4.000 11.163 11.163 4.000 20.000 4.000 Z";
const DIAMOND = "M 40 0 L 80 40 L 40 80 L 0 40 Z";

const MARK: BrandElement = {
  w: 200, h: 200,
  parts: [
    { d: RING, fill: { type: "lin", x1: 16, y1: 16, x2: 184, y2: 184, stops: [[0, "#c0392b", 1], [0.55, "#e0a13a", 1], [1, "#2f6f6a", 1]] }, rule: "evenodd", op: 1, bb: [16, 16, 168, 168] },
    { d: DIAMOND, fill: { type: "solid", c: "#20262e" }, rule: "nonzero", op: 0.9, bb: [0, 0, 80, 80], m: [0.9, 0, 0, 0.9, 60, 60] },
    { d: "M 0 0 L 200 0 L 200 24 L 0 24 Z", fill: { type: "solid", c: "#2f6f6a" }, rule: "nonzero", op: 1, bb: [0, 0, 200, 24], clip: { paths: [{ d: "M 0 0 L 200 0 L 200 24 L 0 24 Z", m: [1, 0, 0, 1, 0, 0] }] } },
  ],
};

const LOCK: BrandElement = {
  w: 240, h: 120,
  parts: [
    { d: "M 0 40 L 24 0 L 48 40 L 24 80 Z", fill: { type: "solid", c: "#c0392b" }, rule: "nonzero", op: 1, bb: [0, 0, 48, 80] },
    { d: "M 72 0 L 96 0 L 96 80 L 72 80 Z", fill: { type: "solid", c: "#20262e" }, rule: "nonzero", op: 1, bb: [72, 0, 24, 80] },
    { d: "M 120 40 L 144 0 L 168 40 L 144 80 Z", fill: { type: "solid", c: "#2f6f6a" }, rule: "nonzero", op: 1, bb: [120, 0, 48, 80] },
  ],
};

const SPOT: BrandElement = { w: 40, h: 40, parts: [{ d: DOT, fill: { type: "solid", c: "#c0392b" }, rule: "nonzero", op: 1, bb: [4, 4, 32, 32] }] };

c.fillStyle = "#f4efe4"; c.fillRect(0, 0, W, H);
c.fillStyle = "#e6ddcb"; c.fillRect(0, 900, W, 180);

// the mark, twice: a hero and a spot
placeEl(c, MARK, { x: 380, y: 330, h: 520 });
placeEl(c, MARK, { x: 860, y: 250, h: 260, rot: -0.18 });

// the lockup: each part rises from behind its own baseline
c.save();
c.translate(240, 620);
drawEl(c, { w: LOCK.w, h: LOCK.h, parts: [LOCK.parts[0]] } as BrandElement);
riseIn(c, LOCK.parts[1], 0.62);
drawEl(c, { w: LOCK.w, h: LOCK.h, parts: [LOCK.parts[2]] } as BrandElement);
c.restore();

// a frieze of dots along the bottom
c.save();
c.translate(0, 900);
tileX(c, SPOT, 96, 24, W);
c.restore();

(window as any).__done = true;
