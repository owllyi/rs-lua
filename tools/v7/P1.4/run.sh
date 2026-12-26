#!/usr/bin/env bash
set -eu
s=benchmarks/lua-suite
t=tools/v7/P1.4
python3 -B "$s/test_report.py"
hosts=("C=$C" "V6=$V6" "old=$OLD")
for layout in 0 7131 7132; do
    for cell in original compact; do
        bin="$D/$cell-$layout"
        for test in tests/{weak_cycle,weak_generations,finalizer_edges,table_writes,vm_tables}.lua; do
            expected=$("$C" "$test")
            actual=$("$bin" "$test")
            test "$actual" = "$expected" || { echo "$bin $test mismatch"; exit 1; }
        done
        hosts+=("$cell-$layout=$bin")
    done
    hosts+=("rep-$layout=$D/original-$layout")
done
python3 -B "$s/run.py" "$D/trial" --cpus 2,3 --rounds 10 --ms 25 --pack "$PACK" --extra --stress "${hosts[@]}"
for ref in C V6 old original-0 original-7131 original-7132; do
    python3 -B "$s/report.py" "$D/trial" --reference "$ref" > "$D/$ref.csv"
done
