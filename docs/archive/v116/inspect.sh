set -e
cd "$D"
for i in base key field split;do
 nm -nS -C bin/$i |grep -E 'luaV_execute|write_slot|luaH_pset|probe_field' > logs/$i-symbols
 sym=$(nm bin/$i|awk '/luaV_execute$/{print $3;exit}')
 objdump -d --disassemble="$sym" bin/$i >logs/$i-assembly
done
cat logs/*symbols
