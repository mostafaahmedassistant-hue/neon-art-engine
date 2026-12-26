#!/bin/sh
# make-film.sh <film> <out.mp4>  : render, sound, encode. Run from the engine folder after `cargo build --release`.
set -e
[ $# -eq 2 ] || { echo "usage: $0 <film> <out.mp4>"; exit 1; }
BIN=${BIN:-${CARGO_TARGET_DIR:-target}/release/cute3d-render}
TMP=$(mktemp -d); trap 'rm -rf "$TMP"' EXIT
FPS=$(awk '$1=="fps"{print $2; exit}' "$1"); FPS=${FPS:-24}
"$BIN" "$TMP/v.png" --script "$1" --frames 100000 > "$TMP/log" 2>&1 || { tail -20 "$TMP/log"; exit 1; }
python3 "$(dirname "$0")/issen_sound.py" "$1" "$TMP/s.wav"
ffmpeg -v error -y -framerate "$FPS" -i "$TMP/v_%04d.png" -i "$TMP/s.wav" -c:v libx264 -crf 18 -pix_fmt yuv420p -c:a aac "$2"
echo "wrote $2"
