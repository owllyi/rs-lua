set -eo pipefail
cd "$O"
cc -std=c11 -O2 -Isrc/c_api/include tests/c/official.c target/release/librs_lua.a -Wl,--export-dynamic -ldl -lm -lpthread -o "$D/official"
python3 -uB tools/official.py "$LUA_TESTS" "$A/bin/host-C" "$D/official" > "$D/official.log"
cargo test --locked --no-default-features --features full --lib > "$D/test.log" 2>&1
cargo check --locked --no-default-features --features rust-api >"$D/rust.log" 2>&1
cargo check --locked --no-default-features --features c-api >"$D/c.log" 2>&1
make -o build check-stdlib-records check-library-calls check-architecture > "$D/records.log"
for f in "$A"/fixtures/*.lua "$D/patterns.lua" "$D/../optimized/random.lua" tests/{library_calls,type_calls,table_borders,vm_iteration,vm_reentry,vm_nested_debug,pattern_sets,string_buffers}.lua; do
"$LUA_SRC/lua" -E "$f" > "$D/ref"; target/release/lua -E "$f" > "$D/new"; cmp "$D/ref" "$D/new"; echo "$f OK";done
mkdir "$D/hosttest" "$D/hosttest"/{bin,logs,data}
(cd "$D/hosttest"; R="$O" python3 -B "$D/../optimized/hosts.py" > hosts.log)
git diff --check
tail -3 "$D/test.log"
