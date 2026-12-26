#!/bin/bash
set -eu
s=benchmarks/lua-suite
hosts=("C=$C" "V6=$V" "old=$OLD")
for l in 0 7131 7132; do
    for h in base cache pre; do hosts+=("$h-$l=$D/$h-$l"); done
    hosts+=("rep-$l=$D/base-$l")
done
python3 -B "$s/test_report.py"
python3 -B "$s/run.py" "$D/trial" --cpus 2,3 --rounds 10 --ms 25 --pack "$PACK" --extra --stress "${hosts[@]}"
for h in C V6 old base-0 base-7131 base-7132 cache-0; do
    python3 -B "$s/report.py" "$D/trial" --reference "$h" >"$D/$h.csv"
done
