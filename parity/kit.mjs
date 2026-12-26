import { loadTrack, writeWav } from "/workspace/mix-port/js/tools/track.mjs";
const T = await loadTrack();
const spec = process.argv[2] || "pop:cork";
const [kind, variant] = spec.split(":");
const s = T.renderSfx(kind, { variant, seed: 1 }, 48000);
writeWav(process.argv[3] || "/tmp/js-kit.wav", s.L, s.R);
console.log("JS", spec, s.L.length, "frames, hit", s.hit, "window", s.window, "lufs", s.lufs.toFixed(2));
