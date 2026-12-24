"""Per-case paired layout means, resampled across rounds within each CPU."""
import csv,numpy as np
data={}
for x in csv.DictReader(open('full/time.csv')):
    data[x['host'],x['case'],int(x['batch']),int(x['round'])]=float(x['ms'])
rng=np.random.default_rng(6616)
idx=rng.integers(6,size=(2000,12))
idx[:,6:]+=6
with open('stability.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['case','ratio','lo','hi','cpu2','cpu3','faster_layouts'])
    for k in sorted(set(x[1] for x in data)):
        v=np.array([[data['x'+i,k,b,r]/data['v'+i,k,b,r] for b in (0,1) for r in range(6)] for i in '0123'])
        def score(x):
            return np.exp(np.log(np.median(x,axis=-1)).mean(axis=0))
        ci=np.quantile(score(v[:,idx]),[.025,.975])
        w.writerow([k,*np.round(np.r_[score(v),ci,score(v[:,:6]),score(v[:,6:])],5),sum(np.median(v,axis=1)<1)])
