set -e
cd "$D"
roles=()
for i in base key field split meta mem call frame resume combo; do
 roles+=("$i=bin/$i")
 for t in vm_tail_results vm_varargs frame_batches frame_prefix vm_return vm_frame_lifetime call_switch list_gc table_writes vm_tables index_read;do bin/$i -E "$R/tests/$t.lua" >logs/$i-$t; done
 for t in table calls; do bin/$i -E $t.lua >logs/$i-$t;done
done
python3 -B "$S/run.py" data/suite "${roles[@]}" repeat=bin/base C="$LUA_SRC/lua" --balanced --rounds 12 --ms 12 --cpus 2,3 --seed 11506 --pack "$A/pack" --extra --stress
python3 -B "$S/report.py" data/suite >data/suite.csv
grep '^all,total,core' data/suite.csv
