#!/bin/bash
set -eu
python3 -B "$T/verify.py"
s=benchmarks/lua-suite
hosts=("C=$C" "V6=$V" "old=$OLD")
for l in 0 32 default; do
    for h in base cache pre; do
        for f in "$T/../83/check.lua" tests/{weak_cycle,weak_generations,finalizer_edges,vm_string_boundaries,string_buffers}.lua; do
            a=$("$C" "$f")
            b=$("$D/$h-$l" "$f")
            test "$a" = "$b"
        done
        hosts+=("$h-$l=$D/$h-$l")
    done
    hosts+=("rep-$l=$D/base-$l")
done
python3 -B "$s/test_report.py"
python3 -B "$s/run.py" "$D/trial" --cpus 2,3 --rounds 10 --ms 25 --pack "$PACK" --extra --stress "${hosts[@]}"
for ref in C V6 old base-0 base-32 base-default; do
    python3 -B "$s/report.py" "$D/trial" --reference "$ref" > "$D/$ref.csv"
done
