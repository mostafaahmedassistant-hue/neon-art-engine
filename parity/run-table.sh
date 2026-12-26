#!/bin/sh
# One command for the whole per-kind table. Args: <path to the engine JS tree> <path to the built cute3d-render>
#   sh run-table.sh /path/to/anidoodle-engine /path/to/cute3d-render/target/release/cute3d-render
set -e
JS=${1:?engine tree}; BIN=${2:?cute3d-render binary}
cd "$(dirname "$0")"
for k in $(cat kinds.txt); do n=$(echo "$k" | tr : _)
  node kit.mjs "$k" "js-$n.wav" >/dev/null 2>&1 || true
  "$BIN" mix-kit "$k" -o "rs-$n.wav" >/dev/null 2>&1 || true
done
python3 table.py
