#!/bin/bash
set -eu
export PATH="$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/gcc-ld:$PATH"
cd "$D/src"
test ! -e .git
export P13_OUT="$D/$1" RUSTFLAGS="-Clinker=$D/gcc -Clink-arg=-fuse-ld=lld"
cargo build --locked --release --features full --bin lua
cp target/release/lua "$D/$1-0"
