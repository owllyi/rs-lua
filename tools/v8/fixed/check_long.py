"""Summarize the separate 60 ms confirmation without changing suite scores."""
import csv,sys
import numpy as np
with open(sys.argv[1]) as f:
    rows=list(csv.DictReader(f))
d={(int(r['batch']),int(r['round']),r['case'],r['host']):float(r['ms']) for r in rows}
if len(d)!=len(rows):
    raise ValueError('duplicates')
for k in sorted({r['case'] for r in rows}):
    for h,r in [('rep','base'),('cache','base'),('aligned','base'),('candidate','base'),('candidate','aligned')]:
        result=[]
        for b in (0,1):
            x=np.array([d[b,i,k,h]/d[b,i,k,r] for i in range(20)])
            draws=np.random.default_rng(7001+b).integers(20,size=(10000,20))
            result.extend([np.median(x),*np.quantile(np.median(x[draws],axis=1),[.025,.975])])
        print(k,h,r,*np.round(result,4))
