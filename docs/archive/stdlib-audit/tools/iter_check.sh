set -euo pipefail
cd "$A/lab"
export RS_LUA_AUDIT=iter
python3 -uB tools/official.py "$LUA_TESTS" "$A/bin/host-C" "$A/bin/host-switch" > "$A/logs/official-iter.log" 2>&1
test "$(grep -c ' PASS\.' "$A/logs/official-iter.log")" -eq 29
cd "$A"
"$A/bin/lua-iter" -E fixtures/diff.lua > "$A/tmp/diff-iter.tsv"
cmp "$A/tmp/diff-iter.tsv" data/diff-C.tsv
"$A/bin/lua-iter" -E fixtures/edge.lua > "$A/tmp/edge-iter.stdout"
cmp "$A/tmp/edge-iter.stdout" logs/edge-C.lua.stdout
sha256sum "$A/tmp/diff-iter.tsv" "$A/tmp/edge-iter.stdout"
