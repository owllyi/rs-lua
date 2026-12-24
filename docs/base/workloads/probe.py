"""Outside the portable suite. Requires the V6.5 FOLD diagnostic interpreter."""
import csv,sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[3]/"benchmarks/lua-suite"))
from run import LIBS,invoke
root=Path(__file__).parent
with (root/"results/time.csv").open() as f:
    counts={r["case"]:(int(r["reps"]),r["warm"],r["checksum"]) for r in csv.DictReader(f)}
print("case,reps,batches")
for case,(n,warm,value) in counts.items():
    lib=None
    if case in LIBS:
        lib,=Path(sys.argv[2]).glob(LIBS[case])
    check,_,stderr=invoke(Path(sys.argv[1]).resolve(),case,n,lib)
    if check!=(warm,value) or any(line!="FOLD" for line in stderr.splitlines()):
        raise ValueError(case)
    print(case,n,len(stderr.splitlines()),sep=",")
