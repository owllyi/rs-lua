set -e
cd "$D"
PYTHONPATH="$S" python3 -B focus.py data/focus base=bin/base call=bin/call frame=bin/frame resume=bin/resume combo=bin/combo repeat=bin/base --rounds 10 --cpus 3,2 --ms 20
python3 -B "$S/report.py" data/focus >data/focus.csv
grep ^all,case data/focus.csv
