set -e
cd "$D"
export PYTHONPATH="$S"
python3 -B confirm.py data/focus base=bin/base repeat=bin/base both=bin/both check=bin/both --balanced --rounds 12 --cpus 2,3 --ms 35 --seed 11703
python3 -B focus_stats.py
