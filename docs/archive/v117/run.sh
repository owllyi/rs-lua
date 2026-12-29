set -e
cd "$D"
export PYTHONPATH="$S"
for i in base field isolated array both;do
 nm -nS -C bin/$i|grep -E 'luaV_execute|write_slot|hash_slot|probe_field' >logs/$i-symbols
 for t in vm_tail_results vm_varargs frame_batches frame_prefix vm_return vm_frame_lifetime call_switch list_gc table_writes vm_tables index_read;do bin/$i -E "$R/tests/$t.lua" >logs/$i-$t; done
 for t in table calls; do bin/$i -E $t.lua >logs/$i-$t;done
done
args=(base=bin/base field=bin/field isolated=bin/isolated array=bin/array both=bin/both repeat=bin/base --balanced --rounds 12)
python3 -B orders.py data/steps "${args[@]}" --cpus 3,2 --ms 15 --seed 11701
python3 -B analysis.py
grep -E ',(write|orders|group),' data/steps-paired.csv
python3 -B "$S/run.py" data/suite "${args[@]}" --cpus 2,3 --ms 12 --seed 11702 --extra --stress --pack "$A/pack"
python3 -B analysis.py
python3 -B show.py
