set -eo pipefail
(cd a; cargo build --release --locked --no-default-features --features full)
cmp a/target/release/lua "$V/bin/a"
cp a/target/release/lua bin/a
sha256sum bin/a bin/base >data/hashes
bash check.sh a |tee logs/check
bash suite.sh final 2,3 18 base="$D/bin/base" repeat="$D/bin/base" a="$D/bin/a"
python3 -B core.py final base
cat data/final-core.csv
bash validate.sh a
