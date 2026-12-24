#!/bin/bash
set -eu
: "${LAYOUT_DIR:?}" "${MODE:?}"
for pad in 0 16 32 48; do
    out="$LAYOUT_DIR/$MODE$pad"
    cat >"$out.ld" <<EOS
SECTIONS {
  .vmtest ALIGN(4096) : {
    . += $pad;
    *(.text.*12luaV_execute)
    . = ALIGN(4096);
  }
} INSERT BEFORE .text;
EOS
    cc "$@" -Wl,-T,"$out.ld" -o "$out"
    gzip "$out"
done
exec cc "$@"
