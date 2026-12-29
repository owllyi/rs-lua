set -eo pipefail
cd "$D"
for f in edges.lua "$R"/tests/{stdlib_numeric,stdlib_strings,stdlib_ranges,vm_string_boundaries,vm_iteration,vm_reentry,numeric_calls,library_calls}.lua "$A"/fixtures/{edge,diff}.lua;do
 "$C" -E "$f" > ref
 for v in "$@"; do bin/"$v" -E "$f" > new; cmp ref new; done
 echo "$f OK"
done
