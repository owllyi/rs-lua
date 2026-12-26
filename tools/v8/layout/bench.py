"""CPU time in the frozen suite. Include real binaries and duplicate."""
import csv,os,sys,random
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parents[3]/'benchmarks/lua-suite'))
from run import invoke
root,old,c=map(Path,sys.argv[1:4])
hosts={'C':c,'B':old/'base-7131','K':old/'cache-7131','repeat':old/'base-7131'}
for h in ('base','cache'):
    for p in [0,16,32,48,64,128,160,192,4096,3936]:
        hosts[h+str(p)]=root/f'{h}-{p}'
out=csv.writer(sys.stdout)
out.writerow(['cpu','round','host','case','ms'])
checks={}
for cpu in (2,3):
    rng=random.Random(8310+cpu)
    os.sched_setaffinity(0,{cpu})
    for i in range(20):
        for h in rng.sample(list(hosts),len(hosts)):
            key='motion'
            result,ms,err=invoke(hosts[h],key,220)
            if err or ms<=0 or checks.setdefault(key,result)!=result:raise ValueError(h)
            out.writerow([cpu,i,h,key,ms])
        sys.stdout.flush()
