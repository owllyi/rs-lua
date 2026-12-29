set -eu
for i in {1..120}; do
  if test -s data/suite/vs-off.csv && grep -q '^all,total' data/suite/vs-off.csv; then break; fi
  sleep 2
done
test -s data/suite/vs-off.csv
python3 -uB tools/micro.py > logs/micro.log 2>&1 || { tail -6 logs/micro.log; exit 1; }
python3 -B tools/micro_report.py
tail -5 logs/micro.log
