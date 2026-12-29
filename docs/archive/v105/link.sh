#!/bin/bash
set -e
cc "$@"
prev=
for arg in "$@"; do
 if [[ "$prev" == -o && "$arg" == */deps/lua-* ]];then
  cc "$@" -Wl,--symbol-ordering-file="$D/order" -o "$D/bin/$role-move"
 fi
 prev=$arg
done
