import { STYLES, STYLE_IDS } from "./src/canvas-core/episode-style";
const out: any = {};
for (const id of STYLE_IDS) { const s: any = (STYLES as any)[id]; const c: any = {}; for (const k of Object.keys(s)) if (typeof s[k] !== "function") c[k] = s[k]; out[id] = c; }
console.log(JSON.stringify(out));
