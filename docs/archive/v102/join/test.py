import os,sys,random,csv
from pathlib import Path
sys.path.insert(0,os.environ['R']+'/benchmarks/lua-suite')
import run
D=Path(os.environ['D'])
hosts={h:Path(os.environ['B']) if h in ('main','repeat') else D/'bin'/h for h in 'main repeat lean math text binary both'.split()}
for label,cpus,reps,n,keys in [('split',[2,3],120,20,list(hosts)),('long',[3,2],320,32,['main','repeat','both','duplicate'])]:
 hosts['duplicate']=hosts['both']
 ref,_,err=run.invoke(Path(os.environ['LUA_SRC'])/'lua','join',reps)
 assert not err
 with open(label+'.csv','x') as f:
  w=csv.writer(f);w.writerow('cpu round order host reps warm checksum ms'.split())
  for cpu in cpus:
   os.sched_setaffinity(0,{cpu});rng=random.Random(179*cpu+reps)
   for i in range(n):
    order=rng.sample(keys,len(keys)) if i%2==0 else order[::-1]
    for j,h in enumerate(order):
     check,t,e=run.invoke(hosts[h],'join',reps)
     assert check==ref and t>0 and not e
     w.writerow([cpu,i,j,h,reps,*check,t])
    f.flush()
