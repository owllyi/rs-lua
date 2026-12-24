"""Time ratios versus the same-round offset 0, sorted by start modulo 64."""
from pathlib import Path
from statistics import median
import csv,sys

rows=list(csv.DictReader((Path(__file__).parent/"times.csv").open()))
d={(r["cpu"],int(r["round"]),r["case"],r["host"]):float(r["ms"]) for r in rows}
assert len(rows)==len(d)==648
w=csv.writer(sys.stdout,lineterminator="\n")
w.writerow("cpu offset start_mod64 crosses64 p01 p06 xor".split())
for cpu in ("2","3","all"):
    for pos in range(0,64,8):
        t=(pos-32)%64
        def ratio(case):
            return round(median(d[c,i,case,f"x0t{t}"]/d[c,i,case,"x0t0"]
                                for c in ("2","3") if cpu in (c,"all") for i in range(12)),4)
        w.writerow([cpu,t,pos,pos+40>64,*(ratio(k) for k in ("p01","p06","xor"))])
