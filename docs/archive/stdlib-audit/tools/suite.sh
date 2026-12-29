set -euo pipefail
cd "$A"
for mode in off all; do
  printf '#!/bin/sh\nexport RS_LUA_AUDIT=%s\nexec "%s/bin/lua-switch" "$@"\n' "$mode" "$A" > "bin/lua-$mode"
  chmod u+x "bin/lua-$mode"
done
sha256sum "$C" "$B" bin/lua-{static,switch,off,all} > data/binaries.sha256
suite="$R/benchmarks/lua-suite"
python3 -B "$suite/test_report.py"
python3 -B "$suite/run.py" data/suite C="$C" main="$B" repeat="$B" off="$A/bin/lua-off" on="$A/bin/lua-all" static="$A/bin/lua-static" --cpus 2,3 --rounds 10 --ms 22 --pack "$A/pack" --extra --stress
for role in C main off; do
  python3 -B "$suite/report.py" data/suite --reference "$role" > "data/suite/vs-$role.csv"
done
grep '^all,total' data/suite/vs-main.csv
