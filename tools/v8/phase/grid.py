"""Validate text placement and time both compiler policies on four phases."""
import csv,os,sys,random,subprocess as sp
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[3]/'benchmarks/lua-suite'))
from run import invoke, EXTRA, LIBS
hosts={'C':Path(os.environ['C'])}
for policy,folder in zip('AB',sys.argv[1:3],strict=True):
    for n in (0,16,32,48):
        path=Path(folder)/f'vm{n}'
        lines=sp.check_output(['nm','-Sn',path],text=True).splitlines()
        text=[l for l in lines if len(l.split())>=4 and l.split()[2] in ('t','T')]
        vm,=[l for l in text if l.endswith('12luaV_execute')]
        text.remove(vm)
        addr,size=map(lambda x:int(x,16),vm.split()[:2])
        if n==0:
            ref=text,size
        if addr%4096!=n or (text,size)!=ref:raise ValueError(path)
        print(policy,n,hex(addr),size,len(text),file=sys.stderr)
        hosts[policy+str(n)]=path
hosts['rep']=hosts['A0']
classic,=Path(os.environ['PACK']).glob((LIBS|EXTRA)['classic'])
out=csv.writer(sys.stdout)
out.writerow('cpu round host case ms'.split())
checks={}
for cpu in (2,3):
    os.sched_setaffinity(0,{cpu})
    rng=random.Random(8570+cpu)
    for i in range(20):
        for k,n in rng.sample([('matrix',600),('motion',290),('ast',1469),('classic',780)],4):
            for h in rng.sample(list(hosts),len(hosts)):
                result,ms,err=invoke(hosts[h],k,n,classic if k=='classic' else None)
                if err or ms<=0 or checks.setdefault(k,result)!=result:raise ValueError((k,h))
                out.writerow([cpu,i,h,k,ms])
            sys.stdout.flush()
