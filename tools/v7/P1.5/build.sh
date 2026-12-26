#!/usr/bin/env bash
set -eu
test ! -e "$D"
mkdir -p "$D/src"
t="$PWD/tools/v7"
git archive 8b27efb | tar -xC "$D/src"
ln -s "$t/P1.3/link.py" "$D/gcc"
export PATH="$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/gcc-ld:$PATH"
cd "$D/src"
file=src/core/lvm/runtime/execute.rs
python3 "$t/P1.3/variant.py" 11 < "$file" > "$D/exec"
cp "$D/exec" "$file"
python3 "$t/P1.4/change.py" compact
export P13_OUT="$D/both" RUSTFLAGS="-Clinker=$D/gcc -Clink-arg=-fuse-ld=lld"
cargo build --locked --release --features full --bin lua
cp target/release/lua "$D/both-0"
