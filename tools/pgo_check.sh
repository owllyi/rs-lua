#!/usr/bin/env bash
# Run from the repository root with the extracted rocks prepared as in performance.yml.
set -euo pipefail
rocks=$(realpath "${1:?provide a prepared rocks directory}")
: "${LUA_SRC:?set LUA_SRC}" "${LUA_TESTS:?set LUA_TESTS}"
root=$PWD
cargo build --release --locked --no-default-features --features c-api
bash tools/pgo.sh
candidate=$root/target/pgo/$(rustc -vV | sed -n 's/^host: //p')/release/lua
out=$(mktemp -d "$root/target/pgo-check.XXXXXXXX")
echo "Results $out"
sha256sum "$LUA_SRC/lua" target/release/lua "$candidate" > "$out/binaries.txt"
git rev-parse HEAD > "$out/revision.txt"
"$candidate" -E tests/soak.lua 10 > "$out/smoke.log"
python3 -B tests/standalone.py "$LUA_TESTS" all.lua "$LUA_SRC/lua" "$candidate" --allow-enosys | tee "$out/all.log"
cpu=$(python3 -c 'import os; print(min(os.sched_getaffinity(0)))')
taskset -c "$cpu" python3 -B tools/runtime_matrix.py "$LUA_SRC/lua" target/release/lua "$out/runtime.csv" --candidate "$candidate"
(
  cd "$rocks"
  LUA_BENCH_SCALE=3 taskset -c "$cpu" python3 -B "$root/tests/thirdparty/bench.py" \
    "$LUA_SRC/lua" "$root/target/release/lua" "$candidate" --pipeline > "$out/pipeline.csv"
)
python3 -B tools/perf_gate.py "$out/runtime.csv" "$out/pipeline.csv" | tee "$out/report.md"
