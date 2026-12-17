#!/bin/sh
set -eu
: "${LUA_SRC:?set LUA_SRC to the reference Lua 5.5.1 src directory}"
dir=$(mktemp -d target/stage.XXXXXXXX)
trap 'rm -rf "$dir"' EXIT
mkdir "$dir/include" "$dir/lib" "$dir/modules"
cp src/c_api/include/*.h src/c_api/include/lua.hpp "$dir/include/"
cp target/release/librs_lua.a "$dir/lib/"
cp tests/c/staged.c "$dir/host.c"
# Compile once against upstream headers, without linking a Lua runtime.
cc -std=c11 -Wall -Wextra -Werror -fPIC -shared -I"$LUA_SRC" tests/c/pkgprobe.c -o "$dir/modules/pkgprobe.so"
(
  cd "$dir"
  for lang in c c++; do
    case "$lang" in
      c) compiler=cc; standard=c11 ;;
      c++) compiler=c++; standard=c++17 ;;
    esac
    "$compiler" -std="$standard" -Wall -Wextra -Werror -Iinclude -x "$lang" host.c \
      -x none lib/librs_lua.a -Wl,--export-dynamic -ldl -lm -lpthread -o host
    env -i LC_ALL=C ./host
    echo "$standard staged host passed"
  done
)
