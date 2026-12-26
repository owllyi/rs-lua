import sys,csv,numpy as np
rows=list(csv.DictReader(open(sys.argv[1])))
t={(int(r['batch']),int(r['round']),r['case'],r['host']):float(r['ms']) for r in rows}
cases=sorted({r['case'] for r in rows})
assert len(t)==len(rows)==240*len(cases)
w=csv.writer(sys.stdout,lineterminator='\n')
w.writerow('batch case host ratio low high'.split())
for b in [0,1]:
    draws=np.random.default_rng(7001+b).integers(20,size=(10000,20))
    for k in cases:
        for h in ['V6r','A','B','AB']:
            r=np.array([t[b,i,k,h]/t[b,i,k,'V6'] for i in range(20)])
            w.writerow([b,k,h,*np.round([np.median(r),*np.quantile(np.median(r[draws],axis=1),[.025,.975])],5)])
