set -eo pipefail
for role in base ia a d ad;do
 (export role
 cd "$role"
 cargo rustc --release --locked --no-default-features --features full --bin lua -- -C linker="$D/anchor-cc" > "$D/logs/anchor-$role" 2>&1
 cmp target/release/lua "$D/bin/$role-orig") &
done
wait
for r in base ia a d ad; do tail -3 logs/anchor-$r; test -x bin/$r-anchor; done
