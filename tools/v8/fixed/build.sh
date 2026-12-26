#!/bin/bash
set -euo pipefail
test -n "$D" && test -d "$D/src" && test ! -e "$D/src/.git"
test ! -e "$D/gcc"
ln -s "$T/link.py" "$D/gcc"
export PATH="$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/gcc-ld:$PATH"
export RUSTFLAGS="-Clinker=$D/gcc -Clink-arg=-fuse-ld=lld"
for h in base cache pre; do
    git archive 544316e src | tar -xC "$D/src"
    (
        cd "$D/src"
        test ! -e .git
        if test "$h" != base; then python3 "$T/../83/change.py" "$h"; fi
        CELL="$h" cargo build --locked --release --features full --bin lua
        cp target/release/lua "$D/$h-default"
        gzip -1 "$D/$h.tar"
    )
done
