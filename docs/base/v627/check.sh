#!/bin/bash
set -euo pipefail
for h in "$@"; do
    for f in ../v624/edge.lua ../v623/edge.lua ../v620/keys.lua ../v619/edge.lua ../v622/resize.lua "$T/nextvar.lua" "$T/sort.lua"; do
        "$h" -E "$f" | tail -1
    done
    "$h" -E ../v621/audit.lua | cmp - ../v621/expected.txt
done
