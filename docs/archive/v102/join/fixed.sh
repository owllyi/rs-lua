set -e
for h in main both;do dir=$R; if [ "$h" = both ];then dir=$O;fi
cc -O2 -I"$R/src/c_api/include" host.c "$dir/target/release/librs_lua.a" -ldl -lm -lpthread -o "$h"
done
python3 -B fixed.py
