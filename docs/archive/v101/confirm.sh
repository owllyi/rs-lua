set -eo pipefail
s="$R/benchmarks/lua-suite"
bash check.sh "$D/bin/lean"
python3 -B isolate.py
python3 -B "$s/report.py" data/isolate >data/isolate.csv
grep '^all,case' data/isolate.csv
python3 -B "$s/run.py" data/confirm main="$B" repeat="$B" combo="$D/bin/combo" lean="$D/bin/lean" --cpus 2,3 --rounds 10 --ms 15 --pack "$A/pack" --extra --stress
python3 -B "$s/report.py" data/confirm >data/confirm.csv
grep -E 'total,core|^all,(total,extended|group,libraries|case,(motion|objects|template|middleclass|parseini))' data/confirm.csv
sed -e 's@data/full@data/confirm@;s@data/core.csv@data/confirm-core.csv@;s@base@lean@g' core.py > confirm-core.py
python3 -B confirm-core.py
cat data/confirm-core.csv
