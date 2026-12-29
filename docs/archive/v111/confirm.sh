set -e
cd "$D"
python3 -B "$S/run.py" data/confirm base=bin/base call=bin/call key=bin/key repeat=bin/base --rounds 8 --cpus 2,3 --ms 25 --extra --stress --pack "$A/pack"
python3 -B "$S/report.py" data/confirm >data/confirm.csv
sed -e "s/\['one','two'\]/['confirm']/" -e 's/range(4)/range(2)/' -e 's/range(32)/range(16)/' -e 's/,meta=.*$/)/' paired.py >check.py
python3 -B check.py >data/check.csv
cat data/check.csv
grep -E '^all,case,(template|middleclass|combat|pool|objects|closure|orders|matrix),' data/confirm.csv
