set -euo pipefail
cd "$A"
printf '#!/bin/sh\nexport RS_LUA_AUDIT=iter\nexec "%s/bin/lua-switch" "$@"\n' "$A" > bin/lua-iter
chmod u+x bin/lua-iter
sha256sum bin/lua-{local,iter,switch} > data/diagnostic.sha256
suite="$R/benchmarks/lua-suite"
python3 -B "$suite/run.py" data/confirm off="$A/bin/lua-off" again="$A/bin/lua-off" iter="$A/bin/lua-iter" on="$A/bin/lua-all" --cpus 2,3 --rounds 20 --ms 28
for role in off iter; do
  python3 -B "$suite/report.py" data/confirm --reference "$role" > "data/confirm/vs-$role.csv"
done
grep ',total,core,' data/confirm/vs-off.csv
