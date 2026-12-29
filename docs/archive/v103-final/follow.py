import sys,os,random,statistics as st,csv
from pathlib import Path
sys.path.insert(0,os.environ['S'])
import run
hosts={'base':'base','repeat':'base','a':'a'}
libs=run.LIBS|run.EXTRA
cases='toml classic config template spatial combat'.split()
z={};params={}
for k in cases:
 lib=next((Path(os.environ['A'])/'pack').glob(libs[k])).resolve() if k in libs else None
 n=round(8*38/run.invoke(str(Path('bin/base').resolve()),k,8,lib)[1])
 params[k]=(n,lib,run.invoke(os.environ['LUA_SRC']+'/lua',k,n,lib)[0])
with open('data/follow.csv','w') as f:
 w=csv.writer(f);w.writerow('cpu round case role reps warm checksum ms'.split())
 for c in (3,2):
  os.sched_setaffinity(0,{c});rng=random.Random(103+c)
  for i in range(12):
   for k in rng.sample(cases,len(cases)):
    n,lib,ref=params[k]
    for h in rng.sample(list(hosts),3):
     check,t,err=run.invoke(str(Path('bin',hosts[h]).resolve()),k,n,lib)
     assert check==ref and not err and t>0
     w.writerow([c,i,k,h,n,*check,t]);z[c,i,k,h]=t
for k in cases:
 a,b=[[z[c,i,k,'a']/(z[c,i,k,'base']*z[c,i,k,'repeat'])**0.5 for i in range(12)] for c in (3,2)]
 q=st.quantiles([st.median(rng.choices(a,k=12)+rng.choices(b,k=12)) for j in range(3000)],n=40)
 print(k,*[f'{x-1:+.2%}' for x in [st.median(a+b),q[0],q[-1]]])
