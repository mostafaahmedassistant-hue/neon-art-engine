#!/bin/sh
# Re-render this style's 0.18.0 reference from the engine's own modules.
#   ./build.sh /path/to/engine-0.18.0-src
# The plate is bundled with the engine's esbuild and shot in headless Chrome at 720x1280, device scale 1,
# which is the size the Rust plate renders at.
set -e
SRC=${1:?usage: build.sh <engine source dir>}
HERE=$(cd "$(dirname "$0")" && pwd)
cd "$SRC"
./node_modules/.bin/esbuild "$HERE/plate.ts" --bundle --format=iife --outfile="$HERE/plate.bundle.js"
cd "$HERE"
google-chrome --headless=new --disable-gpu --no-sandbox --hide-scrollbars \
  --window-size=720,1280 --force-device-scale-factor=1 \
  --screenshot=engine-reference.png "file://$HERE/index.html?style=videoFeedback"
