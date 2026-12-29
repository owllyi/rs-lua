import csv,random,statistics as s,math,os
from pathlib import Path
rng=random.Random(19)
D=Path(os.environ['D'])
for name in ['full','second','split','long','fixed']:
 old=name in ['full','second']
 path=D/'data'/name/'time.csv' if old else Path(name+'.csv')
 if not path.exists():continue
 z={}
 for r in csv.DictReader(path.open()):
  if old and r['case']!='join':continue
  z.setdefault((r.get('cpu',r.get('batch')),int(r['round'])),{})[r['host']]=float(r['ms'])
 if len(set(map(len,z.values())))!=1 or len(z)%4:continue
 def avg(d,a):return math.prod(d[h] for h in a.split())**(1/len(a.split()))
 for a,b in [('both','main'),('repeat','main'),('both','repeat'),('lean','main'),('math','main'),('text','main'),('binary','main'),('duplicate','both'),('both duplicate','main repeat')]:
  if not set((a+' '+b).split())<=set(next(iter(z.values()))):continue
  v={k:avg(d,a)/avg(d,b) for k,d in z.items()}
  groups=[[x for (c,i),x in v.items() if c==cpu] for cpu in sorted({k[0] for k in z})]
  blocks=[list(zip(g[::2],g[1::2])) for g in groups]
  boot=[s.median(x for g in blocks for pair in rng.choices(g,k=len(g)) for x in pair) for _ in range(3000)]
  q=s.quantiles(boot,n=40)
  print(name,a,b,*[f'{x-1:+.2%}' for x in [*map(s.median,groups),s.median(v.values()),q[0],q[-1]]])
