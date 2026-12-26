"""Median net child CPU time, per unit. No trimming or dropping negative draws."""
import csv,sys
import numpy as np
d={}
for row in csv.DictReader(open(sys.argv[1])):
    c,i,k,h,n,t=row.values()
    if int(i)<0: continue
    data=d.setdefault((c,k,h,int(i)),{})
    if int(n) in data: raise ValueError(row)
    data[int(n)]=float(t)
def net(c,k,h,i):
    p=d[c,k,h,i]
    n,m=sorted(p)
    assert 2*n==m
    return (p[m]-p[n])*1e9/n
for c in ('2','3'):
    for k in sorted({x[1] for x in d}):
        x=np.array([[net(c,k,h,i) for i in range(20 if "--long" in sys.argv else 10)] for h in ('C','V','R','rep')])
        a=np.median(x,axis=1)
        print(c,k,*(round(v,2) for v in a), 'repeat',round(a[3]/a[1],3),'nonpositive',int((x<=0).sum()))
