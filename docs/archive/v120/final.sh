set -e
export A=$PWD/../stdlib-audit
bash gate.sh >gate.log
python3 -B count.py
python3 -B revision.py > progress3
