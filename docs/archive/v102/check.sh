set -eo pipefail
cd "$O"
for f in tests/{stdlib_numeric,library_calls,type_calls,numeric_calls,stdlib_ranges,vm_iteration,vm_reentry}.lua "$A"/fixtures/{edge,diff}.lua;do
 "$LUA_SRC/lua" -E "$f" > "$D/ref"
 for h in "$B" "$@";do "$h" -E "$f" > "$D/new";cmp "$D/ref" "$D/new";done
 echo "$f OK"
done
