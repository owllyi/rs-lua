import csv, math, os, sys
from collections import Counter,defaultdict
from itertools import permutations
from pathlib import Path
from statistics import median,mean,quantiles
sys.path.insert(0,os.environ['S'])
from report import read

def load(name):
 root=Path('data')/name
 m,d=read(root)
 assert m['hosts']['base']==m['hosts']['repeat']
 order=defaultdict(list)
 for r in csv.DictReader(open(root/'time.csv')):
  order[int(r['batch']),int(r['round']),r['case']].append(r['host'])
 if m['balanced']:
  for b in range(2):
   for c in m['cases']:
    rows=[order[b,i,c] for i in range(4)]
    assert all(len(set(col))==4 for col in zip(*rows))
    assert Counter(p for row in rows for p in zip(row,row[1:]))==Counter(permutations(m['hosts'],2))
 return m,d,list(order)

def pct(x):return 100*math.expm1(x)
runs={s:load(s) for s in ('random1','balanced1','balanced2','random2')}
for i in '12':
 x,y=runs['random'+i],runs['balanced'+i]
 assert x[2]==y[2] and x[0]['hosts']==y[0]['hosts']
m=x[0]
groups={g:[c for c,v in m['cases'].items() if v==g] for g in ['libraries','stress']}
groups['core']=[c for c,v in m['cases'].items() if v not in groups]
assert len(groups['core'])==24
w=csv.writer(sys.stdout)
w.writerow('run role core libraries stress abs_median abs_p90 orders template middleclass matrix'.split())
detail=csv.writer(open('data/detail.csv','w'))
detail.writerow(['run','role','case','pct'])
for name in [*runs,'random','balanced','all']:
 selected=[v for k,v in runs.items() if k.startswith(name) or name=='all']
 for h in ('repeat','a','b'):
  def obs(d,i,j,c):
   a=d[i,j,c,'base']
   b=d[i,j,c,'repeat']
   return math.log(d[i,j,c,h]/(a if h=='repeat' else math.sqrt(a*b)))
  vals={c:median(obs(d,i,j,c) for _,d,_ in selected for i in range(2) for j in range(4)) for c in m['cases']}
  for c,v in vals.items():detail.writerow([name,h,c,round(pct(v),3)])
  errors=[abs(pct(v)) for v in vals.values()]
  row=[pct(mean(vals[c] for c in groups[g])) for g in ['core','libraries','stress']]
  row.extend([median(errors),quantiles(errors,n=10,method='inclusive')[8]])
  row.extend(pct(vals[c]) for c in ['orders','template','middleclass','matrix'])
  w.writerow([name,h,*[round(v,2) for v in row]])
