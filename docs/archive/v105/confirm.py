import sys,random,os,csv
from pathlib import Path
sys.path.insert(0,os.environ['S'])
import run
original=run.SOURCE
run.SOURCE=run.SOURCE.replace('local fn=assert(cases[case])','''local arr={}
for i=1,128 do arr[i]=i end
function cases.iter(seed) for j=1,48 do for _,v in ipairs(arr) do seed=seed+v end end return seed end
function cases.nums(seed) for j=1,48 do for k=1,128 do seed=seed+arr[k] end end return seed end
local fn=assert(cases[case])''')
extra=run.SOURCE
roles={h:(h,'off') for h in ['base','ia','base-move','ia-move']}
for suffix in ['std','move']:
 for mode in ['off','a','i','ia','repeat']:
  roles[suffix+mode]=('switch-'+suffix,'off' if mode=='repeat' else mode)
cases=sys.argv[2:]
reps={};refs={}
for case in cases:
 run.SOURCE=extra if case in ("iter","nums") else original
 _,ms,err=run.invoke(os.environ['C'],case,15)
 n=reps[case]=max(2,round(15*float(sys.argv[1])/ms))
 refs[case]=run.invoke(os.environ['C'],case,n)[0]
with open('data/'+os.environ['LABEL']+'.csv','x') as f:
 w=csv.writer(f);w.writerow('cpu round case role exe flag reps warm checksum ms'.split())
 for cpu in [3,2]:
  os.sched_setaffinity(0,{cpu})
  rand=random.Random(cpu+int(sys.argv[1])*47)
  for j in range(int(os.environ['N'])):
   for case in rand.sample(cases,len(cases)):
    run.SOURCE=extra if case in ("iter","nums") else original
    for role in rand.sample(list(roles),len(roles)):
     exe,flag=roles[role];os.environ['RS_ITER']=flag
     check,t,err=run.invoke(str(Path('bin',exe).resolve()),case,reps[case])
     assert check==refs[case] and t>0 and not err,(case,role,check,err)
     w.writerow([cpu,j,case,role,exe,flag,reps[case],*check,t])
    f.flush()
