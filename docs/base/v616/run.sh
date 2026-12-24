#!/bin/bash
set -eu
hosts=()
for i in 0 1 2 3; do
    hosts+=("c$i=$BIN/ref-$((32*i))" "v$i=$BIN/base-$((1056+16*i))" "f$i=$BIN/common-$((784+16*i))" "x$i=$BIN/combined-$((16+16*i))")
done
python3 -B "$SUITE/run.py" full --cpus 2,3 --rounds 6 --ms 9 --pack "$PACK" --extra --stress "${hosts[@]}" cdup="$BIN/ref-0" vdup="$BIN/base-1056" original="$BIN/base-0"
python3 -B "$SUITE/report.py" full >relative.csv
