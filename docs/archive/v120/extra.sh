set -e
(cd omni; cargo +1.100.1 build --offline --locked --release -p omnilua-cli >../omni.log 2>&1; cp target/release/omnilua ../bin/float) &
job=$!
(cd f; mkdir -p bin; export D=$PWD
cargo rustc --locked --release --no-default-features --features full --bin lua -- -C linker="$PWD/../cc" -C linker-flavor=gcc -C link-arg=-fuse-ld=lld >../f.link 2>&1
cp target/release/lua ../bin/f
for s in 17 83;do cp bin/layout$s ../bin/f$s;done)
wait $job
for t in vm_iteration vm_tail_results vm_varargs frame_batches frame_prefix vm_return vm_frame_lifetime call_switch list_gc table_writes vm_tables index_read;do bin/f -E /lab/rs-lua-12/tests/$t.lua > checks/f-$t; done
bin/f -E edge.lua
python3 -B more.py
