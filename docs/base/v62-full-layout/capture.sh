#!/bin/bash
# Use only as the linker for this isolated Cargo build with an empty work directory.
set -eu
: "${VM_WORK:?}"
printf '%s\n' "$@" > "$VM_WORK/args"
for f in "$@"; do
    case "$f" in *.o) ln "$f" "$VM_WORK/";; esac
done
exec cc "$@"
