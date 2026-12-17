#!/usr/bin/env bash
set -euo pipefail
flags=()
runner=()
case "${1:-}" in
  valgrind)
    runner=(valgrind --error-exitcode=99 --leak-check=full --errors-for-leak-kinds=definite,indirect)
    ;;
  sanitizer)
    # build.rs accepts an executable as CC and does not consume CFLAGS.
    flags=(-fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer -no-pie)
    export ASAN_OPTIONS=detect_leaks=1 UBSAN_OPTIONS=halt_on_error=1:print_stacktrace=1
    ;;
  *) echo "usage: $0 valgrind|sanitizer" >&2; exit 2 ;;
esac
dir="$PWD/target/ci-$1"
mkdir -p "$dir"
if [[ $1 == sanitizer ]]; then
  export CC="$dir/cc"
  printf '#!/bin/bash\nexec gcc %s "$@"\n' "${flags[*]}" > "$CC"
  chmod +x "$CC"
fi
cargo build --release --lib --no-default-features --features c-api --locked --target-dir "$dir"
for host in h01 y_unwind buffer_gc emergency; do
  gcc -std=c11 -g -O1 -Isrc/c_api/include "${flags[@]}" "tests/c/$host.c" "$dir/release/librs_lua.a" \
    -Wl,--export-dynamic -ldl -lm -lpthread -o "$dir/$host"
  "${runner[@]}" "$dir/$host"
done
