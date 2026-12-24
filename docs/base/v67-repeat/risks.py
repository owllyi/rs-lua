"""Screen repeated regressions against the identical executable control."""
import csv
from pathlib import Path
root=Path(__file__).resolve().parent
with (root/"normal-stats.csv").open() as f:
    d={(r["host"],r["case"]):r for r in csv.DictReader(f) if r["ref"]=="V6"}
def ratios(h,k):
    return [float(d[h,k]["batch"+str(i)]) for i in range(1,5)]
with (root/"risks.csv").open("w",newline="") as f:
    w=csv.writer(f,lineterminator="\n")
    w.writerow(["host","case","over5","over10","control_outliers","median","lo","hi"])
    for (h,k),r in d.items():
        if h=="repeat" or k in ("core","extended"): continue
        noise=[abs(x-1) for x in ratios("repeat",k)]
        counts=[sum(x-1>max(limit,n) for x,n in zip(ratios(h,k),noise)) for limit in (.05,.10)]
        w.writerow([h,k,*counts,sum(n>.10 for n in noise),r["all"],r["lo"],r["hi"]])
