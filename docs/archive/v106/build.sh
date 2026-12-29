set -eo pipefail
for role in base ia a d ad;do
 (export role
 git -C "$R" worktree add -q --detach "$D/$role" 8b2cea2
 cd "$role"
 if [[ "$role" != base ]];then git apply "$D/$role.patch";fi
 cargo rustc --release --locked --no-default-features --features full --bin lua -- -C linker="$D/layout-cc" > "$D/logs/$role" 2>&1
 cp target/release/lua "$D/bin/$role-orig") &
done
wait
for r in base ia a d ad; do tail -3 logs/$r; test -x bin/$r-split; done
