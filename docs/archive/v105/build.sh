set -eo pipefail
for role in switch ia base; do
 (export role
 git -C "$R" worktree add --detach -q "$D/$role" 8b2cea2
 cd "$D/$role"
 if [[ $role != base ]];then git apply "$D/ia.patch";fi
 if [[ $role == switch ]];then
 python3 "$D/edit.py"
 rustfmt --edition 2024 src/libs/lbaselib.rs
 git diff > "$D/switch.patch"
 fi
 cargo rustc --release --locked --no-default-features --features full --bin lua -- -C linker="$D/pair-cc" > "$D/logs/$role" 2>&1
 cp target/release/lua "$D/bin/$role-std") &
done
wait
for r in switch ia base;do tail -4 logs/$r;done
