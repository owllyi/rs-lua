#!/bin/bash
set -eu
hosts=()
for i in 0 1 2 3; do
    hosts+=("v$i=$BIN/base-$((1056+16*i))" "o$i=$BIN/one-$((64+16*i))")
done
python3 "$SUITE/run.py" full --cpus 2,3 --rounds 5 --ms 7 --pack "$PACK" --extra --stress C="$C" "${hosts[@]}"
python3 "$SUITE/report.py" full >relative.csv
