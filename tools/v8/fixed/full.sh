#!/bin/bash
set -eu
s=benchmarks/lua-suite
python3 -B "$s/run.py" "$D/relative" --cpus 2,3 --rounds 10 --ms 25 --pack "$PACK" --extra --stress \
    C="$C" base="$D/base-default" rep="$D/base-default" cache="$D/cache-default" \
    aligned="$D/base-rel48" candidate="$D/cache-rel48"
for h in C base aligned; do
    python3 -B "$s/report.py" "$D/relative" --reference "$h" > "$D/relative/$h.csv"
done
