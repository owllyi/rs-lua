from test import *
import bench
roles2=[a+'_'+b for a in ['C','rs','omni'] for b in ['orig','num','reg','both']]
def variant(b):
 s=source
 if b in ('num','both'):s=s.replace('for i,u in ipairs(units) do','for i=1,128 do local u=units[i]')
 if b in ('reg','both'):s=s.replace('local units={}','local inc,dec=3,20; local units={}').replace('u.energy+3','u.energy+inc').replace('u.energy-20','u.energy-dec')
 return s
n=json.load(open('meta.json'))['reps']['combat']*3
ref=None
with open('cross.csv','x') as f:
 w=csv.writer(f);w.writerow('batch cpu round host variant reps warm checksum cpu_ms wall_ms'.split())
 for j,cpu in enumerate([2,3]):
  os.sched_setaffinity(0,{cpu})
  for r,row in enumerate(run.balanced_orders(roles2,12,random.Random(7711+j))):
   for h in row:
    a,b=h.split('_')
    bench.source=variant(b)
    v,ms,wall=invoke(a,'combat',n)
    if ref is None:ref=v
    assert v==ref
    w.writerow([j,cpu,r,a,b,n,*v,ms,wall])
   f.flush()
