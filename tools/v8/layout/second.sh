#!/bin/bash
set -eu
git archive 544316e src | tar -xC "$D/src"
mkdir "$D/isolated"
ln -s "$T/isolated.py" "$D/isolated/gcc"
cd "$D/src"
test ! -e .git
cargo clean --target-dir "$D/src/target"
export PATH="$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/gcc-ld:$PATH"
RUSTFLAGS="-Clinker=$D/isolated/gcc -Clink-arg=-fuse-ld=lld" cargo build --locked --release --features full --bin lua
