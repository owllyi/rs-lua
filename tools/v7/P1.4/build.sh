#!/usr/bin/env bash
# Run from c379b3c or later. D must be a fresh absolute directory.
set -eu
test ! -e "$D"
mkdir -p "$D/src"
t="$PWD/tools/v7/P1.4"
git archive c379b3c | tar -xC "$D/src"
ln -s "$PWD/tools/v7/P1.3/link.py" "$D/gcc"
export PATH="$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/gcc-ld:$PATH"
cd "$D/src"
for i in original compact original-count compact-count; do
    python3 "$t/change.py" "$i"
    export P13_OUT="$D/$i" RUSTFLAGS="-Clinker=$D/gcc -Clink-arg=-fuse-ld=lld"
    cargo build --locked --release --features full --bin lua
    cp target/release/lua "$D/$i-0"
done
