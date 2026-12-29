set -e
for i in base field isolated;do
 sym=$(nm bin/$i|awk '/write_slot/{print $3;exit}')
 objdump -d --no-show-raw-insn --disassemble="$sym" bin/$i >logs/$i-slot
 sed -En '/^[ ]*[0-9a-f]+:/ {s/^[ ]*[0-9a-f]+:[[:space:]]*//;s/[0-9a-f]+ <[^>]*>/ADDR/g;s/0x[0-9a-f]+\(%rip\).*/RIP/;p;}' logs/$i-slot >logs/$i-normal
done
diff -u logs/base-normal logs/isolated-normal >logs/diff || true
