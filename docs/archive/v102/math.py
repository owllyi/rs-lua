import csv,random,statistics as st,subprocess,os
from pathlib import Path
from workloads import cases
exes={'main':os.environ['B'],'repeat':os.environ['B'],'math':'bin/math','lean':'bin/lean'}
roles=list(exes)
z={};expected={}
ns={'math.max':850000,'math.min':850000,'math.maxmixed':700000,'math.maxthree':700000,'math.maxfloat':700000,'math.reverse':700000,'math.minmixed':700000,'math.large':500000,'control.lua_call':1000000}
with open('data/math-time.csv','w') as f:
 w=csv.writer(f);w.writerow('cpu round case role warm result sec'.split())
 for cpu in (2,3):
  os.sched_setaffinity(0,{cpu});rand=random.Random(301+cpu)
  for i in range(12):
   for k in rand.sample(list(ns),len(ns)):
    init,body=cases[k][:2]
    src=f'local function trial(n) {init} local x=0;collectgarbage("collect");local t0=os.clock();for i=1,n do {body} end return x,os.clock()-t0 end local warm=trial(23);print(warm,trial({ns[k]}))'
    for h in rand.sample(roles,len(roles)):
     a,b,t=subprocess.check_output([exes[h],'-E','-'],input=src,text=True).split()
     assert float(t)>0 and expected.setdefault(k,(a,b))==(a,b)
     z[cpu,i,k,h]=float(t);w.writerow([cpu,i,k,h,a,b,t])
   f.flush()
with open('data/math-summary.csv','w') as f:
 w=csv.writer(f);w.writerow('case role ref cpu2 cpu3 pooled p025 p975'.split())
 for k in ns:
  for a,b in [('math','main'),('math','lean'),('lean','main'),('repeat','main')]:
   v=[[z[cpu,i,k,a]/z[cpu,i,k,b] for i in range(12)] for cpu in [2,3]]
   q=st.quantiles([st.median(rand.choices(v[0],k=12)+rand.choices(v[1],k=12)) for _ in range(2000)],n=40)
   w.writerow([k,a,b,*[round(n,4) for n in (st.median(v[0]),st.median(v[1]),st.median(v[0]+v[1]),q[0],q[-1])]])
