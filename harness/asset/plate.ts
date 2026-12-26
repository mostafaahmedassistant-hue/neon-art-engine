// ASSET PLATE. The 0.18.0 asset kit on one subject: the same four materials moved onto a light page
// and a dark one by pagePalette, five-step ramps plus seam and ink, and a brand colour put in twice -
// once solid (the whole part takes the colour) and once lines (the faces keep their greys and only
// strokes and dots change). The colours ARE the picture: any rounding difference in the OKLab
// conversion shows up as a swatch that is the wrong colour.
// This file IS the plate definition; the Rust kit_asset.rs draws the same calls in the same order.
import { pagePalette, type Material } from "../../src/canvas-core/assetKit";

const W = 1080, H = 1080;
const c = (document.getElementById("c") as HTMLCanvasElement).getContext("2d")!;
c.setTransform(1, 0, 0, 1, 0, 0);

const mat = (name: string, ramp: string[], seam: string, ink: string, accent = false): Material =>
  ({ name, ramp, seam, ink, accent } as unknown as Material);

const MATERIALS = [
  mat("brass", ["#8a6a24", "#a8842c", "#c69f3c", "#dcbb60", "#f0d99a"], "#6b5018", "#3a2c10", true),
  mat("walnut", ["#4a2f1c", "#5d3c24", "#734c2e", "#8a5f3b", "#a2764c"], "#38230f", "#20140a"),
  mat("ebony", ["#1b1a19", "#2a2826", "#3a3733", "#4b4742", "#5d5852"], "#141312", "#0a0a09"),
  mat("chalk", ["#d8d2c4", "#e4dfd2", "#eeeae0", "#f6f3ec", "#fdfcf8"], "#bdb6a6", "#8c8676"),
];

const swatch = (x: number, y: number, w: number, h: number, col: string) => { c.fillStyle = col; c.fillRect(x, y, w, h); };

const band = (y0: number, paper: string, label: string) => {
  const pal = pagePalette({ paper, kitPaper: "#f3f0e8", tint: 0.5, accent: { hex: "#c0392b", mode: label === "lines" ? "lines" : "solid" } });
  swatch(0, y0, W, H - y0, paper);
  MATERIALS.forEach((m, r) => {
    const p = pal(m) as Material;
    const yy = y0 + 40 + r * 100;
    p.ramp.forEach((col, i) => swatch(40 + i * 92, yy, 88, 84, col));
    swatch(40 + 5 * 92 + 12, yy, 60, 84, p.seam);   // the seam between two parts
    swatch(40 + 5 * 92 + 84, yy, 60, 84, p.ink);    // the line a part is edged with
    if (p.pigment) swatch(40 + 5 * 92 + 156, yy, 60, 84, p.pigment);
  });
};

band(0, "#f7f4ec", "solid");
band(540, "#171a20", "lines");

// the placement guides: where a hero sits on a page, and the box the art may not leave
c.strokeStyle = "rgba(0,0,0,0)"; c.lineWidth = 0;
(window as any).__done = true;
