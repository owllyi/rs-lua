set -eo pipefail
for v in base a ia d ad; do
 src=$V; if [ "$v" == ia ];then src=$U;fi
 cmp bin/$v-orig "$src/bin/$v"
done
sha256sum bin/* >data/hashes
for f in bin/*; do echo "$f"; nm -S "$f"|grep 'luaV_execute$'; readelf -SW "$f"|grep -E '\.vm(loop|cold|hot)' || true; done > data/addresses
bash check.sh $(ls bin) |tee logs/check
LABEL=probe N=10 python3 -B trial.py 10 motion matrix combat hot iter join
python3 compare.py probe
