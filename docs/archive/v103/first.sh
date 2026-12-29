set -eo pipefail
cd "$D"
bash check.sh base i a n s ians |tee logs/check
python3 -B micro.py first base i a n s ians |tee logs/first-micro
bash suite.sh first 2,3 12 base="$B" repeat="$B" i="$D/bin/i" a="$D/bin/a" n="$D/bin/n" s="$D/bin/s" ians="$D/bin/ians"
python3 -B core.py first base
cat data/first-core.csv
