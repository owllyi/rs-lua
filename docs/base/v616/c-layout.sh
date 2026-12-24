#!/bin/bash
set -eu
src=$1
out=$2
tmp=$(mktemp -d)
for n in 0 32 64 96; do
    cp "$src/liblua.a" "$tmp/liblua.a"
    if [ "$n" != 0 ]; then
        printf '.text\n.space %s,0x90\n.section .note.GNU-stack,"",@progbits\n' "$n" | cc -x assembler -c -o "$tmp/pad.o" -
        ld -r -o "$tmp/lvm.o" "$tmp/pad.o" "$src/lvm.o"
        ar r "$tmp/liblua.a" "$tmp/lvm.o"
    fi
    cc -Wl,-E -o "$out/ref-$n" "$src/lua.o" "$tmp/liblua.a" -lm -ldl
done
cmp "$out/ref-0" "$src/lua"
