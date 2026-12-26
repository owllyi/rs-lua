"""Paired screening statistics. Each core group has exactly two cases."""
import csv,sys
from pathlib import Path
import numpy as np
sys.path.insert(0,'benchmarks/lua-suite')
from report import read
p=Path(sys.argv[1])
m,d=read(p/'time')
assert m['hosts']['V6r']==m['hosts']['V6']
assert len(m['cases'])==24 and len(set(m['cases'].values()))==12
rng=np.random.default_rng(7001)
w=csv.writer(sys.stdout,lineterminator='\n')
w.writerow('batch comparison case ratio low high'.split())
for b in [0,1]:
    draws=rng.integers(10,size=(10000,10))
    def data(h):
        return np.array([[d[b,i,c,h] for i in range(10)] for c in m['cases']])
    for h,r in [('V6r','V6'),('V6','C'),('A','C'),('B','C'),('AB','C'),('A','V6'),('B','V6'),('AB','V6'),('AB','B'),('AB','A'),('interaction','V6')]:
        x=data(h)/data(r) if h!='interaction' else data('AB')*data('V6')/(data('A')*data('B'))
        pt=np.median(x,axis=1)
        boot=np.median(x[:,draws],axis=2)
        for name,t,a in zip([*m['cases'],'core'],[*pt,np.exp(np.mean(np.log(pt)))],[*boot,np.exp(np.mean(np.log(boot),axis=0))]):
            w.writerow([b,h+'/'+r if h!='interaction' else h,name,*[round(v,5) for v in (t,*np.quantile(a,[.025,.975]))]])
