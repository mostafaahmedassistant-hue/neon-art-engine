#!/usr/bin/env bash
# style-film.sh - render a film with a style that exists only as a data file.
#
# No TypeScript, no node, no esbuild: the film is drawn by the shipped renderer, then the style's own
# data file is run over every frame by the same style engine the plate proof uses, and the frames are
# encoded. That is the whole authoring loop for a new look.
#
# Usage:
#   bash tools/style-film.sh styles/gouache.style.json films/feelscold.board.film /tmp/film [frames]
#
# Env: BIN_RENDER (default target/release/cute3d-render), BIN_PLATE (default target/release/style_plate)

set -u
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
TREE="$(cd "$HERE/.." && pwd)"
cd "$TREE" || exit 1

STYLE="${1:?usage: style-film.sh <style.json> <film> <outdir> [frames]}"
FILM="${2:?}"
OUT="${3:?}"
FRAMES="${4:-90}"

BIN_RENDER="${BIN_RENDER:-$(ls -t target/release/cute3d-render target/*/release/cute3d-render 2>/dev/null | head -1)}"
BIN_PLATE="${BIN_PLATE:-$(ls -t target/release/style_plate target/*/release/style_plate 2>/dev/null | head -1)}"
[ -x "$BIN_RENDER" ] || { echo "no cute3d-render binary (set BIN_RENDER=)"; exit 1; }
[ -x "$BIN_PLATE" ]  || { echo "no style_plate binary (set BIN_PLATE=)";  exit 1; }

export CUTE3D_FONTS="${CUTE3D_FONTS:-$TREE/assets/fonts}"
mkdir -p "$OUT/raw" "$OUT/styled"
rm -f "$OUT/raw"/*.png "$OUT/styled"/*.png

echo "== 1. drawing $FRAMES frames of $FILM"
"$BIN_RENDER" "$OUT/raw/f.png" --frames "$FRAMES" --script "$FILM" 2>&1 | grep -E '^(BOARD|FILM|frames)' | head -3

echo "== 2. running $STYLE over every frame"
n=0
for f in "$OUT/raw"/f_*.png; do
  b=$(basename "$f")
  "$BIN_PLATE" --style-file "$STYLE" --lens "$f" --out "$OUT/styled/$b" > /dev/null 2>&1 || { echo "lens failed on $b"; exit 1; }
  n=$((n+1))
done
echo "   $n frames styled"

echo "== 3. encoding"
if command -v ffmpeg > /dev/null 2>&1; then
  ffmpeg -y -loglevel error -framerate 30 -i "$OUT/styled/f_%04d.png" \
    -c:v libx264 -pix_fmt yuv420p -crf 18 "$OUT/film.mp4" && echo "   $OUT/film.mp4"
else
  echo "   ffmpeg not found; frames are in $OUT/styled"
fi
# a contact sheet, so the look can be judged in one glance
if command -v ffmpeg > /dev/null 2>&1; then
  ffmpeg -y -loglevel error -framerate 30 -i "$OUT/styled/f_%04d.png" \
    -vf "select='not(mod(n\,15))',scale=270:480,tile=6x1" -frames:v 1 "$OUT/contact.png" && echo "   $OUT/contact.png"
fi
