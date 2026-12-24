"""Within each round, compare medians of four contained and four straddling positions."""
from pathlib import Path
from statistics import median
import csv,sys
rows=list(csv.DictReader((Path(__file__).parent/"times.csv").open()))
d={(r["cpu"],int(r["round"]),r["case"],r["host"]):float(r["ms"]) for r in rows}
assert len(rows)==len(d)==648
w=csv.writer(sys.stdout,lineterminator="\n")
w.writerow("case cpu median_ratio wins rounds".split())
for case in ("p01","p06","xor"):
    for cpu in ("2","3","all"):
        def group(c,i,start):
            return median(d[c,i,case,f"x0t{t}"] for t in range(start,start+32,8))
        v=[group(c,i,32)/group(c,i,0) for c in ("2","3") if cpu in (c,"all") for i in range(12)]
        w.writerow([case,cpu,round(median(v),4),sum(k<1 for k in v),len(v)])
