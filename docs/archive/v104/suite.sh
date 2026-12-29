set -e
cd "$D"
out=$1;cpu=$2;ms=$3;shift 3
python3 -B "$S/run.py" data/$out "$@" --rounds 10 --cpus "$cpu" --ms "$ms" --extra --stress --pack "$A/pack" > logs/$out
python3 -B "$S/report.py" data/$out > data/$out.csv
grep '^all,total' data/$out.csv
