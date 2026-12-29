set -eo pipefail
cp "$O/target/release/lua" bin/final
for h in zero i3 i4 i5 i5scan; do
 case "$h" in
 zero) r=zero;;
 i3) r=iter;;
 i4) r=type;;
 *) r=all;;
 esac
 scan=''
 if [ "$h" = i5scan ];then scan='export SCAN=1';fi
 printf '#!/bin/sh\nunset SCAN\n%s\nexport ROUTE=%s\nexec "%s/bin/matched" "$@"\n' "$scan" "$r" "$PWD" > bin/$h
 chmod +x bin/$h
 bin/$h -E patterns.lua >data/test
 cmp data/test data/reference
 bin/$h -E regression.lua
done
sha256sum bin/* > data/final.sha256
sed -e 's@data/split@data/focus@' -e "s/'12'/'20'/;s/'20'\]/'35'\]/" split.py > focus.py
python3 -B focus.py base repeat ITD final zero i3 i4 i5 i5scan
python3 -B print.py data/focus
