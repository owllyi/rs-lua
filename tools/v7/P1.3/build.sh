#!/usr/bin/env bash
# D must be a fresh absolute scratch path. Run from the repository root.
set -eu
test ! -e "$D"
mkdir -p "$D/src"
t="$PWD/tools/v7/P1.3"
file=src/core/lvm/runtime/execute.rs
git archive c4d1338 | tar -xC "$D/src"
cp "$D/src/$file" "$D/orig"
ln -s "$t/link.py" "$D/gcc"
export PATH="$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/gcc-ld:$PATH"
cd "$D/src"
for i in 00 10 01 11; do
    python3 "$t/variant.py" "$i" <"$D/orig" >"$file"
    export P13_OUT="$D/$i" RUSTFLAGS="-Clinker=$D/gcc -Clink-arg=-fuse-ld=lld"
    cargo build --locked --release --features full --bin lua
    cp target/release/lua "$D/$i-0"
    test -x "$D/$i-7131" && test -x "$D/$i-7132"
done
