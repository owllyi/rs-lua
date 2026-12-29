set -eo pipefail
v=$1
mkdir "$v"
git -C "$R" archive bfa9abc | tar -x -C "$v"
cd "$v"
for item in I:libs/builtin I:libs/lbaselib T:core/ltable T:libs/ltablib D:libs/ldblib;do
if [[ $v == *${item%:*}* ]];then f=src/${item#*:}.rs; cp "$O/$f" "$f";fi
done
if [[ $v == *Y* ]];then sed -i '/(IPairs, |l| unsafe/a\    (Type, |l| unsafe { evaluate(l, Op::Type) }),' src/libs/lbaselib.rs;fi
if [[ $v == *G* ]];then python3 ../g.py;fi
if [[ $v == *A* ]];then sed -i '/(Type, |l| unsafe/a\    (Assert, |l| unsafe { evaluate(l, Op::Assert) }),' src/libs/lbaselib.rs;fi
cargo build --release --locked --no-default-features --features full > ../$v.log 2>&1
cp target/release/lua ../bin/$v
