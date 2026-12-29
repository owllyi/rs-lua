set -euo pipefail
mode=$1
cd "$A"
test ! -e "bin/lua-$mode"
python3 -B tools/route_probe.py static/lab "$mode"
cd static/lab
cargo build --release --locked --no-default-features --features full > "$A/logs/build-$mode.log" 2>&1
cp target/release/lua "$A/bin/lua-$mode"
cp target/release/librs_lua.a "$A/bin/lib-$mode.a"
cc -std=c11 -Wall -Wextra -Werror -O2 -Isrc/c_api/include tests/c/official.c "$A/bin/lib-$mode.a" -Wl,--export-dynamic -ldl -lm -lpthread -o "$A/bin/host-$mode"
python3 -uB tools/official.py "$LUA_TESTS" "$A/bin/host-C" "$A/bin/host-$mode" > "$A/logs/official-$mode.log" 2>&1
wc -l "$A/logs/official-$mode.log"
