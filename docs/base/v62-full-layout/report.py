"""Matched within-round comparisons with the other block held fixed."""
import csv,sys
from pathlib import Path
from statistics import median

rows=list(csv.DictReader((Path(__file__).parent/"times.csv").open()))
d={(r["cpu"],int(r["round"]),r["case"],r["host"]):float(r["ms"]) for r in rows}
assert len(rows)==len(d)==648
w=csv.writer(sys.stdout,lineterminator="\n")
w.writerow("case cpu change fixed median_ratio wins pairs".split())
for case in ("p01","p06","xor"):
    for cpu in ("2","3","all"):
        def report(change,groups):
            allvals=[]
            for fixed,host,ref in groups:
                v=[d[c,i,case,host]/d[c,i,case,ref] for c in ("2","3")
                   if cpu in (c,"all") for i in range(12)]
                allvals.extend(v)
                w.writerow([case,cpu,change,fixed,round(median(v),4),sum(x<1 for x in v),len(v)])
            w.writerow([case,cpu,change,"all",round(median(allvals),4),
                        sum(x<1 for x in allvals),len(allvals)])
        for x in (16,32,48):
            report(f"X{x}/0",[(f"T{t}",f"x{x}t{t}",f"x0t{t}") for t in (0,32)])
        report("T32/0",[(f"X{x}",f"x{x}t32",f"x{x}t0") for x in (0,16,32,48)])
        report("vsC",[(f"x{x}t{t}",f"x{x}t{t}","lua") for x in (0,16,32,48) for t in (0,32)])
