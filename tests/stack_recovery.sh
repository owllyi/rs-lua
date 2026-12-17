#!/bin/sh
# Run the original cstack.lua recovery test in a fresh VM. Running the
# preceding overflows first can leave a high baseline and hide retention.
set -eu
: "${LUA_SRC:?}" "${LUA_TESTS:?}"
lib=${1:-target/stack-probe/debug/librs_lua.a}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp "$LUA_TESTS/cstack.lua" "$LUA_TESTS/tracegc.lua" "$work/"
grep -E '  (cstack|tracegc)\.lua$' tests/lua551.sha256 > "$work/sums"
(
  cd "$work"
  test "$(wc -l < sums)" -eq 2
  sha256sum -c sums
  sed -n '1,6p;146,197p' cstack.lua > recovery.lua
)
cc -std=c11 -Wall -Wextra -Werror -O2 -DREFERENCE_STACK -I"$LUA_SRC" \
  tests/c/stacklevel.c "$LUA_SRC/liblua.a" -ldl -lm -lpthread -o "$work/ref"
cc -std=c11 -Wall -Wextra -Werror -O2 -Isrc/c_api/include \
  tests/c/stacklevel.c "$lib" -ldl -lm -lpthread -o "$work/rs"
cd "$work"
ulimit -c 0
for exe in ref rs; do
  for script in recovery.lua cstack.lua; do
    echo "$exe $script"
    env -i PATH=/usr/bin:/bin LC_ALL=C LUA_PATH='./?.lua' LUA_CPATH='' \
      timeout 60 "./$exe" "$script" > "$exe-$script.log"
    grep -Fx 'maximum stack size: 1000000' "$exe-$script.log"
    grep -Fx OK "$exe-$script.log"
    grep '^stack probes ' "$exe-$script.log"
  done
done
cmp ref-recovery.lua.log rs-recovery.lua.log
