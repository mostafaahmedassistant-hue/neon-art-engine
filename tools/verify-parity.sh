#!/bin/bash
# Side-by-side parity for `verify`: the JavaScript original (the engine's tools/verify-export.mjs,
# driven through its html-player adapter) and the Rust port, on the SAME files.
#
# Needs the engine source tree (node tools/verify-export.mjs, npm install done, and a playwright
# chromium build), because the JS reads a film's numbers from a rendered page. The Rust side needs
# nothing but this binary and ffmpeg.
#
#   ENG=/path/to/engine  BIN=/path/to/cute3d-render  bash tools/verify-parity.sh
#
# The fixture is cheetahDusk: 1080x1080, 30 fps, 360 frames, with a score. The master mix is taken
# from the page exactly as verify-export.mjs takes it, so both tools compare the delivered audio
# against the same mix. The MP4 is a flat frame at 720x720 (--scale 0.6666667) carrying that mix:
# what is being compared is the CHECK, not the picture.
set -u
ENG="${ENG:?set ENG to the engine source tree}"
BIN="${BIN:?set BIN to the cute3d-render binary}"
W=${W:-/tmp/verify-parity}
FILM=${FILM:-cheetahDusk}
SCALE=${SCALE:-0.6666667}
mkdir -p "$W" && cd "$W" || exit 1

[ -f master.wav ] || ( cd "$ENG" && node tools/audio-dump.mjs "$FILM" "$W/master.wav" ) || exit 1
[ -f $FILM.mp4 ] || ffmpeg -v error -f lavfi -i "color=c=0x1a1a1a:s=720x720:r=30:d=12" -i master.wav \
  -c:v libx264 -pix_fmt yuv420p -frames:v 360 -c:a aac -b:a 192k -t 12 -y $FILM.mp4 || exit 1
[ -f trunc.mp4 ] || ffmpeg -v error -i $FILM.mp4 -frames:v 300 -c:v libx264 -pix_fmt yuv420p -c:a aac -t 10 -y trunc.mp4 || exit 1
printf 'title: Cheetah, dusk\nfps 30\nsize 1080 1080\nshot 0 360\naudio %s/master.wav\n' "$W" > $FILM.film

same=0; differ=0
run() { # name file extra-flags...
  local name="$1" file="$2"; shift 2
  ( cd "$ENG" && node tools/verify-export.mjs "$FILM" --file "$file" --scale "$SCALE" "$@" ) > $W/js-$name.txt 2>&1; local je=$?
  "$BIN" verify $W/$FILM.film --file "$file" --scale "$SCALE" "$@" > $W/rs-$name.txt 2>&1; local re=$?
  # the page logs the score's modelled voices on stdout before any check runs; it is the page
  # talking, not the tool, so it is the one line dropped before the comparison.
  if [ $je -eq $re ] && diff <(grep -v '^voices ' $W/js-$name.txt) $W/rs-$name.txt > $W/d-$name.txt; then
    echo "== $name  js exit $je  rs exit $re   identical ($(wc -l < $W/rs-$name.txt) lines)"; same=$((same+1))
  else
    echo "== $name  js exit $je  rs exit $re   DIFFERS"; head -12 $W/d-$name.txt; differ=$((differ+1))
  fi
}
run good  "$W/$FILM.mp4"
run trunc "$W/trunc.mp4"
run loop  "$W/$FILM.mp4" --loop --first-frame '#1d191d'
echo
echo "identical: $same   differing: $differ"
