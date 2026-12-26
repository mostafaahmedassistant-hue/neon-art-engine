#!/usr/bin/env bash
# style-data-parity.sh - one command, and the claim is proved or it is not.
#
# What it proves, in order:
#   1. COVERAGE   every declarative row of the generated table can be written as a data file
#                 (`--dump-json`), and every row that cannot is named with its reason.
#   2. PARITY     for each of those rows, the style rendered from the generated table and the style
#                 rendered from its data file are BYTE-IDENTICAL pngs (not "close": identical).
#   3. LIVE       a data file really drives the pixels: one colour changed in the file changes the
#                 frame. Without this, step 2 could pass on a loader that is never read.
#   4. STRICT     an unknown key and a claimed custom pass are both REFUSED, with the file and the
#                 path inside it named, rather than silently ignored.
#   5. LENS       the same data style runs over an existing frame (`--lens`), which is the path a
#                 rendered film takes.
#
# Usage:  bash tools/style-data-parity.sh [--no-build]
# Exit:   0 every check passed, 1 something failed (the line says which).

set -u
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
TREE="$(cd "$HERE/.." && pwd)"
cd "$TREE" || exit 1

CARGO="${CARGO:-cargo}"
export CUTE3D_FONTS="${CUTE3D_FONTS:-$TREE/assets/fonts}"
OUT="${OUT:-/tmp/style-data-parity}"
BIN="${BIN:-}"
mkdir -p "$OUT"
rm -rf "${OUT:?}/styles" "$OUT/coded" "$OUT/data"
mkdir -p "$OUT/styles" "$OUT/coded" "$OUT/data"

if [ "${1:-}" != "--no-build" ] || [ -z "$BIN" ]; then
  if [ -z "$BIN" ]; then
    echo "== building style_plate"
    if ! "$CARGO" build --release --bin style_plate > "$OUT/build.log" 2>&1; then
      echo "FAIL build (see $OUT/build.log)"; exit 1
    fi
    BIN="$(ls -t target/release/style_plate target/*/release/style_plate 2>/dev/null | head -1)"
  fi
fi
if [ -z "$BIN" ] || [ ! -x "$BIN" ]; then echo "FAIL no style_plate binary (set BIN=)"; exit 1; fi
echo "   binary: $BIN"
echo

fails=0
note() { printf '%s\n' "$*"; }

# ---------------------------------------------------------------- 1. coverage
echo "== 1. coverage: which rows the data format can express"
"$BIN" --dump-json "$OUT/styles" > "$OUT/dump.txt" 2>&1
wrote=$(grep -c '^WROTE' "$OUT/dump.txt")
skipped=$(grep -c '^SKIP' "$OUT/dump.txt")
note "   $wrote written as data, $skipped refused with a reason:"
grep '^SKIP' "$OUT/dump.txt" | sed 's/^/     /'
note ""

# ---------------------------------------------------------------- 2. parity
echo "== 2. parity: coded row vs data file, byte for byte"
printf '   %-18s %-9s %s\n' style bytes result
for f in "$OUT"/styles/*.style.json; do
  id=$(basename "$f" .style.json)
  "$BIN" --style "$id" --out "$OUT/coded/$id.png" > /dev/null 2>&1 || { note "   $id: FAIL coded render"; fails=$((fails+1)); continue; }
  "$BIN" --style-file "$f" --out "$OUT/data/$id.png" > /dev/null 2>&1 || { note "   $id: FAIL data render"; fails=$((fails+1)); continue; }
  n=$(stat -c %s "$OUT/data/$id.png")
  if cmp -s "$OUT/coded/$id.png" "$OUT/data/$id.png"; then
    printf '   %-18s %-9s identical\n' "$id" "$n"
  else
    # a mismatch is reported as a real pixel difference, not just a failed cmp
    d=$(python3 - "$OUT/coded/$id.png" "$OUT/data/$id.png" <<'PY'
import sys, zlib, struct
def read(p):
    b=open(p,'rb').read(); i=8; w=h=0; idat=b''
    while i < len(b):
        ln=struct.unpack('>I', b[i:i+4])[0]; typ=b[i+4:i+8]; data=b[i+8:i+8+ln]; i+=12+ln
        if typ==b'IHDR': w,h=struct.unpack('>II', data[:8])
        elif typ==b'IDAT': idat+=data
    raw=zlib.decompress(idat); st=w*3+1; out=bytearray(); prev=bytearray(w*3)
    for y in range(h):
        ft=raw[y*st]; line=bytearray(raw[y*st+1:(y+1)*st])
        if ft==1:
            for x in range(3,len(line)): line[x]=(line[x]+line[x-3])&0xff
        elif ft==2:
            for x in range(len(line)): line[x]=(line[x]+prev[x])&0xff
        elif ft==3:
            for x in range(len(line)): line[x]=(line[x]+((line[x-3] if x>=3 else 0)+prev[x])//2)&0xff
        elif ft==4:
            for x in range(len(line)):
                a=line[x-3] if x>=3 else 0; b2=prev[x]; c=prev[x-3] if x>=3 else 0
                p=a+b2-c; pa,pb,pc=abs(p-a),abs(p-b2),abs(p-c)
                pr=a if (pa<=pb and pa<=pc) else (b2 if pb<=pc else c)
                line[x]=(line[x]+pr)&0xff
        out+=line; prev=line
    return out
a=read(sys.argv[1]); b=read(sys.argv[2])
n=len(a); worst=0; over=0
for i in range(n):
    d=abs(a[i]-b[i])
    if d>worst: worst=d
    if d>2: over+=1
print("pixels differ: max %d, %d channels over 2" % (worst, over))
PY
)
    note "   $id: FAIL $d"; fails=$((fails+1))
  fi
done
note ""

# ---------------------------------------------------------------- 3. live
echo "== 3. live: the file is what drives the pixels"
probe="$OUT/styles/flatVector.style.json"
if [ -f "$probe" ]; then
  # The plate path reads the ground and the tonal ramp (it draws no text and no overlay, so it does not
  # read the palette): tamper with both of those, which is where a style's colour actually enters a frame.
  python3 - "$probe" "$OUT/tampered.style.json" <<'PY'
import json, sys
d=json.load(open(sys.argv[1]))
d["id"]="tampered"
d["bg"]="#00ff00"
d["tonal"]["stops"][-1][1]="#ff00ff"
json.dump(d, open(sys.argv[2],"w"))
PY
  "$BIN" --style-file "$OUT/tampered.style.json" --out "$OUT/tampered.png" > /dev/null 2>&1
  if cmp -s "$OUT/coded/flatVector.png" "$OUT/tampered.png"; then
    note "   FAIL the ground and the top tonal stop changed in the file and the frame did not change"; fails=$((fails+1))
  else
    note "   ok   the ground and the top tonal stop changed in the file changed the frame (the loader is on the render path)"
  fi
else
  note "   FAIL flatVector.style.json missing"; fails=$((fails+1))
fi
note ""

# ---------------------------------------------------------------- 4. strict
echo "== 4. strict: a wrong file is refused, not half-honoured"
python3 - "$OUT/styles/flatVector.style.json" "$OUT/bad-key.style.json" "$OUT/bad-pass.style.json" <<'PY'
import json, sys
d=json.load(open(sys.argv[1]))
d2=json.loads(json.dumps(d)); d2["id"]="badkey"; d2["texture"]["grian"]=0.5
json.dump(d2, open(sys.argv[2],"w"))
d3=json.loads(json.dumps(d)); d3["id"]="badpass"; d3["custom"]=True
json.dump(d3, open(sys.argv[3],"w"))
PY
if "$BIN" --style-file "$OUT/bad-key.style.json" --out "$OUT/x.png" 2> "$OUT/bad-key.err"; then
  note "   FAIL an unknown key (texture.grian) was accepted"; fails=$((fails+1))
else
  note "   ok   unknown key refused: $(grep -m1 -o 'texture.grian.*' "$OUT/bad-key.err" | cut -c1-90)"
fi
if "$BIN" --style-file "$OUT/bad-pass.style.json" --out "$OUT/x.png" 2> "$OUT/bad-pass.err"; then
  note "   FAIL a claimed custom pass was accepted"; fails=$((fails+1))
else
  note "   ok   custom pass refused: $(grep -m1 -o 'custom: .*' "$OUT/bad-pass.err" | cut -c1-100)"
fi
note ""

# ---------------------------------------------------------------- 5. lens
echo "== 5. lens: a data style over an existing frame"
# a frame the data style has never touched: the coded noirDossier plate, given the gouache data look.
if [ -f styles/gouache.style.json ]; then
  "$BIN" --style noirDossier --out "$OUT/other.png" > /dev/null 2>&1
  if "$BIN" --style-file styles/gouache.style.json --lens "$OUT/other.png" --out "$OUT/lensed.png" > "$OUT/lens.log" 2>&1; then
    if cmp -s "$OUT/other.png" "$OUT/lensed.png"; then
      note "   FAIL the lens ran but the frame did not change"; fails=$((fails+1))
    else
      note "   ok   a data style lensed a frame that came from another style (the film path)"
    fi
  else
    note "   FAIL --lens did not run: $(tail -1 "$OUT/lens.log")"; fails=$((fails+1))
  fi
else
  note "   FAIL styles/gouache.style.json missing"; fails=$((fails+1))
fi
note ""

# ---------------------------------------------------------------- verdict
total=$((wrote))
if [ "$fails" -eq 0 ]; then
  echo "PASS  $total declarative rows pixel-identical from data, $skipped rows refused with a reason,"
  echo "      the loader is on the render path, a bad file is refused, and a data style lenses a frame."
  exit 0
else
  echo "FAIL  $fails check(s) failed (artifacts in $OUT)"
  exit 1
fi
