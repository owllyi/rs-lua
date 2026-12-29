set -eo pipefail
cd "$D"
git -C ia apply -R --check "$D/ia.patch"
git -C "$R" apply --check "$D/ia.patch"
sha256sum bin/{base,a,i,ia} > data/hashes
bash suite.sh joint 3,2 14 base="$D/bin/base" repeat="$D/bin/base" i="$D/bin/i" a="$D/bin/a" ia="$D/bin/ia"
python3 -B micro.py iter base a i ia |tee logs/micro
bash suite.sh second 2,3 17 base="$D/bin/base" ia="$D/bin/ia" a="$D/bin/a" repeat="$D/bin/base"
bash validate.sh ia |tee logs/ia-verified
