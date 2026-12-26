"""Bootstrap paired ratios, one draw per complete randomized round."""
import sys,csv
import numpy as np
data={}
with open(sys.argv[1]) as f:
    for cpu,i,h,k,t in list(csv.reader(f))[1:]:
        key=(cpu,k,h,int(i))
        if key in data or not float(t)>0:raise ValueError(key)
        data[key]=float(t)
rng=np.random.default_rng(8310)
for cpu,k in sorted({a[:2] for a in data}):
    names=sorted({h for c,w,h,i in data if (c,w)==(cpu,k)})
    draws=rng.integers(20,size=(10000,20))
    def show(h,r):
        a=np.array([data[cpu,k,h,i]/data[cpu,k,r,i] for i in range(20)])
        lo,hi=np.quantile(np.median(a[draws],axis=1),[.025,.975])
        print(cpu,k,h,r,*np.round([np.median(a),lo,hi],4))
    for h in names:show(h,'B')
    if 'K' in names:
        for pair in [('cache3936','K'),('cache3936','base4096'),('cache0','base160'),('cache0','K'),('base160','base0')]:
            show(*pair)
