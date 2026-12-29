set -eo pipefail
for role in switch ia base; do
 (export role
 cd "$D/$role"
 cargo rustc --release --locked --no-default-features --features full --bin lua -- -C linker="$D/pair-cc" > "$D/logs/$role" 2>&1
 cp target/release/lua "$D/bin/$role-std") &
done
wait
for r in switch ia base;do tail -4 logs/$r;done
