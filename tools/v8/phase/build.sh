#!/bin/bash
set -euo pipefail
mkdir "$D/src" "$D/isolated"
git archive 544316e | tar -xC "$D/src"
ln -s "$PWD/tools/v8/layout/isolated.py" "$D/isolated/gcc"
cd "$D/src"
export PATH="$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/gcc-ld:$PATH"
export RUSTFLAGS="-Clinker=$D/isolated/gcc -Clink-arg=-fuse-ld=lld -Cllvm-args=-align-all-nofallthru-blocks=4"
V8_FOUR_PHASES=1 cargo build --locked --release --features full --bin lua
