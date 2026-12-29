set -eo pipefail
export O="$D/$1"
cd "$O"
rustfmt --edition 2024 --check src/libs/lbaselib.rs src/core/{lobject,ltm}.rs
cargo test --locked --no-default-features --features full --lib > "$D/logs/$1-unit" 2>&1
cc -std=c11 -Wall -Wextra -Werror -O2 -Isrc/c_api/include tests/c/official.c target/release/librs_lua.a -Wl,--export-dynamic -ldl -lm -lpthread -o "$D/bin/official-$1"
python3 -uB tools/official.py "$LUA_TESTS" "$A/bin/host-C" "$D/bin/official-$1" > "$D/logs/$1-official"
make -o build check-stdlib-records check-library-calls > "$D/logs/$1-records"
LUA_SRC="$LUA_SRC" RS_LUA_FFI_REFERENCE="$LUA_SRC/lua" RS_LUA_FFI_CANDIDATE="$O/target/release/lua" cargo test --locked --features full -- --include-ignored > "$D/logs/$1-fullapi" 2>&1
grep '^test result:' "$D/logs/$1-fullapi"|awk '{n+=$4} END{print n}'
grep -c PASS "$D/logs/$1-official"
