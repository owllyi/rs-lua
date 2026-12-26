#!/bin/bash
set -eu
cd "$D/src"
cargo build --locked --release --features full --lib
for name in string_cache_live emergency_intern; do
    cc -O2 -Isrc/c_api/include "tests/c/$name.c" target/release/librs_lua.a -lm -ldl -lpthread -o "$D/$name"
    "$D/$name"
done
