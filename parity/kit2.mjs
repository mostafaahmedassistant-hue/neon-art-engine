import { loadTrack, writeWav } from "/workspace/mix-port/js/tools/track.mjs";
const T = await loadTrack();
const spec = process.argv[2], seed = Number(process.argv[4] ?? 1);
const [kind, variant] = spec.split(":");
const s = T.renderSfx(kind, { variant, seed }, 48000);
writeWav(process.argv[3], s.L, s.R);
