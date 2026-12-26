"""Intervals and separate confirmation of large regressions."""
import csv,os,random,sys
from pathlib import Path
import numpy as np
sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from paired import scores,read,LIBS,EXTRA,digest
from run import invoke

root=Path(os.environ['D'])
suite=root/'relative'
meta,d=read(suite)
hosts={'base':root/'base-default','rep':root/'base-default','cache':root/'cache-default',
       'candidate':root/'cache-rel48','aligned':root/'base-rel48','C':Path(os.environ['C'])}
if {h:digest(p) for h,p in hosts.items()}!=meta['hosts']:
    raise ValueError('host mismatch')
cases=meta['cases']
flags=set()
for b in (0,1):
    draws=np.random.default_rng(7001+b).integers(10,size=(10000,10))
    for h,r in [('rep','base'),('cache','base'),('aligned','base'),('candidate','base'),('candidate','aligned')]:
        x=np.array([[d[b,i,k,h]/d[b,i,k,r] for i in range(10)] for k in cases])
        point=scores(x,cases)
        boot=scores(x[:,draws].transpose(1,0,2),cases)
        for key,v in point.items():
            if key[0]=='case' and (v>1.1 or (h=='rep' and v<.9)):
                flags.add(key[1])
            if key[0]=='total':
                print(b,h,r,key[1],*np.round([v,*np.quantile(boot[key],[.025,.975])],4))
print('confirm',sorted(flags),flush=True)
checks={}
counts={}
with (suite/'long.csv').open('x') as f:
    w=csv.writer(f)
    w.writerow(['batch','round','case','host','ms','checksum'])
    for b in (0,1):
        os.sched_setaffinity(0,{b+2})
        rng=random.Random(8415+b)
        for i in range(20):
            for k in rng.sample(sorted(flags),len(flags)):
                lib=None
                if k in meta['fixtures']:
                    lib,=Path(os.environ['PACK']).glob((LIBS|EXTRA)[k])
                    if digest(lib)!=meta['fixtures'][k]:
                        raise ValueError(k)
                if k not in counts:
                    _,ms,err=invoke(hosts['C'],k,12,lib)
                    if err or ms<=0:
                        raise ValueError(k)
                    counts[k]=max(1,round(720/ms))
                for h in rng.sample(list(hosts),len(hosts)):
                    checksum,ms,err=invoke(hosts[h],k,counts[k],lib)
                    if err or ms<=0 or checks.setdefault(k,checksum)!=checksum:
                        raise ValueError(k)
                    w.writerow([b,i,k,h,ms,checksum])
                f.flush()
