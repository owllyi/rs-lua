import csv, os, random, subprocess, sys
from pathlib import Path

luac,c,a,b=sys.argv[1:]
hosts=dict(C=c,A=a,B=b,repeat=a)
rng=random.Random(630)
tests={}
for n in [0,1,4]:
    body="x=f(x) "*n+"x=x+1 "*(4-n)
    tests[str(n)] = f"""
local function f(v) return v+1 end
local x=0
local t=os.clock()
for i=1,500000 do {body} end
local dt=os.clock()-t
assert(x==2000000)
print(x,dt)
"""
suite=Path('../../../benchmarks/lua-suite/cases.lua').read_text()
for name,reps in dict(ast=140,combat=50,pool=160,path=70,behavior=60,events=75).items():
    tests[name]=f"local case,reps='{name}',{reps}\n"+suite
bc={k:subprocess.check_output([luac,'-s','-o','-','-'],input=v.encode()) for k,v in tests.items()}
check={}
with open('times.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['cpu','round','case','host','seconds'])
    for r in range(12):
        for cpu in (2,3):
            os.sched_setaffinity(0,{cpu})
            for k in rng.sample(list(bc),len(bc)):
                for h in rng.sample(list(hosts),4):
                    *values,t=subprocess.check_output([hosts[h],'-E','-'],input=bc[k]).decode().split()
                    assert values==check.setdefault(k,values) and float(t)>0
                    w.writerow([cpu,r,k,h,t])
            f.flush()
print(check)
