// MOTION PLATE. The 0.18.0 motion kit, which is pure arithmetic, drawn as its own graph: the three
// arrive curves and a cubic-bezier token across the top (each on its own tinted panel), the
// chatScroll column down the left (each step's scroll over an 18-24 frame ease-out), arcMove
// entrances across the middle (a lift that peaks mid-move), and alternate()/entryFrom() choosing a
// different side for each of eight blocks.
// This file IS the plate definition; the Rust kit_motion.rs draws the same calls in the same order.
import { alternate, entryFrom, chatScroll, temperament, cubicBezier, typeExit, arcMove, landSquash, motionTokens } from "../../src/canvas-core/motionKit";

const W = 1080, H = 1080;
const c = (document.getElementById("c") as HTMLCanvasElement).getContext("2d")!;
c.setTransform(1, 0, 0, 1, 0, 0);
c.fillStyle = "#e8e2d4"; c.fillRect(0, 0, W, H);
c.lineCap = "round"; c.lineJoin = "round";

const poly = (pts: [number, number][], col: string, w: number) => { c.strokeStyle = col; c.lineWidth = w; c.beginPath(); pts.forEach(([x, y], i) => (i ? c.lineTo(x, y) : c.moveTo(x, y))); c.stroke(); };

const calm = temperament("calm"), lively = temperament("lively"), snappy = temperament("snappy");
const bez = cubicBezier(0.4, 0, 0.2, 1);

// one tinted panel per curve, so the graph inks the frame it is measured on
const curve = (f: (u: number) => number, x0: number, y0: number, w: number, h: number, col: string, tint: string) => {
  c.fillStyle = tint; c.fillRect(x0 - 18, y0 - 18, w + 36, h + 36);
  poly(Array.from({ length: 61 }, (_, i) => [x0 + (i / 60) * w, y0 + h - f(i / 60) * h] as [number, number]), col, 6);
};
curve((u) => calm.arrive(u), 50, 70, 140, 130, "#c0392b", "#f6e3d8");
curve((u) => lively.arrive(u), 220, 70, 140, 130, "#e0a13a", "#f1ead8");
curve((u) => snappy.arrive(u), 390, 70, 140, 130, "#2f6f6a", "#dde8e2");
curve((u) => bez(u), 560, 70, 140, 130, "#20262e", "#e2ded2");
curve((u) => Math.min(1, u * 1.6), 730, 70, 140, 130, "#6f665a", "#e8e2d4");
curve((u) => u * u, 900, 70, 130, 130, "#a9471a", "#f6e3d8");

// chatScroll: the column scrolls in steps, each on an ease-out over 20 frames
const steps = [{ f: 0, by: 60 }, { f: 24, by: 60 }, { f: 48, by: 60 }, { f: 72, by: 60 }];
c.fillStyle = "#d9d2c2"; c.fillRect(30, 300, 130, 480);
for (let f = 0; f <= 96; f += 4) {
  const y = chatScroll(f, steps, { frames: 20 });
  c.fillStyle = "#20262e";
  c.fillRect(40, 320 + y, 110, 16);
}

// arcMove entrances: a lift that peaks mid-move, one dot landing each
for (let i = 0; i < 6; i++) {
  const from = [200, 700 + i * 40] as [number, number];
  const to = [900, 640 + i * 40] as [number, number];
  poly(Array.from({ length: 41 }, (_, k) => arcMove(from, to, k / 40, 70 + i * 18)), i % 2 ? "#2f6f6a" : "#c0392b", 3);
  const p = arcMove(from, to, 1, 70 + i * 18);
  c.fillStyle = "#e0a13a"; c.beginPath(); c.arc(p[0], p[1], 8, 0, Math.PI * 2); c.fill();
}

// entry sides and type exits
const sides = ["left", "right", "below", "above"];
for (let i = 0; i < 8; i++) {
  const s = entryFrom(i, sides as never);
  const x = 120 + i * 110, y = 980;
  const dx = s === "left" ? -22 : s === "right" ? 22 : 0;
  const dy = s === "below" ? 22 : s === "above" ? -22 : 0;
  c.fillStyle = alternate(i, ["#c0392b", "#2f6f6a", "#e0a13a"]);
  c.fillRect(x + dx - 18, y + dy - 18, 36, 36);
}
for (let i = 0; i < 5; i++) {
  const q = (i + 1) / 6;
  c.fillStyle = "#20262e";
  c.fillRect(80, 400 + i * 26 + typeExit(q) * 18, 40, 10);
}
const tk = motionTokens({ turn: { ease: [0.4, 0, 0.2, 1], ms: 480, distance: 12 } }, 30).turn;
poly(Array.from({ length: 31 }, (_, i) => [560 + i * 8, 420 + 60 - tk.ease(i / 30) * 60] as [number, number]), "#6f665a", 3);
const sq = landSquash(9, 12, { amount: 0.3, frames: 6 });
c.save(); c.translate(950, 430); c.scale(sq[0], sq[1]); c.fillStyle = "#c0392b"; c.beginPath(); c.arc(0, 0, 24, 0, Math.PI * 2); c.fill(); c.restore();

(window as any).__done = true;
