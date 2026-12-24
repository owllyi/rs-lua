import csv,sys
from statistics import median
from pathlib import Path
root=Path(__file__).parent
def data(name,labels,column,total):
    rows=list(csv.DictReader((root/name).open()))
    d={tuple(r[k] for k in labels.split()):float(r[column]) for r in rows}
    assert len(rows)==len(d)==total
    return d
d=data("time.csv","cpu round case host","ms",560)
w=csv.writer(sys.stdout,lineterminator="\n")
w.writerow("case host reference CPU2 CPU3 median wins n".split())
def emit(case,h,b,count,ratio):
    v=[[ratio(c,str(i)) for i in range(count)] for c in ("2","3")]
    u=v[0]+v[1]
    w.writerow([case,h,b,*[round(median(z),4) for z in (*v,u)],sum(x<1 for x in u),len(u)])
for k in ("float","p01","p06","xor"):
    for h in ("lazy","outline","pair","forced","scalar","base"):
        for b in (["base","pair","lua"] if h in ("forced","scalar") else ["lua"] if h=="base" else ["base"]):
            emit(k,h,b,10,lambda c,i:d[c,i,k,h]/d[c,i,k,b])
a=data("chain.csv","cpu round kind lanes","ns",192)
for h in ("gpr","xmm","regin","regboth"):
    emit("lanes",h+"4",h+"1",12,lambda c,i:a[c,i,h,"4"]/a[c,i,h,"1"])
    if h!="xmm":
        for m in ("1","4"):
            emit("chain"+m,h,"xmm",12,lambda c,i:a[c,i,h,m]/a[c,i,"xmm",m])
b=data("cross.csv","cpu round slot lanes kind","ns",192)
for slot in ("0","1"):
    for m in ("1","4"):
        emit("slot"+slot+"-lanes"+m,"gpr","xmm",12,lambda c,i:b[c,i,slot,m,"gpr"]/b[c,i,slot,m,"xmm"])
