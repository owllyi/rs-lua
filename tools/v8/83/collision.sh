#!/bin/bash
set -eu
cc -O2 -Isrc/c_api/include "$T/collision.c" "$D/src/target/release/librs_lua.a" -lm -ldl -lpthread -o "$D/collision"
"$D/collision"
