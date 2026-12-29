set -eo pipefail
cd "$D"
s="$R/benchmarks/lua-suite"
python3 -B "$s/run.py" data/full main="$B" repeat="$B" base="$D/bin/base" combo="$D/bin/combo" C="$LUA_SRC/lua" --cpus 2,3 --rounds 10 --ms 16 --pack "$A/pack" --extra --stress
for x in main base; do python3 -B "$s/report.py" data/full --reference "$x" >data/vs-$x.csv; done
grep -E 'total,core,(base|combo|repeat)|^all,(total,extended|group,libraries),(base|combo|repeat)' data/vs-main.csv
