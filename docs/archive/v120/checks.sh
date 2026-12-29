set -e
mkdir -p checks
for h in C base i t isw tsw; do
 for m in 0 1 2;do MODE=$m bin/$h -E edge.lua > checks/$h$m; done
 if [ "$h" = C ];then continue;fi
 for name in vm_iteration vm_tail_results vm_varargs frame_batches frame_prefix vm_return vm_frame_lifetime call_switch list_gc table_writes vm_tables index_read;do MODE=2 bin/$h -E /lab/rs-lua-12/tests/$name.lua >checks/$h-$name; done
done
