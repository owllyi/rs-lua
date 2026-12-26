#!/usr/bin/env bash
# Independent uninstrumented static library of the candidate.
set -eu
t="$PWD/tools/v7/P1.4"
mkdir "$D/abi"
git archive c379b3c | tar -xC "$D/abi"
cd "$D/abi"
python3 "$t/change.py" compact
cargo build --locked --release --features full --lib
for name in emergency_table emergency_key table_storage table_order gcweak; do
    cc -O2 -Isrc/c_api/include "tests/c/$name.c" target/release/librs_lua.a -lm -ldl -lpthread -o "$D/$name"
    "$D/$name"
done
