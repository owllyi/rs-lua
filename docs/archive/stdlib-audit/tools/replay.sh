#!/usr/bin/env bash
# Usage in extracted evidence directory: R=... LUA_SRC=... LUA_TESTS=... bash tools/replay.sh /absolute/new_directory
set -euo pipefail
: "${R:?provide clean project checkout path}" "${LUA_SRC:?official compiled source directory}" "${LUA_TESTS:?official suite directory}" "${1:?provide a path that does not exist}"
export R=$(realpath "$R") LUA_SRC=$(realpath "$LUA_SRC") LUA_TESTS=$(realpath "$LUA_TESTS")
commit=bfa9abc09f0a00b4483bfa9ffa6ffbaa416eb1f7
test "$(git -C "$R" rev-parse HEAD)" = "$commit"
test -z "$(git -C "$R" status --porcelain)"
test -f "$LUA_TESTS/all.lua"
export B="$R/target/release/lua" C="$LUA_SRC/lua" LC_ALL=C TZ=UTC
unset RS_LUA_LOCAL RS_LUA_AUDIT
"$C" -v | grep 'Lua 5.5.1'
test -x "$B" && test -f "$R/target/release/librs_lua.a"
python3 -B -c 'import os; assert {2,3} <= os.sched_getaffinity(0)'
mkdir -- "$1"
export A=$(realpath "$1")
export TMPDIR="$A/tmp"
mkdir -p "$A"/{tmp,bin,lab,static/lab,pack,logs,data}
cp -R fixtures tools "$A/"
cp pack/SHA256SUMS "$A/pack/"
cd "$A"
for dir in lab static/lab; do git -C "$R" archive "$commit" | tar -x -C "$dir"; done
(
  cd pack
  cp "$R/tests/thirdparty/prepare.py" .
  while read -r digest file; do
    grep -Fqx "$digest $file" "$R/tests/thirdparty/SHA256SUMS"
    curl --fail --location --proto '=https' --proto-redir '=https' --retry 3 --silent --show-error "https://luarocks.org/$file" -o "$file"
  done < SHA256SUMS
  sha256sum -c SHA256SUMS | tee ../logs/packages.txt
  python3 -B prepare.py
)
(
  cd lab
  rustc --version | grep '^rustc 1.100.1 '
  cc -std=c11 -Wall -Wextra -Werror -O2 -I"$LUA_SRC" tests/c/official.c "$LUA_SRC/liblua.a" -Wl,--export-dynamic -ldl -lm -lpthread -o "$A/bin/host-C"
  cc -std=c11 -Wall -Wextra -Werror -O2 -Isrc/c_api/include tests/c/official.c "$R/target/release/librs_lua.a" -Wl,--export-dynamic -ldl -lm -lpthread -o "$A/bin/host-main"
  python3 -uB tools/official.py "$LUA_TESTS" "$A/bin/host-C" "$A/bin/host-main" > "$A/logs/official-main.log" 2>&1
)
"$C" -E fixtures/inventory.lua > data/exports-c.tsv
"$B" -E fixtures/inventory.lua > data/exports-rs.tsv
cmp data/exports-{c,rs}.tsv
bash tools/build_probe.sh switch
bash tools/build_static.sh static
python3 -B tools/hosts.py | tee logs/hosts.log
python3 -B tools/checks.py | tee logs/checks.log
bash tools/suite.sh > logs/suite.log 2>&1
python3 -B tools/micro.py | tee logs/micro.log
python3 -B tools/micro_report.py
bash tools/refine.sh
python3 -B tools/summary.py
python3 -B tools/intervals.py
bash tools/build_local.sh
python3 -B tools/local_test.py | tee logs/local.log
bash tools/confirm.sh | tee logs/confirm.log
bash tools/iter_check.sh | tee logs/iter-check.log
bash tools/ranges.sh | tee logs/ranges.log
python3 -B tools/extra_intervals.py
python3 -B tools/verify.py | tee logs/verification.txt
