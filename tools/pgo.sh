#!/usr/bin/env bash
# Optional native-host build. Install llvm-tools-preview for the pinned toolchain.
set -euo pipefail
cd "$(dirname "$0")/.."
host=$(rustc -vV | sed -n 's/^host: //p')
prof="$(rustc --print sysroot)/lib/rustlib/$host/bin/llvm-profdata"
test -x "$prof" || { echo 'Run rustup component add llvm-tools-preview' >&2; exit 1; }
features=${PGO_FEATURES:-c-api}
case "$features" in
  c-api|full) ;;
  *) echo "Use PGO_FEATURES=c-api or full" >&2; exit 2 ;;
esac
weight=${PGO_BASE_WEIGHT:-1}
if [[ $weight != 1 && ( $weight != 4 || -z ${PGO_ROCKS:-} ) ]]; then
  echo "Use PGO_BASE_WEIGHT=1 or 4 (4 requires PGO_ROCKS)" >&2
  exit 2
fi
mkdir -p target
dir=$(mktemp -d "$PWD/target/profile.XXXXXXXX")
echo "Profile directory $dir"
build=(cargo build --release --locked --no-default-features --features "$features" --target "$host" --bin lua)
RUSTFLAGS="-Cprofile-generate=$dir" "${build[@]}" --target-dir target/instrumented
for case in library_calls method_lookup frame_batches table_writes list_gc resume_stress scan_compare profile_arrays; do
  "target/instrumented/$host/release/lua" -E "tests/$case.lua" > "$dir/$case.log"
done
instrumented="target/instrumented/$host/release/lua"
"$instrumented" -E tests/resume_cost.lua pair
"$instrumented" -E tests/gc_cost.lua
"$instrumented" -E -e 'local n=7 for i=3,4000000 do n=n+i end assert(n==8000002000004)'
# Optional control binary from the exact same instrumentation and inputs.
if [[ -n ${PGO_ROCKS:-} ]]; then
  "$prof" merge -o "$dir/control.profdata" "$dir"/*.profraw
  if [[ ${PGO_COMPARE:-0} == 1 ]]; then
    RUSTFLAGS="-Cprofile-use=$dir/control.profdata" "${build[@]}" --target-dir target/pgo
    cp "target/pgo/$host/release/lua" "$dir/control"
  fi
  root=$PWD
  (cd "$PGO_ROCKS" && python3 -B "$root/tests/thirdparty/train_json.py" "$root/$instrumented" "$dir")
fi
if [[ $weight == 4 ]]; then
  "$prof" merge -o "$dir/train.profdata" --weighted-input="4,$dir/control.profdata" \
    "$dir/dkjson.profraw" "$dir/lunajson.profraw"
else
  "$prof" merge -o "$dir/train.profdata" "$dir"/*.profraw
fi
RUSTFLAGS="-Cprofile-use=$dir/train.profdata" "${build[@]}" --target-dir target/pgo
echo "target/pgo/$host/release/lua"
