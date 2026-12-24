#!/bin/bash
set -eu
python3 "$SUITE/run.py" full --cpus 2,3 --rounds 7 --ms 9 --pack "$PACK" --extra --stress C="$C" V6="$V" one="$BIN/one" boundary="$BIN/boundary" both="$BIN/both"
for h in C V6 boundary; do
  python3 "$SUITE/report.py" full --reference "$h" >"vs-$h.csv"
done
