set -e
cd "$D"
python3 gc.py | tee logs/gc
python3 -B paired.py >data/paired.csv
cat data/paired.csv
python3 summary.py >logs/summary
tail -10 logs/summary
