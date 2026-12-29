set -eo pipefail
out=$1;cpu=$2;ms=$3;shift 3
args=(base="$D/bin/base-orig" repeat="$D/bin/base-orig")
for v in "$@";do args+=("$v=$D/bin/$v");done
bash suite.sh "$out" "$cpu" "$ms" "${args[@]}"
for ref in base base-page base-split base-anchor;do
 if grep -q "\"$ref\"" data/$out/meta.json;then
 python3 -B "$S/report.py" data/$out --reference "$ref" > data/$out-$ref.csv
 python3 -B core.py "$out" "$ref"
 mv data/$out-core.csv data/$out-$ref-core.csv
 fi
done
