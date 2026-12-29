set -eo pipefail
suite="$R/benchmarks/lua-suite"
python3 -B "$suite/run.py" data/full C="$LUA_SRC/lua" base="$D/bin/base" repeat="$D/bin/base" old="$D/bin/ITD" final="$O/target/release/lua" --cpus 2,3 --rounds 10 --ms 16 --pack "$A/pack" --extra --stress
for ref in base old;do python3 -B "$suite/report.py" data/full --reference "$ref" > "data/full-$ref.csv";done
python3 -B print.py data/full
grep -E 'total,core,(final|repeat|old)|^all,(case,(combat|path|events|ast)|group,(libraries|stress)|total,extended),final' data/full-base.csv
