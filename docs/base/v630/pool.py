import csv, os, random, subprocess, sys
from pathlib import Path

luac,c,a,b=sys.argv[1:]
hosts=dict(C=c,A=a,B=b,repeat=a)
rng=random.Random(631)
suite=Path('../../../benchmarks/lua-suite/cases.lua').read_text()
original=suite.split('function cases.pool(seed)')[1].split('\nend')[0]
tests={}
for name in ('base','read','both','outer','scalar'):
    body=original
    if name in ('read','both','scalar'):
        body=body.replace('s=s+r.id+r.v','s=s+i+v')
    if name in ('both','scalar'):
        body=body.replace('r.id=i','').replace('r.v=seed*i','local v=seed*i')
    else:
        body=body.replace('r.v=seed*i','local v=seed*i r.v=v')
    if name in ('outer','scalar'):
        body=body.replace('local pool,s={},0','local r,s={},0').replace('local r=pool[k] or {}','').replace('pool[k]=r','')
    tests[name]=f"""
local function run(seed){body}
end
local warm=run(17)
collectgarbage()
local t=os.clock()
local sum=0
for i=1,200 do sum=sum+run(17+i%7) end
print(warm,sum,os.clock()-t)
"""
bc={k:subprocess.check_output([luac,'-s','-o','-','-'],input=v.encode()) for k,v in tests.items()}
check=set()
with open('pool.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['cpu','round','case','host','seconds'])
    for r in range(10):
        for cpu in (2,3):
            os.sched_setaffinity(0,{cpu})
            for k in rng.sample(list(bc),len(bc)):
                for h in rng.sample(list(hosts),4):
                    *values,t=subprocess.check_output([hosts[h],'-E','-'],input=bc[k]).decode().split()
                    check.add(tuple(values))
                    assert len(check)==1 and float(t)>0
                    w.writerow([cpu,r,k,h,t])
            f.flush()
print(check)
