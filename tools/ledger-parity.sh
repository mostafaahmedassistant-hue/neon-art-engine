#!/bin/bash
# Differential parity for the facts ledger: the JavaScript original (node tools/facts.mjs) and the
# Rust port (cute3d-render ledger check), same film, same facts.json, same claims, side by side.
set -u
ENG="${ENG:?set ENG to the engine source tree}"
BIN="${BIN:?set BIN to the cute3d-render binary}"
W=${W:-/tmp/lp}; rm -rf $W; mkdir -p $W
cd $ENG || exit 1
same=0; differ=0
run() { # name film factsfile
  local name="$1" film="$2" facts="$3"
  local cf=$W/claims-$film.json
  [ -f "$cf" ] || node tools/claims-dump.mjs "$film" > "$cf" 2>$W/claims-$film.err || { echo "== $name  CLAIMS DUMP FAILED"; cat $W/claims-$film.err; return; }
  node tools/facts.mjs "$film" --facts "$facts" > $W/js-$name.out 2>&1; local je=$?
  $BIN ledger check "$film" --facts "$facts" --claims "$cf" > $W/rs-$name.out 2>&1; local re=$?
  if [ $je -eq $re ] && diff -q $W/js-$name.out $W/rs-$name.out >/dev/null; then
    echo "== $name  js exit $je  rs exit $re   identical ($(wc -l < $W/js-$name.out) lines)"; same=$((same+1))
  else
    echo "== $name  js exit $je  rs exit $re   DIFFERS"; diff $W/js-$name.out $W/rs-$name.out | head -12; differ=$((differ+1))
  fi
}
# ---- the cases: four shipped films with their own ledgers, then one breakage per rule
python3 - "$W" <<'PY'
import json, sys, copy, os
W = sys.argv[1]
def load(p): return json.load(open(p))
def w(n, o): json.dump(o, open(os.path.join(W, n + ".json"), "w"), indent=1)
clean = load("facts/launchExampleClean.json")
example = load("facts/launchExample.json")
def plus(base, *entries):
    o = copy.deepcopy(base); o["claims"].extend(entries); return o
src = {"sentence": "Setup takes about 40 minutes.", "url": "https://example.com/docs"}
w("pass-sourced-extra", plus(clean, {"claim": "Setup takes about 40 minutes.", "where": "on-screen", "source": src}))
w("fail-missing-entry", {"version": 1, "claims": clean["claims"][:1]})
w("fail-generated-number", plus(example, {"claim": "Loved by 5 stars", "where": "on-screen", "generated": True, "note": "drawn badge"}))
w("fail-generated-no-note", plus(example, {"claim": "IDEA IN TWICE", "where": "on-screen", "generated": True}))
w("fail-number-not-in-source", plus(example, {"claim": "Saves 99% of the time", "where": "on-screen", "source": {"sentence": "It saves time.", "url": "https://example.com/x"}}))
w("fail-no-sentence", plus(example, {"claim": "Faster than a page turn", "where": "on-screen", "source": {"url": "https://example.com/x"}}))
w("fail-bad-url", plus(example, {"claim": "Fast", "where": "on-screen", "source": {"sentence": "Fast.", "url": "ftp://example.com/x"}}))
w("fail-site-no-date", plus(example, {"claim": "Widely used", "where": "on-screen", "source": {"sentence": "Widely used.", "url": "https://example.com/x", "kind": "site"}}))
w("fail-todo", plus(example, {"claim": "TODO write this claim", "where": "on-screen"}))
site = {"sentence": "Over 400 marketers joined last year.", "url": "https://example.com/about"}
hook = {"claim": "Actually, about 400 of them.", "where": "on-screen", "source": site}
card = {"claim": "400+ marketers who figured it out", "where": "on-screen", "source": site}
w("fail-dupe-number", plus(example, hook, card))
w("fail-dupe-number-reused", plus(example, hook, dict(card, reuse="the hook's number returns as the proof card's headline")))
w("fail-no-claims-array", {"version": 1})
open(os.path.join(W, "fail-invalid-json.json"), "w").write('{"version": 1, "claims": [\n')
PY

run pass-launchExample            launchExample          "$ENG/facts/launchExample.json"
run pass-launchExampleClean       launchExampleClean     "$ENG/facts/launchExampleClean.json"
run pass-launchExampleCleanChat   launchExampleCleanChat "$ENG/facts/launchExampleCleanChat.json"
run pass-launchExampleBrand       launchExampleBrand     "$ENG/facts/launchExampleBrand.json"
for c in pass-sourced-extra fail-missing-entry fail-generated-number fail-generated-no-note \
         fail-number-not-in-source fail-no-sentence fail-bad-url fail-site-no-date fail-todo \
         fail-dupe-number fail-dupe-number-reused fail-no-claims-array fail-invalid-json; do
  run "$c" launchExample "$W/$c.json"
done
run fail-no-facts-file launchExample "$W/no-such-ledger.json"
run na-cheetahRun      cheetahRun    "$W/pass-launchExample.json"

echo
echo "identical: $same   differing: $differ"
