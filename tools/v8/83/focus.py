"""Separate controls, standard and held-out type inputs."""
import sys,os,random,csv,subprocess
from pathlib import Path

root,c=map(Path,sys.argv[1:])
hosts={'C':c}
for l in os.environ.get('V83_LAYOUTS','0,7131,7132').split(','):
    for h in ('base','cache','pre'):
        hosts[h+'-'+l]=root/(h+'-'+l)
scripts={'kind':'local f=type; local x; for i=1,n do x=f(i) end; return x',
'mixed':'''local a={1,false,{},'str',print,coroutine.create(print),io.stdout}
local s=0; local f=type; for i=1,n do s=s+#f(a[i%7+1]) end; return s''',
'abs':'local f=math.abs; local s=0; for i=1,n do s=s+f(-i) end; return s',
'strings':'''local s=0;for i=1,n do s=s+#('dyn'..(i%1301)) end; return s'''}
def run(h,k,n):
    code='local function test(n) '+scripts[k]+' end; test(500); collectgarbage(); local t=os.clock(); local x=test('+str(n)+');print(x,os.clock()-t)'
    a,t=subprocess.check_output([hosts[h],'-E','-'],input=code,text=True,timeout=20).split()
    assert float(t)>0 and checks.setdefault((k,n),a)==a
    return float(t)
checks={}
sizes={k:max(1,round(4000/run('C',k,100000))) for k in scripts}
out=csv.writer(sys.stdout)
out.writerow('batch round case host reps sec'.split())
for b in range(2):
    os.sched_setaffinity(0,{b+2})
    rng=random.Random(830+b)
    for i in range(10):
        for k in rng.sample(list(scripts),4):
            for h in rng.sample(list(hosts),len(hosts)):
                out.writerow([b,i,k,h,sizes[k],run(h,k,sizes[k])])
            sys.stdout.flush()
