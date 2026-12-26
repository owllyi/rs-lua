#!/usr/bin/env bash
# From repository root. C and VG must be absolute paths. Supply VALGRIND_LIB if needed.
set -euo pipefail
: "${C:?official lua 5.5.1}" "${VG:?valgrind}"
D=$(mktemp -d)
echo "$D"
T="$PWD/tools/v8/r0"
git archive 79da01f | tar -xC "$D"
(
 cd "$D"
 cargo build --release --locked --offline --features full --bin lua
 cp target/release/lua base
 python3 "$T/instrument.py"
 cargo build --release --locked --offline --features full --bin lua
)
for REPS in 2 4
do
 export REPS
 python3 "$T/measure.py" "$D" "$C" > "$D/o$REPS.csv"
 python3 "$T/measure.py" "$D" "$C" "$VG" > "$D/f$REPS.csv"
done
python3 "$T/result.py" "$D" > "$D/summary.csv"
