#!/bin/bash
# THE WHOLE PARITY SET, on one binary: every ported tool against the JavaScript/Python original it
# replaced, on the same input. Run it after a merge and again after a build from the archive.
#
#   ENG=/path/to/engine BIN=/path/to/cute3d-render bash tools/parity-all.sh
set -u
HERE="$(cd "$(dirname "$0")" && pwd)"
TREE="$(cd "$HERE/.." && pwd)"
ENG="${ENG:?set ENG to the engine source tree}"
BIN="${BIN:?set BIN to the cute3d-render binary}"
W=${W:-/tmp/parity-all}
rm -rf "$W"; mkdir -p "$W"
fail=0
SCALE_SIDE=0.6666667
say() { printf '%-14s %s\n' "$1" "$2"; }
ok() { say "$1" "PASS  $2"; }
bad() { say "$1" "FAIL  $2"; fail=1; }

python3 "$HERE/filmcheck-parity-fixture.py" /tmp/fcpass pass >/dev/null || bad filmcheck "fixture"
out=$(RS="$BIN filmcheck" bash "$HERE/filmcheck-parity.sh" 2>&1)
n=$(grep -c 'stdout identical' <<<"$out")
if [ "$n" = 5 ] && ! grep -q 'DIFFERS' <<<"$out"; then ok filmcheck "5/5 flag sets, stdout and report identical"; else bad filmcheck "$(grep -E 'DIFFERS|==' <<<"$out" | head -6)"; fi

out=$(ENG="$ENG" BIN="$BIN" W="$W/verify" bash "$HERE/verify-parity.sh" 2>&1)
n=$(grep -c '   identical (' <<<"$out")
if [ "$n" = 3 ] && ! grep -q 'DIFFERS' <<<"$out"; then ok verify "3/3 identical (good, truncation, loop)"; else bad verify "$(grep -E 'DIFFERS|==' <<<"$out" | head -6)"; fi
V="$W/verify"
# a sidecar written by the JavaScript's own record expression, beside the fixture file it describes
if [ -f "$V/cheetahDusk.mp4" ]; then
  printf '{"title":"Cheetah, dusk","W":1080,"H":1080,"fps":30,"durationFrames":360}\n' > "$W/meta360.json"
  ( cd "$ENG" && node tools/sidecar-record.mjs "$V/cheetahDusk.mp4" cheetahDusk 0 360 "$SCALE_SIDE" null "$W/meta360.json" > "$V/cheetahDusk.mp4.film.json" )
  cp "$V/cheetahDusk.mp4" "$W/t.mp4"; cp "$V/cheetahDusk.mp4.film.json" "$W/t.mp4.film.json"
  "$BIN" verify "$V/cheetahDusk.film" --file "$W/t.mp4" --scale 0.6666667 >"$W/sc-ok.txt" 2>&1
  a=$?; printf 'x' >> "$W/t.mp4"
  "$BIN" verify "$V/cheetahDusk.film" --file "$W/t.mp4" --scale 0.6666667 >"$W/sc-stale.txt" 2>&1
  b=$?; grep -q STALE "$W/sc-stale.txt" && c=1 || c=0
  if [ "$a" = 0 ] && [ "$b" = 1 ] && [ "$c" = 1 ]; then ok "verify-sidecar" "clean passes, tampered fails as STALE"; else bad "verify-sidecar" "clean $a, tampered $b, STALE word $c"; fi
else bad "verify-sidecar" "no fixture"; fi

out=$(ENG="$ENG" BIN="$BIN" bash "$HERE/ledger-parity.sh" 2>&1)
tail1=$(grep -E '^identical:' <<<"$out")
if grep -q '^identical: 18   differing: 1' <<<"$out" && grep -q 'Unexpected end of JSON input' <<<"$out"; then
  ok ledger "19 cases: 18 identical, the 19th the known parser-text case"
else bad ledger "$tail1"; fi
out=$(cd "$ENG" && node tools/ledger-fuzz.mjs "$BIN" 150 2>&1)
if grep -q '0 differing' <<<"$out"; then ok "ledger-fuzz" "$(tail -1 <<<"$out")"; else bad "ledger-fuzz" "$(tail -3 <<<"$out")"; fi

fails=""
for f in launchExample launchExampleClean launchExampleCleanChat launchExampleBrand launchExample-9x16; do
  ( cd "$ENG" && node tools/caps-dump.mjs "$f" "$W/caps-$f.json" >/dev/null 2>&1 ) || { fails="$f(dump) $fails"; continue; }
  ( cd "$ENG" && node tools/captions.mjs "$f" --out "$W/js-$f" >"$W/js-$f.log" 2>&1 ); je=$?
  "$BIN" captions "$f" --captions "$W/caps-$f.json" --out "$W/rs-$f" >"$W/rs-$f.log" 2>&1; re=$?
  cmp -s "$W/js-$f.srt" "$W/rs-$f.srt" && cmp -s "$W/js-$f.vtt" "$W/rs-$f.vtt" && [ "$je" = "$re" ] || fails="$f $fails"
done
[ -z "$fails" ] && ok captions "5/5 films, .srt and .vtt identical" || bad captions "differ: $fails"

fails=""
for f in launchExample launchExampleClean launchExampleBrand launchExampleCleanChat; do
  ( cd "$ENG" && node tools/cues-dump.mjs "$f" "$W/cue-$f.json" >/dev/null 2>&1 ) || { fails="$f(dump) $fails"; continue; }
  ( cd "$ENG" && node tools/cues.mjs "$f" --out "$W/jsc-$f.json" >"$W/jsc-$f.log" 2>&1 ); je=$?
  "$BIN" cues "$f" --cues "$W/cue-$f.json" --out "$W/rsc-$f.json" >"$W/rsc-$f.log" 2>&1; re=$?
  cmp -s "$W/jsc-$f.json" "$W/rsc-$f.json" && [ "$je" = "$re" ] || fails="$f $fails"
done
f=launchExample
python3 - "$W/jsc-$f.json" "$W/edited.json" <<'PY'
import json, sys
d = json.load(open(sys.argv[1])); d["fps"] = 24; d["durationFrames"] = 999
d["cues"][0]["frame"] = 7; d["cues"][1]["sound"] = "other"; d["cues"][2]["sync"] = True
d["cues"].pop(3); d["cues"].append({"name": "brand-new", "frame": 400, "t": 13.3333})
json.dump(d, open(sys.argv[2], "w"), indent=1)
PY
( cd "$ENG" && node tools/cues.mjs $f --check "$W/jsc-$f.json" >"$W/cp.txt" 2>&1 ); a=$?
"$BIN" cues $f --cues "$W/cue-$f.json" --check "$W/jsc-$f.json" >"$W/cpr.txt" 2>&1; b=$?
( cd "$ENG" && node tools/cues.mjs $f --check "$W/edited.json" >"$W/cf.txt" 2>&1 ); c=$?
"$BIN" cues $f --cues "$W/cue-$f.json" --check "$W/edited.json" >"$W/cfr.txt" 2>&1; d=$?
[ "$a$b" = "00" ] && cmp -s "$W/cp.txt" "$W/cpr.txt" || fails="$f(check-pass) $fails"
[ "$c$d" = "11" ] || fails="$f(check-fail codes) $fails"
if diff <(grep -v '^fix:' "$W/cf.txt") <(grep -v '^fix:' "$W/cfr.txt") >/dev/null; then :; else fails="$f(check-fail text) $fails"; fi
( cd "$ENG" && node tools/cues.mjs cheetahDusk --out "$W/x.json" >"$W/nc.txt" 2>&1 ); a=$?
( cd "$ENG" && node tools/cues-dump.mjs cheetahDusk "$W/cue-cheetahDusk.json" >/dev/null 2>&1 )
"$BIN" cues cheetahDusk --cues "$W/cue-cheetahDusk.json" --out "$W/y.json" >"$W/ncr.txt" 2>&1; b=$?
[ "$a$b" = "22" ] && cmp -s "$W/nc.txt" "$W/ncr.txt" || fails="$f(no-cues) $fails"
[ -z "$fails" ] && ok cues "4/4 films identical, --check PASS and FAIL, no-cues refusal" || bad cues "differ: $fails"

mkdir -p "$W/side"
# the frames the encode reads: this film's own, drawn by the binary under test
"$BIN" "$W/side/source" --script "$TREE/films/feelscold.cutaway.film" --frames 102 >/dev/null 2>&1
"$BIN" encode "$W/side/source" -o "$W/side/out.mp4" --film "$TREE/films/feelscold.cutaway.film" >/dev/null 2>&1
printf '{"title":"a minimal cutaway film, two shots, camera on","fps":30,"durationFrames":102}\n' > "$W/side/meta.json"
( cd "$ENG" && node tools/sidecar-record.mjs "$W/side/out.mp4" feelscold.cutaway 0 102 1 null "$W/side/meta.json" > "$W/side/js.film.json" )
if cmp -s "$W/side/js.film.json" "$W/side/out.mp4.film.json"; then ok sidecar "record byte-identical to the JS expression"; else bad sidecar "$(diff "$W/side/js.film.json" "$W/side/out.mp4.film.json" | head -6)"; fi

# the mix module (25 Dec): the whole 50-kind table in one command. The oracle side is the engine's own
# kit.mjs, so this suite needs ENG like the rest; it runs from a copy so the tree keeps no wavs.
rm -rf "$W/parity"; cp -r "$TREE/parity" "$W/parity"
out=$(sh "$W/parity/run-table.sh" "$ENG" "$BIN" 2>&1)
if grep -q 'exact 50 of 50' <<<"$out" && ! grep -q DIVERGENT <<<"$out"; then
  ok mix "50/50 exact, $(grep -o 'worst exact [0-9.e+-]*' <<<"$out" | head -1)"
else
  bad mix "$(grep -E 'exact [0-9]+ of|DIVERGENT' <<<"$out" | head -4)"
fi

echo
[ "$fail" = 0 ] && echo "PARITY: PASS  (every suite above)" || echo "PARITY: FAIL  (see the FAIL lines)"
exit "$fail"
