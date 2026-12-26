# Textures scene: reproducible engine reference frame

The port's `src/textures.rs` builds its textures scene inside `Textures::load` and had no
engine-side scene to measure against. This folder is that scene: `scene.js` builds the same
geometry with the engine's own helpers (`blockyStage`, `extras.js` `texturedMat`, `blocky.js`
`sign`), and `engine.png` is the frame the engine's own capture path took of it.

Geometry (from textures.rs, built with engine helpers):
- wood floor: `PlaneGeometry(30,30)`, rotated flat, `texturedMat('wood', 4)`, receives shadow
- stone wall: `PlaneGeometry(2.6,2.6)` at (0,1.3,0), tipped -0.35 rad, `texturedMat('stone', 1)`, casts
- sign: `sign('WELCOME HOME', 2.4, 0.8)` at (0,2.75,0.35), unlit
- camera: pos (0,2.2,6.4), look (0,1.4,0), fov 40 (the port's `textures::scene()` camera)

Result: **2.754 mean abs /255** over the full 720x1280 frame.

| region | rows | mean abs /255 |
| --- | --- | --- |
| sky | 0-133 | 0.249 |
| sign | 134-375 | 2.271 (cream field alone 0.178; the rest is glyph AA) |
| stone | 376-985 | 2.399 |
| floor | 986-1279 minus pill/tag | 5.473 |
| pill | y1198-1225, x20-699 | 1.229 |
| tag | y1226-1279, x520-719 | 4.259 |

## Reproduce

Serve root is `/workspace/texparity` (the parent of `cute3d-engine/`, which the import maps need).

    # 1. engine frame, the engine's own capture path (CDP Page.captureScreenshot)
    cd /workspace/texparity/cute3d-engine
    SCENE_DIR=/workspace/texparity/textures-parity CHROME=/usr/bin/google-chrome \
      node capture.mjs 0.05 24 /workspace/texparity/textures-parity/frames 0

    # 2. port frame (build: cargo build --release in port/cute3d-render)
    CUTE3D_BLOCKY=1 CUTE3D_TEX=1 CUTE3D_ASSETS=/workspace/texparity/cute3d-engine/assets \
      /tmp/cr/release/cute3d-render /workspace/texparity/textures-parity/port.png

    # 3. measure
    python3 /workspace/texparity/textures-parity/measure.py \
      /workspace/texparity/textures-parity/engine.png \
      /workspace/texparity/textures-parity/port.png

`CUTE3D_BLOCKY=1` is load-bearing: `textures::scene()` picks the scene, but the blocky flag is what
selects the blocky light rig and Neutral tone mapping in `main.rs`, which is what `blockyStage()`
installs in the engine. `CUTE3D_ASSETS` must point at the engine's assets or the maps fall back to
white.

Both frames are byte-identical across reruns (engine md5 b2a76078..., port md5 c5965921...).
