// Build one kit's reference still with the ENGINE'S OWN 0.18.0 TypeScript and headless Chrome.
//
//   node harness/build-reference.mjs <kit> <path to the 0.18.0 src/canvas-core> [chrome]
//
// The plate source lives at harness/<kit>/plate.ts and imports the engine's own modules, so the
// files it needs are copied next to it into .tmp/ref/<kit>/ and bundled there. The screenshot is
// written to harness/<kit>/engine-reference.png at 720 x 1280, 1:1, which is the size the Rust
// plate is called at. esbuild is expected on PATH or in $ESBUILD_BIN.
import { cpSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { join, resolve } from "node:path";

const [kit, engineDir, chromeArg] = process.argv.slice(2);
if (!kit || !engineDir) {
  console.error("usage: node harness/build-reference.mjs <kit> <engine canvas-core dir> [chrome]");
  process.exit(2);
}

// the engine files each plate imports (all of them live in src/canvas-core)
const KIT_FILES = {
  charcoal: ["charcoalErasureKit.ts"],
  colouredpencil: ["colouredPencilKit.ts"],
  scratchboard: ["scratchboardKit.ts"],
  woodcut: ["woodcutKit.ts"],
  stipple: ["stippleKit.ts"],
  sumieE: ["sumiEKit.ts"],
  dreamglaze: ["dreamGlazeKit.ts", "paintedOilKit.ts"],
};
const files = ["core.ts", "gallery.ts", ...(KIT_FILES[kit] ?? [])];

const tmp = resolve(`.tmp/ref/${kit}`);
rmSync(tmp, { recursive: true, force: true });
mkdirSync(tmp, { recursive: true });
cpSync(`harness/${kit}/plate.ts`, join(tmp, "plate.ts"));
for (const f of files) cpSync(join(engineDir, f), join(tmp, f), { recursive: true });

const esbuild = process.env.ESBUILD_BIN ?? "esbuild";
execFileSync(esbuild, [join(tmp, "plate.ts"), "--bundle", "--format=iife", `--outfile=${join(tmp, "bundle.js")}`, "--log-level=warning"], { stdio: "inherit" });

writeFileSync(join(tmp, "index.html"),
  `<!doctype html><meta charset="utf-8"><style>html,body{margin:0;padding:0;background:#fff;overflow:hidden}canvas{display:block}</style><body><script src="bundle.js"></script></body>`);

const out = resolve(`harness/${kit}/engine-reference.png`);
const chrome = chromeArg ?? "google-chrome";
execFileSync(chrome, [
  "--headless=new", "--disable-gpu", "--hide-scrollbars", "--no-sandbox",
  "--force-device-scale-factor=1", "--window-size=720,1280",
  "--virtual-time-budget=30000", `--screenshot=${out}`, `file://${join(tmp, "index.html")}`,
], { stdio: "inherit" });
console.log(`reference: ${out}`);
