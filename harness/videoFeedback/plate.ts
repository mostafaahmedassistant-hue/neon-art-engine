// harness/flatVector/plate.ts - the style-proof plate.
// The base drawing is deliberately style-free: one gradient panel (to prove the tonal ramp quantises),
// three flat shapes, thin and thick strokes (to prove the edge rules), a hatch block (fine line work),
// a radial glow (a second, non-monotone gradient) and a dot row. No text: the engine's fonts and the
// port's baked faces are different fonts, so text would measure the font, not the style.
// Both sides draw this same scene with the same coordinates, then run the style's five stages over it.
import { STYLES, applyStyle } from "../../src/canvas-core/episode-style";

const W = 720, H = 1280;

export function drawBase(ctx: CanvasRenderingContext2D) {
  // a linear gradient in five evenly spaced stops, so a Rust Paint::linear with the same five stops
  // interpolates the same way
  const g = ctx.createLinearGradient(48, 150, 672, 470);
  g.addColorStop(0.00, "rgb(16,24,32)");
  g.addColorStop(0.25, "rgb(64,72,80)");
  g.addColorStop(0.50, "rgb(128,136,144)");
  g.addColorStop(0.75, "rgb(192,200,208)");
  g.addColorStop(1.00, "rgb(244,241,234)");
  ctx.fillStyle = g;
  ctx.beginPath(); ctx.roundRect(48, 150, 624, 320, 28); ctx.fill();

  ctx.fillStyle = "rgb(217,212,199)";
  ctx.beginPath(); ctx.arc(250, 640, 110, 0, Math.PI * 2); ctx.fill();

  ctx.fillStyle = "rgb(47,59,74)";
  ctx.beginPath(); ctx.roundRect(96, 760, 204, 140, 18); ctx.fill();

  ctx.fillStyle = "rgb(184,198,210)";
  ctx.beginPath(); ctx.moveTo(430, 900); ctx.lineTo(560, 760); ctx.lineTo(660, 900); ctx.closePath(); ctx.fill();

  // strokes of three weights: the edge rules read their width from the style, not from these
  ctx.strokeStyle = "rgb(16,24,32)";
  ctx.lineWidth = 1.5; ctx.beginPath(); ctx.moveTo(96, 960); ctx.lineTo(624, 960); ctx.stroke();
  ctx.lineWidth = 3;   ctx.beginPath(); ctx.moveTo(96, 1000); ctx.lineTo(624, 1000); ctx.stroke();
  ctx.lineWidth = 5;   ctx.beginPath(); ctx.moveTo(96, 1050); ctx.lineTo(624, 1050); ctx.stroke();

  // a hatch block: twelve hairlines at 45 degrees inside a box
  ctx.save();
  ctx.beginPath(); ctx.rect(96, 1090, 240, 120); ctx.clip();
  ctx.lineWidth = 1; ctx.strokeStyle = "rgb(32,40,48)";
  for (let i = -6; i < 20; i++) {
    ctx.beginPath(); ctx.moveTo(96 + i * 18, 1210); ctx.lineTo(96 + i * 18 + 120, 1090); ctx.stroke();
  }
  ctx.restore();

  // a radial glow, five even stops again
  const r = ctx.createRadialGradient(540, 640, 0, 540, 640, 130);
  r.addColorStop(0.00, "rgba(255,252,240,0.95)");
  r.addColorStop(0.50, "rgba(255,252,240,0.45)");
  r.addColorStop(1.00, "rgba(255,252,240,0)");
  ctx.fillStyle = r;
  ctx.beginPath(); ctx.arc(540, 640, 130, 0, Math.PI * 2); ctx.fill();

  // a dot row: six small filled circles, the cheapest thing an edge rule either finds or misses
  ctx.fillStyle = "rgb(20,26,34)";
  for (let i = 0; i < 6; i++) { ctx.beginPath(); ctx.arc(400 + i * 40, 1150, 9, 0, Math.PI * 2); ctx.fill(); }
}

export function drawStyled(id: string) {
  const style = STYLES[id as keyof typeof STYLES];
  if (!style) throw new Error(`no style ${id}`);
  const cv = document.createElement("canvas");
  cv.width = W; cv.height = H;
  document.body.appendChild(cv);
  const ctx = cv.getContext("2d")!;
  // the style's ground first, then the kit's drawing unchanged, then the lens
  ctx.fillStyle = style.bg;
  ctx.fillRect(0, 0, W, H);
  drawBase(ctx);
  // videoFeedback is the one pass that draws EARLIER FRAMES of this same film, so this plate hands it a
  // drawInner: the base drawing at any size, scaled from 720x1280. The base has no motion, so every
  // earlier frame is the same drawing - which is what the port does too. Without this the engine's own
  // reference omits the five returns entirely and the two pictures are not the same job.
  const drawInner = (cc: CanvasRenderingContext2D, _frame: number, sw: number, sh: number) => {
    cc.save(); cc.scale(sw / W, sh / H); drawBase(cc); cc.restore();
  };
  applyStyle(ctx, style, 0, { detail: 1, drawInner });
  return cv;
}

const id = new URLSearchParams(location.search).get("style") ?? "flatVector";
(document as any).__plate = drawStyled(id);
