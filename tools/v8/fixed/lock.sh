#!/bin/bash
set -eu
mkdir "$D/locked"
ln -s "$D"/{*.map,*.tar.gz,*-default} "$D/locked/"
export D="$D/locked" PIN_TABLE=1
python3 -B "$T/pin.py"
python3 -B "$T/verify.py" > "$D/audit.txt"
