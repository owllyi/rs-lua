set -euo pipefail
cd "$A"
test ! -e local
mkdir -p local/lab
git -C "$R" archive bfa9abc09f0a00b4483bfa9ffa6ffbaa416eb1f7 | tar -x -C local/lab
python3 -B tools/local_probes.py
cd local/lab
cargo build --release --locked --no-default-features --features full > "$A/logs/build-local.log" 2>&1 || { tail -50 "$A/logs/build-local.log";exit 1; }
cp target/release/lua "$A/bin/lua-local"
cp target/release/librs_lua.a "$A/bin/lib-local.a"
cc -std=c11 -Wall -Wextra -Werror -O2 -Isrc/c_api/include tests/c/official.c "$A/bin/lib-local.a" -Wl,--export-dynamic -ldl -lm -lpthread -o "$A/bin/host-local"
export RS_LUA_LOCAL=on
python3 -uB tools/official.py "$LUA_TESTS" "$A/bin/host-C" "$A/bin/host-local" > "$A/logs/official-local.log" 2>&1
wc -l "$A/logs/official-local.log"
