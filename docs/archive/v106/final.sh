set -eo pipefail
for r in base ia a d ad;do cmp "$r/target/release/lua" "bin/$r-orig";done
for f in bin/*anchor;do echo "$f"; nm -S "$f"|grep 'luaV_execute$';done|tee -a data/addresses
sha256sum bin/* > data/final-hashes
bash check.sh $(ls bin|grep anchor) |tee logs/check-anchor
bash full.sh full 3,2 12 base-page base-split ia-split base-anchor ia-anchor a-anchor ad-anchor
