#!/bin/sh
# Standalone opcode and constant checks for the complete Lua 5.5.1 code.lua.
set -eu
: "${LUA_SRC:?}" "${LUA_TESTS:?}"
lib=${1:-target/proto-probe/debug/librs_lua.a}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cp "$LUA_TESTS/code.lua" "$LUA_SRC/lopnames.h" tests/code_probe.lua "$work/"
grep '  code.lua$' tests/lua551.sha256 > "$work/sums"
echo '1e6c0113507fbcae4255281cce5bf32b589be49fd90d4a3dd3c31d15bb68d0eb  lopnames.h' >> "$work/sums"
(
  cd "$work"
  test "$(wc -l < sums)" -eq 2
  sha256sum -c sums
)
cc -std=c11 -Wall -Wextra -Werror -O2 -DWHOLE_CODE -DREFERENCE_PROTO -I"$LUA_SRC" \
  tests/c/proto_probe.c "$LUA_SRC/liblua.a" -ldl -lm -lpthread -o "$work/ref"
cc -std=c11 -Wall -Wextra -Werror -O2 -DWHOLE_CODE -Isrc/c_api/include \
  tests/c/proto_probe.c "$lib" -ldl -lm -lpthread -o "$work/rs"
cd "$work"
ulimit -c 0
for exe in ref rs; do
  env -i PATH=/usr/bin:/bin LC_ALL=C LUA_PATH='' LUA_CPATH='' \
    timeout 30 "./$exe" code_probe.lua code.lua > "$exe.log"
  grep -Fx OK "$exe.log"
  grep '^T.listk ' "$exe.log"
  test "$(grep -c '^prototype' "$exe.log")" -eq 104
done
cmp ref.log rs.log
