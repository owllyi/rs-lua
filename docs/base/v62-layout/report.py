"""Per-layout paired CPU ratios with a same-mode offset-zero control."""
from pathlib import Path
from statistics import median
import csv, sys

rows=list(csv.DictReader((Path(sys.argv[1])/"times.csv").open()))
data={(r["case"], r["host"], int(r["cpu"]),int(r["round"])):float(r["ms"]) for r in rows}
assert len(rows)==len(data)==624
w=csv.writer(sys.stdout,lineterminator="\n")
w.writerow("case mode pad cpu ms vs_base vs_zero vs_lua wins_base".split())
for case in ("p01","p06"):
    for mode in ("base","lazy","outline"):
        for pad in (0,16,32,48):
            for cpu in (2,3,"all"):
                def values(h):
                    return [data[case,h,c,n] for c in (2,3) if cpu in (c,"all") for n in range(12)]
                v=values(mode+str(pad))
                def ratio(h):
                    return [x/y for x,y in zip(v,values(h))]
                b=ratio("base"+str(pad))
                w.writerow([case,mode,pad,cpu,*[round(median(a),4) for a in
                    (v,b,ratio(mode+"0"),ratio("lua"))],sum(x<1 for x in b)])
