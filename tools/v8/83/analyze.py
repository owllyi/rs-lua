"""Use V8 group definitions, preserving within-round pairing."""
import csv,sys,os
from pathlib import Path
import numpy as np
sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from paired import scores,read
root=Path(sys.argv[1])
rng=np.random.default_rng(7001)
w=csv.writer(sys.stdout)
w.writerow('batch layout host ref case ratio low high'.split())
def emit(k,x):
    w.writerow([*k,*np.round(x,5)])
with (root/'focus.csv').open() as f:
    a={(int(b),int(i),k,h):float(t) for b,i,k,h,n,t in list(csv.reader(f))[1:]}
if len(a)!=800: raise ValueError('incomplete')
for b in (0,1):
    draw=rng.integers(10,size=(10000,10))
    for l in os.environ.get('V83_LAYOUTS','0,7131,7132').split(','):
        for k in ('kind','mixed','abs','strings'):
            for h in ('cache','pre'):
                x=np.array([a[b,i,k,h+'-'+l]/a[b,i,k,'base-'+l] for i in range(10)])
                emit([b,l,h,'base',k],[np.median(x),*np.quantile(np.median(x[draw],1),[.025,.975])])
if len(sys.argv)==3: sys.exit()
m,d=read(root/'trial')
for b in (0,1):
    draw=np.random.default_rng(7001+b).integers(10,size=(10000,10))
    for l in os.environ.get('V83_LAYOUTS','0,7131,7132').split(','):
        base='base-'+l
        if m['hosts'][base]!=m['hosts']['rep-'+l]:raise ValueError('repeat')
        for h,r in [('rep','base'),('cache','base'),('pre','base'),('pre','cache')]:
            x=np.array([[d[b,i,k,h+'-'+l]/d[b,i,k,r+'-'+l] for i in range(10)] for k in m['cases']])
            point=scores(x,m['cases'])
            boot=scores(x[:,draw].transpose(1,0,2),m['cases'])
            for key,v in point.items():
                emit([b,l,h,r,key[1]],[v,*np.quantile(boot[key],[.025,.975])])
