set -eo pipefail
mkdir lean
git -C "$R" archive f7bd007|tar -x -C lean
cp "$O/src/libs/lmathlib.rs" lean/src/libs/
sed '/^    (GetMetatable, |l| unsafe/,$d' "$O/src/libs/lbaselib.rs" > lean/src/libs/lbaselib.rs
echo '];' >> lean/src/libs/lbaselib.rs
bash build.sh "$D/lean" lean
