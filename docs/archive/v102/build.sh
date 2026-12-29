set -eo pipefail
cd "$1"
cargo build --release --locked --no-default-features --features full > "$D/logs/$2.log" 2>&1
cp target/release/lua "$D/bin/$2"
