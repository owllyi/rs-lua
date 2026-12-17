#!/bin/sh
# Keep a private copy of the actual inputs so later builds cannot change the run.
set -eu
if [ "$#" != 4 ]; then
    echo "usage: $0 LIBRARY SECONDS INTERVAL NEW_DIRECTORY" >&2
    exit 2
fi
lib=$1
seconds=$2
interval=$3
dir=$4
test "$seconds" -gt 0 && test "$interval" -gt 0 || exit 2
test -f "$lib"
root=$(dirname "$0")/..
mkdir -m 700 -- "$dir"
mkdir -- "$dir/tools" "$dir/tests"
cp -- "$lib" "$dir/librs_lua.rlib"
cp -- "$root/tools/native_soak.rs" "$dir/tools/"
cp -- "$root/tests/native_soak.sh" "$dir/tests/"
(
    cd -- "$dir"
    sha256sum librs_lua.rlib tools/native_soak.rs tests/native_soak.sh >digests
    date -u >started
    status=0
    sh tests/native_soak.sh ./librs_lua.rlib "$seconds" "$interval" >run.csv 2>stderr.log || status=$?
    sha256sum run.csv >>digests
    printf '%s\n' "$status" >exit
    if [ "$status" -ne 0 ]; then
        cat stderr.log >&2
        exit "$status"
    fi
)
python3 -B "$root/tools/verify_native_soak.py" "$dir" "$seconds" "$interval"
