#!/usr/bin/env bash
# From the project root, using an already built matrix.
set -eu
t=tools/v7/P1.3
suite=benchmarks/lua-suite
python3 -B "$suite/test_report.py"
hosts=("C=$C" "V6=$V6" "old=$OLD")
for layout in 0 7131 7132; do
    for cell in 00 10 01 11; do
        bin="$D/$cell-$layout"
        for test in tests/{vm_control_trace,vm_reentry,vm_open_upvalues,vm_opcode_paths,table_writes}.lua; do
            expected=$("$C" "$t/check.lua" "$test")
            actual=$("$bin" "$t/check.lua" "$test")
            test "$actual" = "$expected" || { echo "$bin $test mismatch"; exit 1; }
        done
        hosts+=("$cell-$layout=$bin")
    done
    hosts+=("rep-$layout=$D/00-$layout")
done
python3 -B "$suite/run.py" "$D/trial" --cpus 2,3 --rounds 10 --ms 25 --extra --stress --pack "$PACK" "${hosts[@]}"
for ref in C V6 old 00-0 00-7131 00-7132; do
    python3 -B "$suite/report.py" "$D/trial" --reference "$ref" >"$D/$ref.csv"
done
