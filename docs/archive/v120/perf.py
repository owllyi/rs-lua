from bench import *
reps=json.load(open('meta.json'))['reps']
def batch(name,roles,items,cpus,scale):
 ref={}
 with open(name+'.csv','x') as f:
  w=csv.writer(f);w.writerow('batch cpu round case host reps warm checksum ms wall'.split())
  for j,cpu in enumerate(cpus):
   os.sched_setaffinity(0,{cpu});rng=random.Random(name+str(j))
   order={c:run.balanced_orders(roles,len(roles),rng) for c in items}
   for r in range(len(roles)):
    for c in rng.sample(list(items),len(items)):
     n=max(1,round(reps[c]*scale))
     for h in order[c][r]:
      exe,mode=roles[h];os.environ['MODE']=str(mode)
      val,t,u=invoke(exe,c,n)
      assert ref.setdefault(c,val)==val,(h,c,val)
      w.writerow([j,cpu,r,c,h,n,*val,t,u])
     f.flush()
   print(name,j,flush=True)
if __name__=='__main__':
 for h,items in [('i','combat events spatial path scheduler motion'),('t','ast dkjson middleclass semver motion')]:
  batch(h+'sw',{str(i)+s:(h+'sw',i) for i in range(3) for s in 'ab'},items.split(),[2,3,3,2],1.1)
 for suffix in ['','17','83']:
  roles={h+s:(h+suffix,0) for h in ['base','i','t'] for s in 'ab'}
  if not suffix:roles.update(C=('C',0),C2=('C',0))
  batch('suite'+suffix,roles,cases,[2,3] if suffix!='17' else [3,2],.62)
