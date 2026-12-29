set -e
cd "$D"
export PYTHONPATH="$S"
python3 -B orders.py data/steps base=bin/base repeat=bin/base field=bin/field check=bin/field key=bin/key C="$LUA_SRC/lua" --balanced --rounds 12 --cpus 3,2 --ms 16 --seed 11602
python3 -B "$S/report.py" data/steps >data/steps.csv
