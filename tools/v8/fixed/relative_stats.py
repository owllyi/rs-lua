"""Paired median, 95% interval. Require all randomized blocks."""
import csv,sys
import numpy as np
with open(sys.argv[1]) as f:
    rows=list(csv.DictReader(f))
data={(r['cpu'],r['case'],r['host'],int(r['round'])):float(r['ms']) for r in rows}
if len(data)!=960 or len(rows)!=960:
    raise ValueError('incomplete')
for cpu in ('2','3'):
    draws=np.random.default_rng(7001+int(cpu)-2).integers(20,size=(10000,20))
    for case in ('matrix','motion','ast'):
        def show(h,r):
            x=np.array([data[cpu,case,h,i]/data[cpu,case,r,i] for i in range(20)])
            ci=np.quantile(np.median(x[draws],axis=1),[.025,.975])
            print(cpu,case,h,r,*np.round([np.median(x),*ci],4))
        show('repeat','base-default')
        for s in ('default','rel16','rel48'):
            show('cache-'+s,'base-'+s)
            for h in ('cache','base'):
                show(h+'-'+s,'C')
        for h in ('cache','base'):
            show(h+'-rel16',h+'-rel48')
            show(h+'-rel48',h+'-default')
        show('cache-rel48','base-default')
