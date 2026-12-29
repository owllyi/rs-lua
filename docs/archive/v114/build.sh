set -e
mkdir -p "$D/bin" "$D/logs" "$D/data"
cp "$R/target/release/lua" "$D/bin/base"
cp "$D/link.sh" "$D/cc"
chmod +x "$D/cc"
set -e
cd "$R"
cargo rustc --locked --release --no-default-features --features full --target-dir "$D/build" --bin lua -- -C linker="$D/cc" -C linker-flavor=gcc -C link-arg=-fuse-ld=lld >"$D/logs/build" 2>&1
cp "$D/build/release/lua" "$D/bin/control"
