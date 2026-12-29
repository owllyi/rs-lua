import os,sys,math,random,csv
from pathlib import Path
from statistics import median,quantiles
sys.path.insert(0,os.environ['S'])
from report import read
raw=[read(Path('data/'+b)) for b in ['one','two']]
m=raw[0][0]
core=[c for c,g in m['cases'].items() if g not in ('libraries','stress')]
groups=dict.fromkeys(['call','frame','resume','combo'],'routing objects closure ast')
rng=random.Random(2601)
draws=[[8*j+rng.randrange(8) for j in range(4) for _ in range(8)] for _ in range(2000)]
out=csv.writer(sys.stdout)
out.writerow(['role','group','change_pct','low','high'])
for h in [*groups,'repeat','combo-call']:
 data={c:[math.log(d[b,r,c,'combo']/d[b,r,c,'call']) if h=='combo-call' else math.log(d[b,r,c,h]/(d[b,r,c,'base'] if h=='repeat' else math.sqrt(d[b,r,c,'base']*d[b,r,c,'repeat']))) for _,d in raw for b in range(2) for r in range(8)] for c in m['cases']}
 def measure(keys,idx):
  return 100*math.expm1(sum(median([data[c][i] for i in idx]) for c in keys)/len(keys))
 for label,keys in [('core',core),('libraries',[c for c,g in m['cases'].items() if g=='libraries']),('stress','small hot wide skew'.split()),('target',groups.get(h,'routing objects closure ast').split())]+[(c,[c]) for c in 'orders matrix template middleclass routing objects closure ast'.split()]:
  if not keys:continue
  q=quantiles([measure(keys,idx) for idx in draws],n=40)
  out.writerow([h,label,*[round(v,2) for v in (measure(keys,range(32)),q[0],q[-1])]])
