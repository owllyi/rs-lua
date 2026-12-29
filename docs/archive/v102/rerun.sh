set -eo pipefail
cd "$D"
python3 -B confirm.py
s="$R/benchmarks/lua-suite"
python3 -B "$s/run.py" data/second main="$B" repeat="$B" both="$D/bin/both" --cpus 3,2 --rounds 10 --ms 23 --pack "$A/pack" --extra --stress > logs/second
python3 -B "$s/report.py" data/second > data/second.csv
sed -e "s@data/full@data/second@;s@data/core.csv@data/second-core.csv@; /for a,b in/c\ for a,b in [('both','main'),('repeat','main')]:" core.py > second-core.py
python3 -B second-core.py
cat data/second-core.csv
