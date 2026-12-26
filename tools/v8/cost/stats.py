"""Round-paired ratios on identical binaries of the P1.2 inputs."""
import csv,sys
import numpy as np
with open(sys.argv[1]) as f:
    rows=list(csv.DictReader(f))
d={(int(r['cpu']),int(r['round']),r['case'],r['host']):float(r['sec']) for r in rows}
if len(d)!=len(rows) or len(rows)!=1344:
    raise ValueError('incomplete')
for cpu in (2,3):
    draw=np.random.default_rng(7001+cpu-2).integers(20,size=(10000,20))
    for k in ('field','array','new','E7'):
        def series(h):
            return np.array([d[cpu,i,k,h] for i in range(20)])
        for n in ('0','7131','7132'):
            a,b=series('base-'+n),series('field-'+n)
            x=b/a
            print(cpu,k,n,*np.round([np.median(a/series('C')),np.median(b/series('C')),np.median(x),*np.quantile(np.median(x[draw],1),[.025,.975])],4))
        print('rep',round(np.median(series('rep')/series('base-0')),4))
