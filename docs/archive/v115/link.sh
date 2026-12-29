#!/bin/bash
set -e
export PATH="$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/gcc-ld:$PATH"
for seed in 17 83; do
 cc "$@" -Wl,--shuffle-sections=.text.*=$seed
 prev=
 for arg; do
  if [[ "$prev" = -o ]]; then cp "$arg" "$D/bin/layout$seed"; break; fi
  prev=$arg
 done
done
exec cc "$@"
