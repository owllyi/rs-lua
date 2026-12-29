set -e
cd "$D"
for f in base/bin/* field/bin/*; do
 sha256sum "$f"
 nm -nS "$f"|grep luaV_execute
 for t in table_writes vm_tables index_read vm_return vm_frame_lifetime call_switch list_gc;do "$f" -E "$R/tests/$t.lua";done
 "$f" -E edge.lua
done >logs/verify
"$LUA_SRC/lua" -E edge.lua
for j in 1 2;do
 layouts="default layout17 layout83"; cpu=2,3
 if [ "$j" = 2 ]; then layouts="layout83 layout17 default"; cpu=3,2;fi
 for k in $layouts; do
  out=data/$k-$j
  python3 -B "$S/run.py" "$out" base=base/bin/$k repeat=base/bin/$k field=field/bin/$k check=field/bin/$k --balanced --rounds 4 --ms 12 --cpus "$cpu" --seed "$((9100+j))" --pack "$A/pack" --extra --stress
  python3 -B "$S/report.py" "$out" >"$out.csv"
  echo "$out"
 done
done
