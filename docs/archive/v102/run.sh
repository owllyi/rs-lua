set -eo pipefail
for f in "$LUA_SRC/lua" "$B" "$D"/bin/{math,text,binary,both};do "$f" -E tests/stdlib_strings.lua; "$f" -E "$D/precision.lua" | cmp "$D/data/precision.tsv" -; done
bash "$P/check.sh" "$D"/bin/{math,text,binary,both} > "$D/logs/diff"
cd "$D"
python3 -B micro.py
python3 -B "$R/benchmarks/lua-suite/run.py" data/full main="$B" repeat="$B" lean="$D/bin/lean" math="$D/bin/math" both="$D/bin/both" --cpus 2,3 --rounds 10 --ms 14 --pack "$A/pack" --extra --stress > logs/full
for ref in main lean math; do python3 -B "$R/benchmarks/lua-suite/report.py" data/full --reference "$ref" > data/vs-$ref.csv; done
python3 -B core.py
bash "$P/validate.sh"
