set -eo pipefail
cd "$D"
"$LUA_SRC/lua" -E compare.lua >ref2
for h in "$B" bin/{math,binary,text,both}; do
 "$h" -E compare.lua >new2
 cmp ref2 new2 && echo "$h OK" || diff -U0 ref2 new2 | head -20
done
wc -l ref2
