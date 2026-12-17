#!/usr/bin/env bash
# Compare trained vs default, then trained vs the previous PGO recipe.
set -euo pipefail
cd "$(dirname "$0")/.."
rocks=$(realpath "${1:?provide prepared rocks directory}")
ref=$(realpath "${LUA_SRC:?set LUA_SRC}/lua")
base=$(realpath "${2:?provide default binary}")
control=$(realpath "${3:?provide control binary}")
trained=$(realpath "${4:?provide trained binary}")
out=$(realpath -m "${5:?provide new results directory}")
mkdir "$out"
root=$PWD
cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
sha256sum "$ref" "$base" "$control" "$trained" > "$out/binaries.txt"
failed=0
for label in default control; do
  before=$base
  if [[ $label == control ]]; then before=$control; fi
  dir="$out/$label"
  mkdir "$dir"
  taskset -c "$cpu" python3 -B tools/runtime_matrix.py "$ref" "$before" "$dir/runtime.csv" --candidate "$trained"
  (
    cd "$rocks"
    LUA_BENCH_SCALE=3 taskset -c "$cpu" python3 -B "$root/tests/thirdparty/bench.py" \
      "$ref" "$before" "$trained" --pipeline > "$dir/pipeline.csv"
  )
  sed -i 's/\r$//' "$dir/pipeline.csv"
  python3 -B tools/perf_gate.py "$dir/runtime.csv" "$dir/pipeline.csv" > "$dir/report.md" || failed=1
done
exit "$failed"
