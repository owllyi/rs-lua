from bench import *
cfg={'objects':dict(meta=1,lua=4,setField=8,getField=32,ret94=-94,combo=45),
'pool':dict(setField=8,getField=32,setInt=16,getInt=64,fields=40,combo=120),
'ast':dict(lua=4,light=128,allcall=2,getI=256,ret95=-95,combo=258)}
with open('switch.csv','x') as f:
 w=csv.writer(f);w.writerow('batch cpu round case variant host reps warm sum ms wall'.split())
 for c,m in cfg.items():m.update(on=0,repeat=0)
 for j,cpu in enumerate([3,2,2,3]):
  os.sched_setaffinity(0,{cpu});rng=random.Random(881+j)
  orders={c:run.balanced_orders(m,8,rng) for c,m in cfg.items()}
  for r in range(8):
   for c in rng.sample(list(cfg),3):
    n={'objects':56,'pool':210,'ast':390}[c]
    for v in orders[c][r]:
     x=cfg[c][v];os.environ['LAB']=str(max(x,0));os.environ['DROP_OP']=str(1<<-x if x<0 else 0)
     z,t,u=invoke('lab2',c,n)
     w.writerow([j,cpu,r,c,v,'lab',n,*z,t,u])
   f.flush();print(j,r,flush=True)
