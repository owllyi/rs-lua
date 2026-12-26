"""Resample whole rounds, reselecting worst and best phases per draw."""
import csv,sys,re,subprocess as sp
from pathlib import Path
import numpy as np
a,b=map(Path,sys.argv[1:])
for root in (a,b):
    exe=root/'vm0'
    row,=[x for x in sp.check_output(['nm','-Sn',exe],text=True).splitlines() if x.endswith('12luaV_execute')]
    start,size=[int(x,16) for x in row.split()[:2]]
    asm=sp.check_output(['objdump','-d','--no-show-raw-insn','-j','.vm',exe],text=True)
    targets={int(x,16) for x in re.findall(r'\bj\w+\s+([a-f0-9]+)\s+<',asm) if start<=int(x,16)<start+size}
    print(root,size,len(targets),sum(x%16==0 for x in targets))

def load(name,count):
    with (b/name).open() as f:
        rows=list(csv.reader(f))[1:]
    data={(int(c),int(i),h,k):float(t) for c,i,h,k,t in rows}
    if len(data)!=count or len(rows)!=count:raise ValueError(name)
    return data

def ci(x):
    return '/'.join(map(str,np.round(np.quantile(x,[.025,.975]),3)))

order=load('order.csv',600)
grid=load('grid.csv',1600)
for cpu in (2,3):
    for k in ('group','period','mixed'):
        x=np.array([[order[cpu,i,str(p),k] for p in range(0,128,16)] for i in range(10)])
        ratio=np.exp(np.log(x[:,[2,3,6,7]]/x[:,[0,1,4,5]]).mean(1))
        draw=np.random.default_rng(7001+cpu).integers(10,size=(10000,10))
        print(cpu,k,round(np.median(ratio),3),ci(np.median(ratio[draw],1)))
    draw=np.random.default_rng(7001+cpu).integers(20,size=(10000,20))
    for k in ('motion','matrix','classic','ast'):
        def series(h):
            return np.array([grid[cpu,i,h,k] for i in range(20)])
        x=np.array([[series(h+str(p))/series('C') for p in (0,16,32,48)] for h in 'AB'])
        point=np.median(x,2)
        boots=np.median(x[:,:,draw],3)
        def metrics(v):
            low,high=v.min(1),v.max(1)
            avg=np.exp(np.log(v).mean(1))
            return [*(100*(high/low-1)),high[1]/high[0],avg[1]/avg[0]]
        print(cpu,k,'repeat',round(np.median(series('rep')/series('A0')),3),'A/B',*np.round(point.flatten(),3))
        print('spread%,worst,mean',*np.round(metrics(point),3),ci(metrics(boots)[2]),ci(metrics(boots)[3]))
        gap=metrics(boots)[1]-metrics(boots)[0]
        print('gap pp',ci(gap),'A32/A48',ci(boots[0,2]/boots[0,3]))
