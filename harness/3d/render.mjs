// Render the 3d plate with the ENGINE'S OWN 0.18.0 modules, in headless Chrome (SwiftShader WebGL).
//   node harness/3d/render.mjs out-dir [--sizes 720x1280,1080x1920] [--t 0.5] [--moves orbit,...]
import { build } from "esbuild";
import { mkdirSync, writeFileSync, readFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { chromium } from "playwright-core";

const args = process.argv.slice(2);
const outDir = resolve(args[0] ?? "out/3d");
const val = (k, d) => { const i = args.indexOf(`--${k}`); return i >= 0 ? args[i + 1] : d; };
const sizes = String(val("sizes", "720x1280")).split(",").map((s) => s.split("x").map(Number));
const ts = String(val("t", "0.5")).split(",").map(Number);
const moves = String(val("moves", "orbit")).split(",");
mkdirSync(outDir, { recursive: true });

const bundle = resolve(outDir, "plate.bundle.js");
await build({ entryPoints: [resolve("harness/3d/entry.ts")], bundle: true, format: "iife", outfile: bundle, logLevel: "warning" });
const html = resolve(outDir, "plate.html");
writeFileSync(html, `<!doctype html><meta charset="utf-8"><style>html,body{margin:0;background:#000}</style><script>${readFileSync(bundle, "utf8")}</script>`);

const browser = await chromium.launch({
  executablePath: process.env.CHROME || "/usr/bin/google-chrome",
  args: ["--use-angle=swiftshader", "--use-gl=angle", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist", "--disable-background-timer-throttling"],
});
const page = await browser.newPage({ viewport: { width: 1200, height: 2000 }, deviceScaleFactor: 1 });
const errs = [];
page.on("pageerror", (e) => errs.push(e.message));
page.on("console", (m) => { if (m.type() === "error") errs.push(m.text()); });
await page.goto(pathToFileURL(html).href);
const n = await page.evaluate(() => window.KIT3D.ready());
if (errs.length) { console.error("page errors:", errs.join(" | ")); process.exit(1); }
for (const [W, H] of sizes) {
  for (const mv of moves) {
    for (const t of ts) {
      const url = await page.evaluate(([W, H, t, mv]) => window.KIT3D.png(W, H, t, mv), [W, H, t, mv]);
      const name = `3d-${W}x${H}-${mv}-t${String(t).replace(".", "_")}.png`;
      writeFileSync(join(outDir, name), Buffer.from(url.split(",")[1], "base64"));
      console.log("wrote", join(outDir, name));
    }
  }
}
console.log("frames", n);
await browser.close();
