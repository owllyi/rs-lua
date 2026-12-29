set -e
cd "$D"
for i in base key split field;do
 for t in table_writes vm_tables index_read vm_return vm_frame_lifetime call_switch list_gc;do bin/$i -E "$R/tests/$t.lua" >logs/$i-$t; done
 bin/$i -E edge.lua
done
"$LUA_SRC/lua" -E edge.lua
for b in one two;do
 cpus=2,3
 if [ "$b" = two ];then cpus=3,2;fi
 python3 -B "$S/run.py" data/$b base=bin/base key=bin/key split=bin/split field=bin/field repeat=bin/base --rounds 8 --cpus "$cpus" --ms 12 --extra --stress --pack "$A/pack"
 python3 -B "$S/report.py" data/$b >data/$b.csv
 grep '^all,total,core' data/$b.csv
done
python3 -B paired.py >data/paired.csv
cat data/paired.csv
