#!/usr/bin/env bash
set -eu
S=benchmarks/lua-suite
python3 "$S/run.py" "$D/time" C="$C" V6="$D/base" V6r="$D/base" A="$D/A" B="$D/B" AB="$D/AB" --rounds 10 --ms 12 --cpus 2,3
python3 "$S/report.py" "$D/time" --reference V6 > "$D/v6.csv"
python3 "$S/report.py" "$D/time" > "$D/c.csv"
