set -e
cd "$D"
for i in base key call meta mem; do
 for mode in incremental generational; do bin/$i -E "$R/tests/gc_short_tables.lua" "$mode" record >logs/$i-$mode; done
 for t in table_writes vm_tables index_read vm_return vm_frame_lifetime call_switch list_gc; do
  bin/$i -E "$R/tests/$t.lua" > logs/$i-$t 2>&1 || { cat logs/$i-$t; exit 1; }
 done
done
for batch in one two; do
 cpu=2,3
 if [ "$batch" = two ];then cpu=3,2;fi
 python3 -B "$S/run.py" data/$batch base=bin/base key=bin/key call=bin/call meta=bin/meta mem=bin/mem repeat=bin/base --rounds 8 --cpus "$cpu" --ms 10 --stress --extra --pack "$A/pack" >logs/$batch
 python3 -B "$S/report.py" data/$batch >data/$batch.csv
 grep '^all,total' data/$batch.csv
 python3 -B core.py $batch base
done
