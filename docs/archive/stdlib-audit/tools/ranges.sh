set -euo pipefail
cd "$A"
"$C" -E fixtures/move_ranges.lua > tmp/move-C.txt
"$B" -E fixtures/move_ranges.lua > tmp/move-main.txt
RS_LUA_LOCAL=off bin/lua-local -E fixtures/move_ranges.lua > tmp/move-off.txt
RS_LUA_LOCAL=on bin/lua-local -E fixtures/move_ranges.lua > tmp/move-on.txt
for role in main off on; do cmp tmp/move-C.txt "tmp/move-$role.txt";done
cat tmp/move-C.txt
sha256sum tmp/move-*.txt
