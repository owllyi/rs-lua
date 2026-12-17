#!/bin/sh
# Linux. Run after cargo build --release --features c-api --bin lua.
# The same .so is loaded into both CLIs and into the test executable.
set -eu
test "$(uname -s)" = Linux || { echo "native_ffi requires Linux" >&2; exit 1; }
cd "$(dirname "$0")/.."
: "${LUA_SRC:?set LUA_SRC to the built upstream Lua 5.5.1 src directory}"
export RS_LUA_FFI_REFERENCE="$LUA_SRC/lua"
export RS_LUA_FFI_CANDIDATE="${1:-target/release/lua}"
test -x "$RS_LUA_FFI_REFERENCE"
test -x "$RS_LUA_FFI_CANDIDATE"
cargo test --locked --features rust-api,c-api --test native_ffi -- --nocapture
