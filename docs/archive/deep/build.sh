set -e
. ../env.sh
git clone -q ../step8/src engine
cd engine
python3 ../../step8/edit.py
python3 ../patch.py
cargo +1.100.1 build --offline --release --locked -p omnilua-cli > ../build.log 2>&1
cp target/release/omnilua ../bin/lab
