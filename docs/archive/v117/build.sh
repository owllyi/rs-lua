set -e
for i in isolated array both;do (
cd "$i"
python3 ../make.py "$i"
rustfmt --edition 2024 --config skip_children=true src/core/ltable.rs
git diff --check; git diff >../$i.patch
cargo build --locked --release --no-default-features --features full --bin lua >../logs/$i 2>&1
cp target/release/lua ../bin/$i
) & done
wait
tail logs/{both,array,isolated}
