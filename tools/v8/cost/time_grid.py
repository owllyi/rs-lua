"""Time bytecode in fresh child processes. No Callgrind in timing runs."""
from pathlib import Path
import sys,os,random,resource,csv,subprocess as sp
root,p=map(Path,sys.argv[1:])
hosts={'C':Path(os.environ['C']),'rep':root/'base-0'}
for l in ('0','7131','7132'):
    for h in ('base','field'):
        hosts[h+'-'+l]=root/(h+'-'+l)
def cpu():
    t=resource.getrusage(resource.RUSAGE_CHILDREN)
    return t.ru_utime+t.ru_stime
out=csv.writer(sys.stdout)
out.writerow('cpu round case host sec result'.split())
checks={}
for core in (2,3):
    os.sched_setaffinity(0,{core})
    rng=random.Random(8710+core)
    for i in range(-1,20):
        for k,n in rng.sample([('field',3600000),('array',4000000),('new',650000),('E7',2000000)],4):
            for h in rng.sample(list(hosts),len(hosts)):
                t=cpu()
                res=sp.run([hosts[h],p/(k+'.bin'),str(n)],capture_output=True,timeout=20,check=True)
                elapsed=cpu()-t
                if elapsed<=0 or res.stderr or not res.stdout or checks.setdefault(k,res.stdout)!=res.stdout:
                    raise ValueError((k,h))
                out.writerow([core,i,k,h,elapsed,res.stdout.decode().strip()])
            sys.stdout.flush()
