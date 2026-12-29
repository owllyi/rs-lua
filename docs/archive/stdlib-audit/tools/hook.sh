set -euo pipefail
cd "$A/lab"
for x in C main static; do
 case "$x" in C) lib="$LUA_SRC/liblua.a";; main) lib="$R/target/release/librs_lua.a";; static) lib="$A/bin/lib-static.a";; esac
 cc -std=c11 -Wall -Wextra -Werror -O2 -Isrc/c_api/include tests/c/hook_lookup.c "$lib" -Wl,--export-dynamic -ldl -lm -lpthread -o "$A/bin/hook_lookup-$x"
 "$A/bin/hook_lookup-$x" > "$A/logs/hook_lookup-$x.stdout"
 cmp "$A/logs/hook_lookup-C.stdout" "$A/logs/hook_lookup-$x.stdout"
 echo "hook_lookup C host $x PASS"
done
