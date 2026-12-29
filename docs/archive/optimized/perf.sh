set -eo pipefail
export OPT=$PWD/target/release/lua
sha256sum "$B" "$OPT" "$LUA_SRC/lua" > "$D/bin.sha256"
python3 -B benchmarks/lua-suite/run.py "$D/data/suite" C="$LUA_SRC/lua" base="$B" repeat="$B" opt="$OPT" --cpus 2,3 --rounds 10 --ms 16 --pack "$A/pack" --extra --stress
python3 -B benchmarks/lua-suite/report.py "$D/data/suite" --reference base > "$D/data/report.csv"
grep -E 'total,core,(opt|repeat)|^all,(case,(template|path|combat|events|ast)|group,(libraries|stress)),opt' "$D/data/report.csv"
cd "$D"
PYTHONPATH="$A/tools" python3 -B micro.py >micro.log
python3 -B "$A/tools/micro_report.py"
grep ',all,' data/micro/summary.csv | cut -d, -f1,8,9
