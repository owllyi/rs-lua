#!/usr/bin/env bash
# Usage: VG_ROOT=... bash tools/v5_loop_ir.sh lua-source-dir v5-lua loader
set -euo pipefail
ref=$1
candidate=$2
loader=$3
export VALGRIND_LIB="$VG_ROOT/libexec/valgrind"
dir=$(mktemp -d)
trap 'rm -f "$dir"/{loop.lua,loop.luac,profile,log}; rmdir "$dir"' EXIT
echo 'case,host,n,Ir'
for name in empty move int float array; do
  init=0
  case $name in
    empty) body='' ;;
    move) body='x=i' ;;
    int) body='x=x+i' ;;
    float) init=0.5; body='x=x+i' ;;
    array) body='x=x+t[i]' ;;
  esac
  expected="${body:+n*(n+1)//2+}$init"
  if [[ $name == move ]]; then expected=n; fi
  cat >"$dir/loop.lua" <<LUA
local n=tonumber(arg[1])
local t={}
for j=1,32768 do t[j]=j end
local x=$init
for i=1,n do $body end
assert(x==$expected)
LUA
  "$ref/luac" -s -o "$dir/loop.luac" "$dir/loop.lua"
  for host in C V5; do
    exe=$ref/lua
    if [[ $host == V5 ]]; then exe=$candidate; fi
    for n in 10000 20000 30000; do
      "$VG_ROOT/bin/valgrind.bin" --extra-debuginfo-path="$VG_ROOT" --tool=callgrind \
        --callgrind-out-file="$dir/profile" --log-file="$dir/log" \
        "$loader" --library-path "$VG_ROOT/lib/x86_64-linux-gnu" "$exe" -E "$dir/loop.luac" "$n"
      ir=$(awk '/^summary:/ {print $2}' "$dir/profile")
      [[ $ir =~ ^[0-9]+$ ]]
      echo "$name,$host,$n,$ir"
    done
  done
done
