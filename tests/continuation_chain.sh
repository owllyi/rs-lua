#!/bin/sh
# Linux. Build the two hosts outside the source tree. No fixture modules.
# LUA_SRC=/path/to/lua-5.5.1/src sh tests/continuation_chain.sh [archive [mode [depth]]]
set -eu
: "${LUA_SRC:?set LUA_SRC to an upstream Lua 5.5.1 build}"
root=$(CDPATH= cd "$(dirname "$0")/.." && pwd)
archive=${1:-"$root/target/release/librs_lua.a"}
modes=${2:-"normal fail recover cancel close-fail foreign early"}
depths=${3:-"0 1 4 12 24"}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
ulimit -c 0
build_host() {
  "${CC:-cc}" -std=c11 -Wall -Wextra -Werror -O2 -I"$1" \
    "$root/tests/c/$4.c" "$2" -lm -ldl -lpthread -o "$3"
}
build_host "$LUA_SRC" "$LUA_SRC/liblua.a" "$work/ref" continuation_chain
build_host "$root/src/c_api/include" "$archive" "$work/rs" continuation_chain
passed=0
total=0
for mode in $modes; do
  for depth in $depths; do
    total=$((total+1))
    if ! timeout 10 "$work/ref" "$mode" "$depth" >"$work/reference" 2>&1; then
      cat "$work/reference" >&2
      echo "reference failed" >&2
      exit 2
    fi
    if timeout 10 "$work/rs" "$mode" "$depth" >"$work/result" 2>&1 &&
       cmp -s "$work/reference" "$work/result"; then
      passed=$((passed+1))
    else
      echo "FAIL $mode depth=$depth" >&2
      diff -u "$work/reference" "$work/result" >&2 || :
    fi
  done
done
echo "$passed/$total continuation chains passed"
test "$passed" -eq "$total"

if [ "$#" -le 1 ]; then
  build_host "$LUA_SRC" "$LUA_SRC/liblua.a" "$work/ref" retained_transfer
  build_host "$root/src/c_api/include" "$archive" "$work/rs" retained_transfer
  timeout 90 "$work/ref" >"$work/reference"
  timeout 90 "$work/rs" >"$work/result"
  cmp "$work/reference" "$work/result"
  echo "$(wc -l <"$work/result") retained thread cases matched"
fi
