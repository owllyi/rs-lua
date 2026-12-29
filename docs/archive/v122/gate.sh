set -e
mkdir -p checks
for h in C base t ta tm tam;do
 for test in edge extra precision;do
 MODE=2 bin/$h -E $test.lua >checks/$h-$test
 cmp checks/C-$test checks/$h-$test
 done
 if [ "$h" != C ];then
 for test in vm_arith vm_arith_matrix numeric_paths numeric_calls stdlib_numeric vm_tail_results vm_varargs frame_batches vm_return call_switch list_gc;do
 MODE=2 bin/$h -E ta/tests/$test.lua >checks/$h-$test
 done
 fi
 echo "$h OK"
done
