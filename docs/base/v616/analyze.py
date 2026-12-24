"""Full suite. Preserve each batch and all hosts together during resampling."""
import csv,json,collections
from pathlib import Path
import numpy as np
meta=json.loads(Path('full/meta.json').read_text())
groups=meta['cases']
cases=list(groups)
sizes=collections.Counter(groups.values())
weights=np.array([0 if g=='stress' else 1/sizes[g] for g in groups.values()])
weights/=weights.sum()
n=meta['rounds']
assert len(meta['cpus'])==2
t={k:np.full((2*n,len(cases)),np.nan) for k in meta['hosts']}
checks={}
for r in csv.DictReader(open('full/time.csv')):
    k=r['case']
    v=(r['warm'],r['checksum'],r['reps'])
    assert checks.setdefault(k,v)==v
    a=t[r['host']]
    i=int(r['batch'])*n+int(r['round'])
    j=cases.index(k)
    assert np.isnan(a[i,j])
    a[i,j]=float(r['ms'])
assert all(np.all(np.isfinite(a)&(a>0)) for a in t.values())
rng=np.random.default_rng(616)
sam=rng.integers(n,size=(2000,2*n))
sam[:,n:]+=n
def score(data):
    return np.exp(np.log(np.median(data,axis=-2))@weights)
def contrast(a,b):
    x=t[a]/t[b]
    return np.r_[score(x),score(x[:n]),score(x[n:]),score(x[sam])]
def emit(w,a,b,x):
    w.writerow([a,b,*np.round(np.r_[x[:3],np.quantile(x[3:],[.025,.975])],5)])
with open('scores.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['test','ref','ratio','cpu2','cpu3','lo','hi'])
    for a,b in [('cdup','c0'),('vdup','v0'),('original','c0')]:
        emit(w,a,b,contrast(a,b))
    for a,b in [('v','c'),('f','c'),('x','c'),('f','v'),('x','f'),('x','v')]:
        vals=[]
        for i in '0123':
            # Fixed official reference for all absolute comparisons.
            ref=b+('0' if b=='c' else i)
            vals.append(contrast(a+i,ref))
            emit(w,a+i,ref,vals[-1])
        emit(w,a+'-mean',b+'-mean' if b!='c' else 'c0',np.exp(np.log(vals).mean(axis=0)))
    for a in 'cvfx':
        for i in '123':
            emit(w,a+i,a+'0',contrast(a+i,a+'0'))
with open('cases.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['case','group','test','ref','p0','p1','p2','p3','mean','max_min'])
    for a,b in [('c','c'),('v','c'),('f','c'),('x','c'),('x','v')]:
        ratios=np.stack([np.median(t[a+i]/t[b+('0' if b=='c' else i)],axis=0) for i in '0123'])
        for k,col in zip(cases,ratios.T):
            w.writerow([k,groups[k],a,b,*np.round(np.r_[col,np.exp(np.log(col).mean()),max(col)/min(col)],5)])
