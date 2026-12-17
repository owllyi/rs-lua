#!/usr/bin/env bash
set -euo pipefail
root=$(mktemp -d "${RUNNER_TEMP:-/tmp}/lua-reference.XXXXXXXX")
cd "$root"
curl -fsSL --retry 3 -O https://www.lua.org/ftp/lua-5.5.1.tar.gz
curl -fsSL --retry 3 -O https://www.lua.org/tests/lua-5.5.1-tests.tar.gz
sha256sum -c - <<'SUMS'
1c4b4068d67061f2a2231ad2b5422e77acea1487ea9890f6320af614f4373dce  lua-5.5.1.tar.gz
da07b543872dc0bb2ff12aabd0c248578d78df3eb6b67efdc537a46d455c7f31  lua-5.5.1-tests.tar.gz
SUMS
tar xzf lua-5.5.1.tar.gz
tar xzf lua-5.5.1-tests.tar.gz
test -f "$root/lua-5.5.1-tests/all.lua"
make -C lua-5.5.1/src -j2 linux MYCFLAGS=-fPIC
printf 'LUA_SRC=%s/lua-5.5.1/src\nLUA_TESTS=%s/lua-5.5.1-tests\n' "$root" "$root" >> "${GITHUB_ENV:-/dev/stdout}"
