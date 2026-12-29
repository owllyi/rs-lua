from bench import *
roles={'C':'C','rs':'rs','rust':'rust','omni':'omni','C2':'C','rs2':'rs'}
reps={}
expected={}
os.sched_setaffinity(0,{2})
for c in cases:
 times=[invoke('C',c,16)[1] for _ in range(2)]
 reps[c]=max(1,min(100000,round(16*15/statistics.mean(times))))
 for h in list(roles)[:4]:
  v,_,_=invoke(h,c,reps[c])
  if expected.setdefault(c,v)!=v:raise ValueError((c,h,v,expected[c]))
print('calibrated',reps,flush=True)
json.dump(dict(cases=cases,reps=reps,roles=roles,binaries={k:run.digest(Path('bin')/k) for k in set(roles.values())},fixtures={k:run.digest(v) for k,v in libs.items()},source=run.digest(Path('cases.lua'))),open('data/meta.json','w'),indent=2)
with open('data/time.csv','x') as f:
 w=csv.writer(f);w.writerow('batch cpu round case host reps warm checksum cpu_ms wall_ms'.split())
 for j,cpu in enumerate([2,3,3,2]):
  os.sched_setaffinity(0,{cpu})
  rng=random.Random(55101+j)
  schedules={c:run.balanced_orders(roles,6,rng) for c in cases}
  for r in range(6):
   for c in rng.sample(list(cases),len(cases)):
    for h in schedules[c][r]:
     v,ms,wall=invoke(roles[h],c,reps[c])
     if v!=expected[c]: raise ValueError((c,h,v,expected[c]))
     w.writerow([j,cpu,r,c,h,reps[c],*v,ms,wall])
    f.flush()
  print(j,cpu,'done',flush=True)
