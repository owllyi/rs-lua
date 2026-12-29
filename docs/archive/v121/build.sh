set -e
for h in switch guard a m am;do
 git -C /lab/rs-lua worktree add -q --detach "$D/$h" ac707d4
 (cd $h
 if [[ $h = guard || $h = switch ]];then git apply ../t.patch;fi
 python3 ../edit.py "$h"
 rustfmt --edition 2024 --config skip_children=true src/core/lvm/runtime/execute.rs
 git diff --check;git diff >../$h.patch
 mkdir bin;export D=$PWD
 cargo rustc --locked --release --no-default-features --features full --bin lua -- -C linker="$PWD/../cc" -C linker-flavor=gcc -C link-arg=-fuse-ld=lld >../$h.log 2>&1
 cp target/release/lua ../bin/$h
 for s in 17 83;do cp bin/layout$s ../bin/$h$s;done) &
done
wait
