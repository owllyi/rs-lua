import os,csv,random,subprocess,statistics as st
from pathlib import Path
from workloads import cases
a=Path(os.environ['A'])
programs={'off':a/'bin/lua-switch','type':a/'bin/lua-switch','again':a/'bin/lua-switch'}
samples=['base.type','base.type_table','math.abs','math.max','string.len','string.byte','control.lua_call','ast']
src=Path('benchmarks/lua-suite/cases.lua').read_text()
expected={}
data={}
with open(Path(os.environ['D'])/'data/short.csv','w') as f:
 w=csv.writer(f);w.writerow(['batch','round','case','role','warm','result','seconds'])
 for b in range(2):
  os.sched_setaffinity(0,{2+b});rand=random.Random(432+b)
  for j in range(10):
   for k in rand.sample(samples,len(samples)):
    if k=='ast': code='local case,reps="ast",150\n'+src
    else:
     init,body,*_=cases[k]
     code=f'local function trial(n) {init} local x=0;local t=os.clock();for i=1,n do {body} end return x,os.clock()-t end local warm=trial(20);print(warm,trial(350000))'
    for h in rand.sample(list(programs),3):
     x,y,t=subprocess.check_output([programs[h],'-E','-'],input=code,text=True,env=dict(os.environ,RS_LUA_AUDIT='type' if h=='type' else 'off')).split()
     assert expected.setdefault(k,(x,y))==(x,y) and float(t)>0
     w.writerow([b,j,k,h,x,y,t]);data[b,j,k,h]=float(t)
for k in samples:
 print(k,*[round(st.median(data[b,j,k,h]/data[b,j,k,'off'] for b in range(2) for j in range(10)),4) for h in ('type','again')])
