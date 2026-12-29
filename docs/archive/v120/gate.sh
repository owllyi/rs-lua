set -e
for h in C base i t ri rt f;do
 for script in edge extra;do
 bin/$h -E "$script.lua" >checks/$h-$script
 cmp checks/C-$script checks/$h-$script
 done
 if test $h != C;then
 for name in vm_iteration vm_tail_results vm_varargs frame_batches frame_prefix vm_return vm_frame_lifetime call_switch list_gc table_writes vm_tables index_read; do
 bin/$h -E base/tests/$name.lua >checks/$h-$name
 done
 fi
 echo "$h OK"
done
for h in isw tsw;do for m in 0 1 2;do MODE=$m bin/$h -E extra.lua > checks/$h$m-extra;cmp checks/C-extra checks/$h$m-extra;done;done
