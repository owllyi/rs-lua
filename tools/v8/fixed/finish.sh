#!/bin/bash
set -eu
export V83_LAYOUTS=0,32,default
s=tools/v8/83
python3 -B "$s/focus.py" "$D" "$C" > "$D/focus.csv"
python3 -B "$s/analyze.py" "$D" > "$D/paired.csv"
python3 -B "$s/retest.py" "$D" "$PACK" "$C" --locked > "$D/long.csv"
python3 -B "$s/long.py" "$D" > "$D/details"
