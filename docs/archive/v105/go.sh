set -eo pipefail
sha256sum bin/* >data/hashes
for v in bin/*;do echo $v; nm -S "$v" |grep 'luaV_execute$';done |tee data/addresses
for v in off a i ia;do
 RS_ITER=$v RS_REPORT=1 bin/switch-std -E -e 'print(42)'
 RS_ITER=$v bash check.sh switch-std switch-move base-move ia-move > logs/test-$v
done
LABEL=focus N=12 python3 -B trial.py 14 motion matrix combat spatial path small hot iter nums
python3 compare.py focus
