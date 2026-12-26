"""Same operations, same registers, different transition order."""
import os,csv,sys,random,subprocess as sp
from pathlib import Path
from collections import Counter
sys.path.insert(0,str(Path(__file__).resolve().parents[3]/'benchmarks/lua-suite'))
import run
root=Path(sys.argv[1])
c=Path(os.environ['C'])
hosts={str(i):root/f'vm{i}' for i in range(0,128,16)}
hosts.update(C=c,rep=hosts['0'])
ops=['a=a+x','b=b-y','c=c*z','d=d/w']
seq=ops*16
mixed=seq.copy()
random.Random(8417).shuffle(mixed)
scripts={}
reference=None
for k,order in [('period',seq),('group',sorted(seq)),('mixed',mixed)]:
    code='local a,b,c,d,x,y,z,w=0.0,0.0,1.0,1.0,0.5,0.25,1.00000001,1.00000002;local t=os.clock(); for i=1,reps do '+';'.join(order)+' end;print(1,a+b+c+d,os.clock()-t)'
    listing=sp.check_output([c.with_name('luac'),'-l','-p','-'],input=code,text=True)
    hist=Counter(line.split()[2] for line in listing.splitlines() if line.startswith('\t') and len(line.split())>=3)
    if reference is None:reference=hist
    if hist!=reference:raise ValueError(hist)
    scripts[k]=code
print(reference,file=sys.stderr)
out=csv.writer(sys.stdout)
out.writerow('cpu round host case ms'.split())
checks=set()
for cpu in (2,3):
    os.sched_setaffinity(0,{cpu})
    rng=random.Random(8450+cpu)
    for i in range(10):
        jobs=[(k,h) for k in scripts for h in hosts]
        rng.shuffle(jobs)
        for k,h in jobs:
            run.SOURCE=scripts[k]
            v,ms,err=run.invoke(hosts[h],k,120000)
            checks.add(v)
            if len(checks)!=1 or err or ms<=0:raise ValueError(checks)
            out.writerow([cpu,i,h,k,ms])
        sys.stdout.flush()
