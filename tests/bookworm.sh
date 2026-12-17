#!/bin/sh
# Run unmodified official scripts on Debian 12 x86-64 glibc. Use an
# extracted, trusted amd64 Bookworm root with libc6, libtinfo6 and
# libreadline8. Also install patchelf locally or supply PATCHELF.
# No system installation, preload or environment exceptions required.
# LUA_SRC needs the matching official lua.o and liblua.a.
set -eu
: "${LUA_SRC:?}" "${LUA_TESTS:?}" "${BOOKWORM_ROOT:?}"
root=$(realpath "$BOOKWORM_ROOT")
lib=$root/lib/x86_64-linux-gnu
loader=$lib/ld-linux-x86-64.so.2
test -x "$loader"
test -r "$lib/libreadline.so.8"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# Use this executable's DT_RPATH, including for its dlopen calls.
ln -s "$lib/libreadline.so.8" "$work/libreadline.so"
paths=$work:$lib:$root/usr/lib/x86_64-linux-gnu
cc -Wl,-E,--disable-new-dtags,-rpath,"$paths",--dynamic-linker,"$loader" \
  "$LUA_SRC/lua.o" "$LUA_SRC/liblua.a" "$lib/libm.so.6" -ldl -o "$work/ref"
cp -L "${1:-target/release/lua}" "$work/rs"
"${PATCHELF:-patchelf}" --force-rpath --set-rpath "$paths" \
  --set-interpreter "$loader" "$work/rs"
for exe in "$work/ref" "$work/rs"; do
  "$loader" --list "$exe"
  "$exe" -E -e '
    local _, how, code = os.execute("exit 3")
    assert(how == "exit" and code == 3)
    assert(package.loadlib("libreadline.so", "readline"))
  '
done
for script in files.lua all.lua; do
  python3 tests/standalone.py "$LUA_TESTS" "$script" "$work/ref" "$work/rs"
done
# Requires room for a 10,000-byte child read in the nonblocking pipe.
python3 tests/standalone.py "$LUA_TESTS" files.lua "$work/ref" "$work/rs" --nonblock
