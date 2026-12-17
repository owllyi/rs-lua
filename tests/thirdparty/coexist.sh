#!/usr/bin/env bash
# Run from the pinned LuaRocks build directory. Keep the stock module intact.
set -euo pipefail
src=lpeglabel/lpeglabel-1.6.0-1
echo "1ac6f054ce326458a3c67fa7cc8c066be9d04a50c08e7614618e790742b9837f  $src/lptypes.h" | sha256sum -c -
work=$(mktemp -d)
trap 'rm -f "$work"/*.c "$work"/*.h "$work"/*.so; rmdir "$work"' EXIT
cp "$src"/*.{c,h} "$work/"
sed -i 's/"lpeg-pattern"/"lpeglabel-pattern"/;s/"lpeg-maxstack"/"lpeglabel-maxstack"/' "$work/lptypes.h"
cc -fPIC -shared -I"${LUA_SRC:?}" "$work"/*.c -lm -o "$work/lpeglabel.so"
cp lpeg.so "$work/"
for binary in "$LUA_SRC/lua" "${1:?candidate Lua path}"; do
  for first in lpeg lpeglabel; do
    timeout 20 "$binary" -E "$(dirname "$0")/coexist.lua" "$work" "$first"
  done
done
