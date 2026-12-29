set -eo pipefail
cd "$D"
build_variant(){
 local v=$1
 git -C "$R" worktree add -q --detach "$D/$v" 8b2cea2
 cd "$D/$v"
 python3 ../edit.py "$v"
 git diff --check
 git diff > "../$v.patch"
 cargo build --locked --release --no-default-features --features full > "../logs/$v.build" 2>&1
 cp target/release/lua "../bin/$v"
}
for v in "$@";do (build_variant "$v") & done
wait
for v in "$@";do tail -4 logs/$v.build; test -x bin/$v; done
