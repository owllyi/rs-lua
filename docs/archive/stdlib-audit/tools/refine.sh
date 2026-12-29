set -euo pipefail
cd "$A"
python3 -B tools/diff.py | tee logs/diff.log
python3 -B tools/coverage.py > logs/coverage.log
python3 -B tools/recheck.py
for role in main off C; do
  python3 -B "$R/benchmarks/lua-suite/report.py" data/recheck --reference "$role" | awk -F, 'NR==1||$2=="case"' > "data/recheck/cases-vs-$role.csv"
done
wc -l data/recheck/time.csv
