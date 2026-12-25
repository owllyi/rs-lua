import csv,os,sys,random,subprocess,tempfile
from collections import Counter
from pathlib import Path
sys.path.insert(0,'../v632')
from cg import sample
luac,c,v,b=sys.argv[1:]
hosts=dict(C=c,V6=v,B=b,repeat=v)
tests=dict(empty='',one='x=f(i)',abs='x=a(i)',kind='x=k(i)',two='x,y=g(t,z)',iterator='x,y=it(t,z)')
def build(name,n):
    code=f"""
local f=assert(package.loadlib('./probe.so','luaopen_one'))
local g=assert(package.loadlib('./probe.so','luaopen_two'))
local t,z={{37}},0
local a,k,it=math.abs,type,ipairs(t)
local x,y
local start=os.clock()
for i=1,{n} do {tests[name]} end
local dt=os.clock()-start
print(x==t and 'table' or x,y,dt)
"""
    return subprocess.check_output([luac,'-s','-o','-','-'],input=code.encode())
def check(r,name,n):
    x,y,dt=r.decode().split()
    assert (x,y)==dict(empty=('nil','nil'),one=(str(n),'nil'),abs=(str(n),'nil'),
        kind=('number','nil'),two=('table','0'),iterator=('1','37'))[name]
    return dt
if os.getenv('IR'):
    with tempfile.TemporaryDirectory() as tmp,open('ir.csv','w') as f:
        w=csv.writer(f,lineterminator='\n')
        w.writerow(['host','case','total','net','net_self'])
        for h in ['C','V6']:
            for name in tests:
                samples=[]
                for n in (100,10100):
                    a,t,r=sample(hosts[h],build(name,n),Path(tmp)/'cg')
                    check(r,name,n)
                    counts=Counter()
                    for (fn,addr),v in a.items():counts[fn]+=v
                    assert abs(sum(counts.values())-t)<1000
                    samples.append((counts,t))
                (x,s),(y,t)=samples
                y.subtract(x)
                if name=='empty':base,loop=y.copy(),t-s
                y.subtract(base)
                w.writerow([h,name,(t-s)/10000,(t-s-loop)/10000,' '.join(f'{fn}={round(k/10000)}' for fn,k in y.most_common() if k>5000)])
                f.flush()
else:
    rng=random.Random(633)
    cases={k:build(k,500000) for k in tests}
    with open('time.csv','w') as f:
        w=csv.writer(f,lineterminator='\n')
        w.writerow(['cpu','round','case','host','s'])
        for i in range(10):
            for cpu in (2,3):
                os.sched_setaffinity(0,{cpu})
                for k in rng.sample(list(cases),len(cases)):
                    for h in rng.sample(list(hosts),4):
                        r=subprocess.check_output([hosts[h],'-E','-'],input=cases[k])
                        w.writerow([cpu,i,k,h,check(r,k,500000)])
                f.flush()
