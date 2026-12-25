import csv,os,sys,random,subprocess,tempfile
from collections import Counter
from pathlib import Path
sys.path.insert(0,'../v632')
from cg import sample
luac,c,v,b=sys.argv[1:]
hosts=dict(C=c,V6=v,B=b,repeat=v)
tests=dict(numeric='for i=1,256 do s=s+i end',
           direct='for i=0,255 do local j,y=it(t,i) s=s+j end',
           generic='for j,y in it,t,0 do s=s+j end')
def build(k,n):
    code=f"""
local t={{}}
for i=1,256 do t[i]=i end
local it=ipairs(t)
local s=0
local start=os.clock()
for r=1,{n} do {tests[k]} end
print(s,os.clock()-start)
"""
    return subprocess.check_output([luac,'-s','-o','-','-'],input=code.encode())
rng=random.Random(634)
with open('iter.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['cpu','round','case','host','s'])
    cases={k:build(k,1500) for k in tests}
    for i in range(10):
        for cpu in (2,3):
            os.sched_setaffinity(0,{cpu})
            for k in rng.sample(list(cases),3):
                for h in rng.sample(list(hosts),4):
                    x,t=subprocess.check_output([hosts[h],'-E','-'],input=cases[k]).split()
                    assert int(x)==32896*1500
                    w.writerow([cpu,i,k,h,t.decode()])
with tempfile.TemporaryDirectory() as tmp,open('iter-ir.csv','w') as f:
    w=csv.writer(f,lineterminator='\n')
    w.writerow(['host','case','per_item','self'])
    for h in ['C','V6']:
        for k in tests:
            samples=[]
            for n in (1,41):
                a,t,r=sample(hosts[h],build(k,n),Path(tmp)/'cg')
                assert int(r.split()[0])==32896*n
                counts=Counter()
                for (fn,addr),v in a.items():counts[fn]+=v
                assert abs(sum(counts.values())-t)<1000
                samples.append((counts,t))
            (x,s),(y,t)=samples
            y.subtract(x)
            w.writerow([h,k,round((t-s)/10240,2),' '.join(f'{fn}={round(k/10240)}' for fn,k in y.most_common() if k>5120)])
            f.flush()
