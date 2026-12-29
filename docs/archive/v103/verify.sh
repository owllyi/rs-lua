set -e
cd "$D"
for v in a d ad;do
 (bash validate.sh "$v" > "logs/$v-verified" 2>&1) &
done
wait
for v in a d ad; do echo "$v";tail -6 "logs/$v-verified"; done
