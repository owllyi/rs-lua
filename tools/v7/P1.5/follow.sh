#!/usr/bin/env bash
set -eu
t=tools/v7
python3 -B "$t/P1.3/analyze.py" "$D/trial" > "$D/paired.csv"
python3 -B "$t/P1.5/scale.py" "$D" "$A" "$B" "$C" > "$D/scale.csv"
python3 -B "$t/P1.5/groups.py" "$D" > "$D/groups.csv" 2> "$D/summary"
for l in 0 7131 7132; do
    for name in 00 10 01 11; do
        case "$name" in
            00) file="$A/00-$l";;
            10) file="$A/11-$l";;
            01) file="$B/compact-$l";;
            11) file="$D/both-$l";;
        esac
        ln -s "$file" "$D/$name-$l"
    done
done
python3 -B "$t/P1.3/retest.py" "$D" "$PACK" "$C" > "$D/long.csv"
