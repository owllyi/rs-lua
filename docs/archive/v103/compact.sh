set -eo pipefail
cd "$D"
bash build.sh d ad
bash check.sh d ad |tee logs/compact-check
python3 -B micro.py compact base a d ad an |tee logs/compact-micro
bash suite.sh compact 2,3 15 base="$B" repeat="$B" a="$D/bin/a" d="$D/bin/d" ad="$D/bin/ad"
python3 -B core.py compact base
cat data/compact-core.csv
