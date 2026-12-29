set -e
python3 stats.py combo combo17 combo83
python3 combine.py
grep -E '^(ta|tm|tam|t|repeat)/[^,]+,(other22|core|library|stress|motion|ast|closure),' layout.csv
