#!/usr/bin/env bash
set -eu
s=benchmarks/lua-suite
hosts=("C=$C" "V6=$V6" "old=$OLD")
for l in 0 7131 7132; do
    cmp "$A/00-$l" "$B/original-$l"
    for test in tests/{vm_control_trace,vm_reentry,vm_open_upvalues,vm_opcode_paths,table_writes}.lua; do
        expected=$("$C" tools/v7/P1.3/check.lua "$test")
        actual=$("$D/both-$l" tools/v7/P1.3/check.lua "$test")
        test "$actual" = "$expected"
    done
    hosts+=("00-$l=$A/00-$l" "10-$l=$A/11-$l" "01-$l=$B/compact-$l" "11-$l=$D/both-$l" "rep-$l=$A/00-$l")
done
python3 -B "$s/run.py" "$D/trial" --cpus 2,3 --rounds 10 --ms 25 --pack "$PACK" --extra --stress "${hosts[@]}"
for ref in C V6 old 00-0 00-7131 00-7132; do
    python3 -B "$s/report.py" "$D/trial" --reference "$ref" > "$D/$ref.csv"
done
