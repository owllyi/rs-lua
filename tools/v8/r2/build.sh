#!/usr/bin/env bash
set -eu
for h in "$@";do
  python3 tools/v8/r2/generate.py "$D" "$h"
  (cd "$D"; cargo build --release --locked --offline --features full --bin lua; cp target/release/lua "$h"; nm -S "$h"|grep '12luaV_execute$')
done
