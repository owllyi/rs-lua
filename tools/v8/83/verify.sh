#!/bin/bash
set -eu
for l in 0 7131 7132; do
    for test in "$T/check.lua" tests/{weak_cycle,weak_generations,finalizer_edges,vm_string_boundaries,string_buffers}.lua; do
        expect=$("$C" "$test")
        got=$("$D/$1-$l" "$test")
        test "$expect" = "$got" || { echo "$test mismatch"; exit 1; }
    done
done
