import csv,random,statistics as st,subprocess,os
from pathlib import Path
from workloads import cases
exes={'main':os.environ['B'], **{k:'bin/'+k for k in ('both','math','binary','text','lean')}}
roles=list(exes)
z={};expected={}
ns={k: (5000 if k.endswith(('sparse','sparse_iter','find_pattern')) else 35000 if k.endswith(('gsub','gmatch','format')) else 310000 if k.startswith('math.') else 95000) for k in cases if k.startswith('string.') or k in ('math.maxmixed','math.reverse','math.minmixed','math.large')}
with open('data/micro-time.csv','w') as f:
 w=csv.writer(f);w.writerow('cpu round case role warm result sec'.split())
 for cpu in (2,3):
  os.sched_setaffinity(0,{cpu});rand=random.Random(301+cpu)
  for i in range(8):
   for k in rand.sample(list(ns),len(ns)):
    init,body=cases[k][:2]
    src=f'local function trial(n) {init} local x=0;collectgarbage("collect");local t0=os.clock();for i=1,n do {body} end return x,os.clock()-t0 end local warm=trial(23);print(warm,trial({ns[k]}))'
    for h in rand.sample(roles,len(roles)):
     a,b,t=subprocess.check_output([exes[h],'-E','-'],input=src,text=True).split()
     assert float(t)>0 and expected.setdefault(k,(a,b))==(a,b)
     z[cpu,i,k,h]=float(t);w.writerow([cpu,i,k,h,a,b,t])
   f.flush()
with open('data/micro-summary.csv','w') as f:
 w=csv.writer(f);w.writerow('case role ref cpu2 cpu3 pooled p025 p975'.split())
 for k in ns:
  for a,b in [('both','main'),('both','lean'),('both','math'),('binary','math'),('text','math')]:
   v=[[z[cpu,i,k,a]/z[cpu,i,k,b] for i in range(8)] for cpu in [2,3]]
   q=st.quantiles([st.median(rand.choices(v[0],k=8)+rand.choices(v[1],k=8)) for _ in range(2000)],n=40)
   w.writerow([k,a,b,*[round(n,4) for n in (st.median(v[0]),st.median(v[1]),st.median(v[0]+v[1]),q[0],q[-1])]])
