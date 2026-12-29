set -eo pipefail
cd "$D"
bash build.sh an ans
bash check.sh an ans |tee logs/select-check
python3 -B micro.py select base an ans ians a n s |tee logs/select-micro
bash suite.sh select 3,2 16 base="$B" repeat="$B" an="$D/bin/an" ans="$D/bin/ans" ians="$D/bin/ians"
python3 -B core.py select base
cat data/select-core.csv
