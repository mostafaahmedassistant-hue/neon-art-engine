#!/bin/bash
# Side-by-side parity: the Python original and the Rust port, same input, same flags.
HERE="$(cd "$(dirname "$0")" && pwd)"
cd /tmp/fcpass || exit 1
PY="${PY:-python3 $HERE/film_checks.py}"
RS="${RS:-$HERE/../target/release/cute3d-render filmcheck}"
run() { # name, args...
  local name="$1"; shift
  # the same --report path for both tools: the path is echoed into the output and the report,
  # so two different names would show up as a difference that is the harness, not the port.
  local rep=/tmp/parity_report.md
  rm -f $rep
  $PY shot_list.json "$@" --report $rep > /tmp/py_$name.txt 2>&1; local pe=$?
  mv $rep /tmp/py_$name.md
  $RS shot_list.json "$@" --report $rep > /tmp/rs_$name.txt 2>&1; local re=$?
  mv $rep /tmp/rs_$name.md
  echo "== $name  py exit $pe  rs exit $re"
  if diff -q /tmp/py_$name.txt /tmp/rs_$name.txt >/dev/null; then
    echo "   stdout identical ($(wc -l < /tmp/py_$name.txt) lines)"
  else
    echo "   STDOUT DIFFERS"; diff /tmp/py_$name.txt /tmp/rs_$name.txt | head -20
  fi
  if diff -q /tmp/py_$name.md /tmp/rs_$name.md >/dev/null; then
    echo "   report identical"
  else
    echo "   REPORT DIFFERS"; diff /tmp/py_$name.md /tmp/rs_$name.md | head -10
  fi
}
run delivery --frames frames
run pre --frames frames --pre
run changes --frames frames --prev-frames prev --changes 4.0-6.0
run selftest --frames frames --selftest 0-2,3-5
run sheets --frames frames --sheet /tmp/sheet_$name.jpg --mute-sheet /tmp/mute_$name.jpg
