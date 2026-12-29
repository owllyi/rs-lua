set -e
cd "$D"
for i in base call frame resume combo;do
 for t in vm_tail_results vm_varargs frame_batches frame_prefix vm_return vm_frame_lifetime call_switch list_gc;do bin/$i -E "$R/tests/$t.lua" >logs/$i-$t; done
 bin/$i -E edge.lua
done
"$LUA_SRC/lua" -E edge.lua
for b in one two;do
 cpus=2,3
 if [ "$b" = two ];then cpus=3,2;fi
 python3 -B "$S/run.py" data/$b base=bin/base call=bin/call frame=bin/frame resume=bin/resume combo=bin/combo repeat=bin/base --rounds 8 --cpus "$cpus" --ms 10 --extra --stress --pack "$A/pack"
 python3 -B "$S/report.py" data/$b >data/$b.csv
 grep '^all,total,core' data/$b.csv
done
python3 -B paired.py >data/paired.csv
cat data/paired.csv
