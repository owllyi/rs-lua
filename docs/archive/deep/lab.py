import bench
from bench import *
original=source
V={}
def make(c,name,*edits):
 s=original
 for a,b in edits:
  assert a in s,a
  s=s.replace(a,b,1)
 V[c,name]=s
o='objects';p='pool';a='ast'
for c in [o,p,a]:make(c,'base')
direct=('balance=seed','balance=seed,post=account.post')
cache=('local a=setmetatable','local post=account.post; local a=setmetatable')
call=('a:post(i','post(a,i')
reuse=('self.balance=self.balance+amount return self.balance','local b=self.balance+amount self.balance=b return b')
make(o,'own',direct)
make(o,'cached',cache,call)
make(o,'reuse',reuse)
make(o,'cachedReuse',cache,call,reuse)
make(o,'inline',('s=s+a:post(i%7-3)','local d=i%7-3 a.balance=a.balance+d s=s+a.balance'))
make(o,'scalar',('for i=1,4096 do s=s+a:post(i%7-3)','local b=seed; for i=1,4096 do b=b+(i%7-3) s=s+b'))
idx=('local k=i%64','local k=i%64+1')
write=('pool[k]=r','if i<=64 then pool[k]=r end')
read=('s=s+r.id+r.v','s=s+i+v')
val=('r.v=seed*i','local v=seed*i; r.v=v')
arr=('r.id=i\n    r.v=seed*i','r[1]=i\n    r[2]=seed*i')
make(p,'one',idx)
make(p,'first',write)
make(p,'locals',val,read)
make(p,'array',arr,('s=s+r.id+r.v','s=s+r[1]+r[2]'))
make(p,'noFields',('r.id=i\n    r.v=seed*i','local v=seed*i'),read)
make(p,'pre',('local pool,s={},0','local pool,s={},0; for j=0,63 do pool[j]={id=0,v=0} end'),('local r=pool[k] or {}','local r=pool[k]'))
make(p,'noPool',('local pool,s={},0','local pool,s={},0; local one={}'),('local r=pool[k] or {}','local r=one'),('pool[k]=r',''))
make(a,'localType',('local function eval(x)','local type=type; local function eval(x)'))
depth=('eval(x)','eval(x,d)'),('type(x)=="number"','d==0'),('eval(x[1])+eval(x[2])','eval(x[1],d-1)+eval(x[2],d-1)'),('eval(tree)','eval(tree,9)')
make(a,'depth',*depth)
make(a,'noTree',*depth,('eval(x[1],d-1)+eval(x[2],d-1)','eval(x,d-1)+eval(x,d-1)'),('eval(tree,9)','eval(seed,9)'))
make(a,'unroll',('return eval(x[1])+eval(x[2])','local l,r=x[1],x[2]; if type(l)=="number" then return l+r end return eval(l)+eval(r)'))
make(a,'tag',('type(x)=="number"','x==seed'))
make(a,'pre',('function cases.ast(seed)','local trees={}; for j=17,23 do local t=j; for i=1,9 do t={t,t} end trees[j]=t end; function cases.ast(seed)'),('local tree=seed\n  for i=1,9 do tree={tree,tree} end','local tree=trees[seed]'))
if __name__=='__main__':
 ref={}
 with open('time.csv','x') as f:
  w=csv.writer(f);w.writerow('batch cpu round case variant host reps warm sum ms wall'.split())
  for j,cpu in enumerate([2,3,3,2]):
   os.sched_setaffinity(0,{cpu});rng=random.Random(113+j)
   order={k:run.balanced_orders(['C','rs','omni'],6,rng) for k in V}
   for r in range(6):
    for k in rng.sample(list(V),len(V)):
     c,v=k;bench.source=V[k];n={'objects':44,'pool':170,'ast':310}[c]
     for h in order[k][r]:
      check,t,u=invoke(h,c,n)
      assert check==ref.setdefault(c,check),(k,h,check,ref[c])
      w.writerow([j,cpu,r,c,v,h,n,*check,t,u])
    f.flush();print(j,r,flush=True)
