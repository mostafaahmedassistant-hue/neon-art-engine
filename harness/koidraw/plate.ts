// KOIDRAW plate: the driver the Rust kit_koidraw.rs reproduces mark for mark. 720x1280, t=0.5.
// Three flats laid by a chisel marker at p = 1.0, 0.6, 0.25 (with the marker tip where it stands),
// three lines growing along their centrelines, and the cue clock as a strip of frames.
import { streaks, streakClip, streakTip, sequence, cueClock } from "../../src/canvas-core/koiDrawKit";

export const W = 720, H = 1280;
export const draw = (ctx: CanvasRenderingContext2D) => {
  ctx.fillStyle = "#f6f2e9"; ctx.fillRect(0, 0, W, H);
  const shapes: [number, number][][] = [
    [[60, 120], [300, 90], [330, 300], [80, 330]],
    [[390, 120], [640, 150], [610, 340], [380, 310]],
    [[60, 420], [330, 450], [300, 640], [90, 610]],
  ];
  const ps = [1.0, 0.6, 0.25];
  shapes.forEach((pts, i) => {
    const p = ps[i], st = streaks([pts], 26, 0.55, 7, 260);
    ctx.save(); streakClip(ctx as any, st, p);
    ctx.fillStyle = "rgba(216,86,74,0.9)";
    ctx.beginPath(); pts.forEach(([x, y], k) => (k ? ctx.lineTo(x, y) : ctx.moveTo(x, y))); ctx.closePath(); ctx.fill();
    ctx.restore();
    ctx.strokeStyle = "rgba(140,59,52,0.55)"; ctx.lineWidth = 1.2;
    ctx.beginPath(); pts.forEach(([x, y], k) => (k ? ctx.lineTo(x, y) : ctx.moveTo(x, y))); ctx.closePath(); ctx.stroke();
    if (p < 1) {
      const tip = streakTip(st, p);
      ctx.fillStyle = "rgba(43,43,43,0.9)";
      ctx.beginPath(); ctx.arc(tip[0], tip[1], 5, 0, Math.PI * 2); ctx.fill();
    }
  });
  [1.0, 0.6, 0.25].forEach((q, i) => {
    const centre: [number, number][] = [[80, 760 + i * 90], [320, 720 + i * 90], [560, 790 + i * 90], [660, 730 + i * 90]];
    // cut() from the kit, inlined here because it is the same rule
    const cum = [0];
    for (let k = 1; k < centre.length; k++) cum.push(cum[k - 1] + Math.hypot(centre[k][0] - centre[k - 1][0], centre[k][1] - centre[k - 1][1]));
    const want = cum[cum.length - 1] * q, out: [number, number][] = [centre[0]];
    for (let k = 1; k < centre.length; k++) {
      if (cum[k] <= want) { out.push(centre[k]); continue; }
      const f = (want - cum[k - 1]) / (cum[k] - cum[k - 1] || 1);
      out.push([centre[k - 1][0] + (centre[k][0] - centre[k - 1][0]) * f, centre[k - 1][1] + (centre[k][1] - centre[k - 1][1]) * f]);
      break;
    }
    ctx.strokeStyle = "rgba(31,42,51,0.92)"; ctx.lineWidth = 9; ctx.lineCap = "round";
    ctx.beginPath(); out.forEach(([x, y], k) => (k ? ctx.lineTo(x, y) : ctx.moveTo(x, y))); ctx.stroke();
  });
  const plan = sequence(4, [["body", "flat", 40], 6, ["hi", "flat", 24], 4, ["line", "ink", 30]]);
  for (let i = 0; i < 12; i++) {
    const f = 4 + (plan.end - 4) * i / 11, q = cueClock(plan.cues, f)("body", "flat"), x = 60 + i * 50;
    ctx.fillStyle = "#cfd3d6"; ctx.fillRect(x, 1160, 34, 20);
    if (q > 0) { ctx.fillStyle = "rgba(61,111,142,0.95)"; ctx.fillRect(x, 1160, 34 * q, 20); }
  }
};
