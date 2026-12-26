#!/bin/bash
set -eu
export PATH="$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/gcc-ld:$PATH"
cd "$D/src"
test ! -e .git
export RUSTFLAGS="-Clinker=$D/gcc -Clink-arg=-fuse-ld=lld"
CELL=base cargo build --locked --release --features full --bin lua
python3 "$T/../83/change.py" cache
CELL=cache cargo build --locked --release --features full --bin lua
