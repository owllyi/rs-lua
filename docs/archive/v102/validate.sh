set -eo pipefail
cd "$O"
rustfmt --edition 2024 --check src/libs/{lbaselib,lmathlib}.rs
cargo test --locked --no-default-features --features full --lib > "$D/logs/unit" 2>&1
cc -std=c11 -Wall -Wextra -Werror -O2 -Isrc/c_api/include tests/c/official.c target/release/librs_lua.a -Wl,--export-dynamic -ldl -lm -lpthread -o "$D/bin/official"
python3 -uB tools/official.py "$LUA_TESTS" "$A/bin/host-C" "$D/bin/official" > "$D/logs/official"
make -o build check-stdlib-records check-library-calls > "$D/logs/records"
LUA_SRC="$LUA_SRC" RS_LUA_FFI_REFERENCE="$LUA_SRC/lua" RS_LUA_FFI_CANDIDATE="$O/target/release/lua" cargo test --locked --features full -- --include-ignored > "$D/logs/fullapi" 2>&1
grep '^test result:' "$D/logs/fullapi"|awk '{n+=$4} END{print n}'
grep -c PASS "$D/logs/official"
