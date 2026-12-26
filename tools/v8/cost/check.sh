#!/bin/bash
set -eu
for f in tests/{table_writes,vm_tables,table_borders,table_reserve,weak_cycle,weak_generations,finalizer_edges}.lua tools/v8/83/check.lua; do
    a=$("$C" "$f")
    for l in 0 7131 7132;do
        b=$("$D/$1-$l" "$f")
        test "$a" = "$b"
    done
    echo "$f OK"
done
