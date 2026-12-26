#!/usr/bin/env bash
# Use the previous stage's outlier protocol, changing only the baseline label.
set -eu
t=tools/v7/P1.4
python3 -B "$t/paired.py" "$D/trial" > "$D/paired.txt"
python3 -B "$t/lifetime.py" "$D" "$C" > "$D/ring.csv" 2> "$D/ring.txt"
sed -e '/^sys.path.insert/d' -e 's/00-/original-/g' -e "s/'00'/'original'/g" tools/v7/P1.3/retest.py > "$D/retest.py"
PYTHONPATH="$PWD/benchmarks/lua-suite" python3 -B "$D/retest.py" "$D" "$PACK" "$C" > "$D/long.csv"
