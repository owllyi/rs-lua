set -e
cd "$D"
cmp bin/base bin/control
for f in bin/*; do
 sha256sum "$f"
 nm -nS "$f"|grep luaV_execute
 "$f" -E "$R/tests/vm_return.lua"
 "$f" -E "$R/tests/vm_frame_lifetime.lua"
done >logs/verify
for b in random1 balanced1 balanced2 random2; do
 args=()
 if [[ $b == balanced* ]]; then args+=(--balanced); fi
 cpu=2,3; seed=6501
 if [[ $b == *2 ]];then cpu=3,2; seed=7701;fi
 python3 -B "$S/run.py" data/$b base=bin/control repeat=bin/control a=bin/layout17 b=bin/layout83 --rounds 4 --ms 14 --cpus "$cpu" --seed "$seed" --pack "$A/pack" --extra --stress "${args[@]}"
 python3 -B "$S/report.py" data/$b >data/$b.csv
 grep '^all,total,core' data/$b.csv
done
