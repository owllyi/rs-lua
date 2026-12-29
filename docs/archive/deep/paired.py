from lab import *
V.clear()
for name,extra in [('control',''),('type','local t=type(x);'),('check','local t=type(x)=="number";'),('get','local t=x[1];')]:
 make(a,name,*depth,('if d==0 then return x end',('if d==0 then return x end '+extra if name=='get' else extra+' if d==0 then return x end')))
for name,extra in [('control',''),('write','r.id=i; r.v=v;'),('read','local x,y=r.id,r.v;'),('both','r.id=i; r.v=v;local x,y=r.id,r.v;')]:
 make(p,name,('local pool,s={},0','local pool,s={},0; for j=0,63 do pool[j]={id=0,v=0} end'),('r.id=i\n    r.v=seed*i','local v=seed*i; '+extra),read)
with open('paired.csv','x') as f:
 w=csv.writer(f);w.writerow('batch cpu round case variant host reps warm sum ms wall'.split())
 for j,cpu in enumerate([3,2,2,3]):
  os.sched_setaffinity(0,{cpu});rng=random.Random(201+j)
  orders={c:run.balanced_orders([(h,v) for h in ['rs','omni'] for k,v in V if c==k],8,rng) for c in [p,a]}
  for r in range(8):
   for c in rng.sample([p,a],2):
    n=390 if c==a else 245
    for h,v in orders[c][r]:
     bench.source=V[c,v];z,t,u=invoke(h,c,n)
     w.writerow([j,cpu,r,c,v,h,n,*z,t,u])
   f.flush()
