import csv, os, random, subprocess, sys
from pathlib import Path
luac,c,a,b=sys.argv[1:]
hosts=dict(C=c,A=a,B=b,repeat=a)
rng=random.Random(632)
variants=dict(local='p=i q=v',field='r.a=i r.b=v',array='r[1]=i r[2]=v')
def compile_case(k,n):
    code=f"""
local r={{0,0,a=0,b=0}}
local s,p,q=0,0,0
local t=os.clock()
for i=1,{n} do
   local v=i*17
   {variants[k]}
   s=s+i+v
end
local dt=os.clock()-t
print(s+p+q+r.a+r.b+r[1]+r[2],dt)
"""
    return subprocess.check_output([luac,'-s','-o','-','-'],input=code.encode())
if os.getenv('IR'):
    import re,tempfile
    with tempfile.TemporaryDirectory() as tmp:
        for k in variants:
            for h in ('C','A'):
                counts=[]
                for n in (100,10100):
                    out=Path(tmp)/'cg'
                    subprocess.check_output(['valgrind','-q','--tool=callgrind','--callgrind-out-file='+str(out),hosts[h],'-E','-'],input=compile_case(k,n))
                    counts.append(int(re.search(r'^summary: (\d+)',out.read_text(),re.M)[1]))
                print(k,h,*counts,(counts[1]-counts[0])/10000,flush=True)
    sys.exit()
bc={k:compile_case(k,800000) for k in variants}
check=set()
with open('fixed.csv','w') as f:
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
print(check)
