set -eo pipefail
bash focus.sh > focus.log
python3 -B compare.py | tee effects.log
mkdir tmp
B="$D/bin/base" OPT="$D/bin/final" PYTHONPATH="$A/tools" python3 -B ../optimized/micro.py >micro.log
python3 -B "$A/tools/micro_report.py"
grep ',all,' data/micro/summary.csv |cut -d, -f1,8,9
