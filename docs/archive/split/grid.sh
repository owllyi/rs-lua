set -eo pipefail
until test -x bin/ITDYG && test -x bin/ITDYGC && test -x bin/ITDYGA; do sleep 2; done
for h in off iter all both; do
 mode=$h
 scan=''
 if [ "$h" = both ];then mode=all;scan='export SCAN=1';fi
 printf '#!/bin/sh\nunset SCAN\n%s\nexport ROUTE=%s\nexec "%s/bin/ITDYGC" "$@"\n' "$scan" "$mode" "$PWD" > bin/$h
 chmod +x bin/$h
done
sha256sum bin/* >data/binaries.sha256
for h in bin/*; do "$h" -E patterns.lua > data/test;cmp data/test data/reference; done
python3 -B split.py base repeat I T D IT ID TD ITD ITDY G ITDG ITDYG ITDYGA off iter all both
python3 -B print.py data/split
