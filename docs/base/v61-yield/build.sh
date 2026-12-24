set -e
for mode in full rust-api; do
(cd /tmp/v61host; cargo build --release --offline --locked --no-default-features --features $mode --lib >buildlog 2>&1)
rustc --edition=2024 -Cpanic=abort -Copt-level=3 -Clto=thin -Ccodegen-units=1 -Clink-arg=-Wl,--export-dynamic --extern rs_lua=/tmp/v61host/target/release/librs_lua.rlib host.rs -o /tmp/v61host/$mode
/tmp/v61host/$mode native 10000
done
