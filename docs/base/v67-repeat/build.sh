#!/bin/bash
set -eu
: "${LAYOUT_DIR:?}" "${COPY:?}"
test "$(realpath "$COPY")" != "$(pwd)"
for MODE in base inline; do
    export MODE
    cp src/core/ltm.rs src/core/ltable.rs "$COPY/src/core/"
    cp src/core/lvm/runtime/execute.rs "$COPY/src/core/lvm/runtime/"
    if [ "$MODE" = inline ]; then
        python3 docs/base/v66/variant.py "$COPY"
        rustfmt --edition 2024 "$COPY/src/core/ltm.rs"
        python3 docs/base/v67/variant.py "$COPY" inline
    fi
    cargo rustc --manifest-path "$COPY/Cargo.toml" --offline --release --features full --bin lua -- -Clinker-flavor=gcc -Clinker="$PWD/docs/base/v62-layout/link.sh"
    sha256sum "$CARGO_TARGET_DIR/release/lua"
    cargo clean --manifest-path "$COPY/Cargo.toml" --release
done
