import csv,sys
from pathlib import Path
d={}
with Path(__file__).with_name("counts.csv").open() as f:
    for h,m,k,n,*counts in list(csv.reader(f))[1:]:
        d[h,m,k,n]=list(map(int,counts))
assert len(d)==48
w=csv.writer(sys.stdout,lineterminator="\n")
w.writerow("host offset total execute pset slot array_write generic rest".split())
for h in "C V6 late array inline fused".split():
    for k in ("1","-5"):
        def diff(m,j):
            return (d[h,m,k,"25000"][j]-d[h,m,k,"5000"][j])/40000
        row=[diff("store",j)-diff("arith",j) for j in range(6)]
        w.writerow([h,k,*[round(x,2) for x in row+[row[0]-sum(row[1:])]]])
