#!/bin/sh
# Linux LP64. First build cargo build --profile native-release --features rust-api --lib
# Short: sh tests/native_soak.sh target/native-release/librs_lua.rlib 6 1
# Hour:  sh tests/native_soak.sh target/native-release/librs_lua.rlib 3600 60 >soak.csv
# Wall time and counters are cumulative. CPU is per segment, VM bytes are
# sampled around full GC, and process RSS includes the compiler-independent host.
set -eu
test "$(uname -s)" = Linux && test "$(getconf LONG_BIT)" = 64 || exit 1
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
rustc --edition 2024 -Copt-level=3 -Cpanic=unwind -Cstrip=debuginfo \
    --extern "rs_lua=${1:-target/native-release/librs_lua.rlib}" \
    "$(dirname "$0")/../tools/native_soak.rs" -o "$work/soak"
"$work/soak" "${2:-6}" "${3:-1}"
