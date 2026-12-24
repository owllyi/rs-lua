import csv,sys
from statistics import median
from pathlib import Path
root=Path(__file__).parent
def data(name,labels,column,total):
    rows=list(csv.DictReader((root/name).open()))
    d={tuple(r[k] for k in labels.split()):float(r[column]) for r in rows}
    assert len(rows)==len(d)==total
    return d
d=data("time.csv","cpu round case host","ms",800)
w=csv.writer(sys.stdout,lineterminator="\n")
w.writerow("case host reference CPU2 CPU3 median wins n".split())
def emit(case,h,b,count,ratio):
    v=[[ratio(c,str(i)) for i in range(count)] for c in ("2","3")]
    u=v[0]+v[1]
    w.writerow([case,h,b,*[round(median(z),4) for z in (*v,u)],sum(x<1 for x in u),len(u)])
for k in ("float","move","p01","p06","xor"):
    for h in "lazy pair index window inlined compact base".split():
        for b in ("base","pair","lua"):
            if h!=b:
                emit(k,h,b,10,lambda c,i:d[c,i,k,h]/d[c,i,k,b])
    emit(k,"compact","window",10,lambda c,i:d[c,i,k,"compact"]/d[c,i,k,"window"])
