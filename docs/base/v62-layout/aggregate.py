"""Pool matched ratios over four equally weighted layouts."""
from pathlib import Path
from statistics import median
import csv,sys

data={(r["case"],r["host"],int(r["cpu"]),int(r["round"])):float(r["ms"])
      for r in csv.DictReader((Path(sys.argv[1])/"times.csv").open())}
assert len(data)==624
w=csv.writer(sys.stdout,lineterminator="\n")
w.writerow("case mode cpu vs_base vs_lua wins pairs".split())
for case in ("p01","p06"):
    for mode in ("lazy","outline"):
        for cpu in (2,3,"all"):
            rows=[(data[case,mode+p,c,n],data[case,"base"+p,c,n],data[case,"lua",c,n])
                  for c in (2,3) if cpu in (c,"all") for n in range(12)
                  for p in ("0","16","32","48")]
            w.writerow([case,mode,cpu,round(median(a/b for a,b,_ in rows),4),
                        round(median(a/l for a,_,l in rows),4),sum(a<b for a,b,_ in rows),len(rows)])
