set -e
for i in base field;do (
export D=$PWD/$i
mkdir -p "$D/bin"
cp link.sh "$D/cc"
chmod +x "$D/cc"
cd "$D"
cargo rustc --locked --release --no-default-features --features full --bin lua -- -C linker="$D/cc" -C linker-flavor=gcc -C link-arg=-fuse-ld=lld >../logs/$i 2>&1
cp target/release/lua bin/default
) & done
wait
sha256sum */bin/*
