#!/bin/bash
set -eu
# S = portable suite, DIR = archived V6.7 binaries, LAYOUT_DIR = linked controls.
out=$(dirname "$0")
python3 -B "$S/run.py" "$out/normal" --cpus 2,3,3,2 --rounds 10 --ms 18 \
  --pack "$PACK" --extra --stress C="$LUA" V6="$DIR/base" repeat="$DIR/base" \
  inline="$DIR/inline.67" array="$DIR/array.67" fused="$DIR/fused.67"
args=()
for pad in 0 16 32 48; do
  args+=("base$pad=$LAYOUT_DIR/base$pad" "inline$pad=$LAYOUT_DIR/inline$pad")
done
python3 -B "$S/run.py" "$out/layout" --cpus 3,2 --rounds 6 --ms 12 \
  --pack "$PACK" --extra --stress C="$LUA" "${args[@]}"
