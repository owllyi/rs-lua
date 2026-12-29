set -eo pipefail
cd "$D"
v=$1
bash suite.sh confirm 3,2 16 base="$B" repeat="$B" C="$C" "$v=$D/bin/$v" d="$D/bin/d" a="$D/bin/a"
python3 -B core.py confirm base
python3 -B "$S/report.py" data/confirm --reference C > data/confirm-C.csv
cat data/confirm-core.csv
