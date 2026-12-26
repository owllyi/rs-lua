"""Match all text symbols except the interpreter and measure on two CPUs."""
from pathlib import Path
import os,sys,csv,random,subprocess as sp
sys.path.insert(0,str(Path(__file__).resolve().parents[3]/'benchmarks/lua-suite'))
import run
root=Path(sys.argv[1])
hosts={}
for n in [0,16,32,48,64,80,96,112,928,1088]:
    path=root/f'vm{n}'
    rows=sp.check_output(['nm','-Sn',path],text=True).splitlines()
    text=[x for x in rows if len(x.split())>=4 and x.split()[2] in ('t','T')]
    vm,=[x for x in text if x.endswith('12luaV_execute')]
    text.remove(vm)
    addr,size=map(lambda a:int(a,16),vm.split()[:2])
    if n==0:
        ref=text
        start=addr
    if addr!=start+n or start%4096 or size!=0x68cf or text!=ref:
        raise ValueError((n,hex(addr),hex(size),text==ref))
    hosts[str(n)]=path
hosts['B']=hosts['32']
hosts['C']=Path(os.environ['C'])
frozen=run.SOURCE
out=csv.writer(sys.stdout)
out.writerow(['cpu','round','host','case','ms'])
checks={}
for cpu in (2,3):
    os.sched_setaffinity(0,{cpu})
    rng=random.Random(8320+cpu)
    for i in range(20):
        jobs=[(h,k) for h in hosts for k in ('motion','E0','E7','orders')]
        rng.shuffle(jobs)
        for h,k in jobs:
            run.SOURCE=frozen
            if k in ['E0','E7']:
                body='' if k=='E0' else 'v=v*0.97+(i%13-6)*0.01 x=x+v'
                run.SOURCE=f"""local x,v=17.5,0.25
local t=os.clock()
for i=1,reps do {body} end
print(17,math.floor(x*1e6),os.clock()-t)"""
            n=dict(motion=160,E0=9000000,E7=1300000,orders=400)[k]
            check,ms,err=run.invoke(hosts[h],k,n)
            if err or ms<=0 or checks.setdefault(k,check)!=check:raise ValueError((h,k))
            out.writerow([cpu,i,h,k,ms])
        sys.stdout.flush()
