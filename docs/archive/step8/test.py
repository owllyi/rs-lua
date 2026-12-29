from bench import *
def mask(a):return sum(1<<x for x in a)
q=mask(range(86,111))
roles={'C':0,'rs':0,'omni':0,'on':0,'repeat':0,'noQ':q,'noI':0,'both':q}
def setup(h,m):
 os.environ['DROP_OP']=str(m)
 for k,b in [('NO_IP',h in ('both','noI','pair')),('NO_FLOAT',m==q or h=='other')]:
  if b:os.environ[k]='1'
  else:os.environ.pop(k,None)
def test(name,roles,cs,cpus,scale):
 reps=json.load(open('meta.json'))['reps']
 expected={}
 with open(name+'.csv','x') as f:
  w=csv.writer(f);w.writerow('batch cpu round case host reps warm checksum cpu_ms wall_ms'.split())
  for j,cpu in enumerate(cpus):
   os.sched_setaffinity(0,{cpu})
   rng=random.Random(31015+j+scale)
   schedules={c:run.balanced_orders(roles,len(roles),rng) for c in cs}
   for r in range(len(roles)):
    for c in rng.sample(list(cs),len(cs)):
     for h in schedules[c][r]:
      setup(h,roles[h])
      n=reps[c]*scale
      v,ms,wall=invoke(h if h in ['C','rs','omni'] else 'sw',c,n)
      assert expected.setdefault(c,v)==v,(h,c,v,expected[c])
      w.writerow([j,cpu,r,c,h,n,*v,ms,wall])
     f.flush()
    print(j,cpu,r,flush=True)
if __name__=='__main__':test('main',roles,cases,[2,3],1)
