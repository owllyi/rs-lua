from pathlib import Path
import os,sys,statistics as st,random
sys.path.insert(0,os.environ['S'])
import report
rng=random.Random(2026)
for batch in ['compact','confirm']:
 m,d=report.read(Path('data/'+batch))
 cases=[c for c,g in m['cases'].items() if g not in ['libraries','stress']]
 for target in ['core','motion','combat','join','template','small']:
  vals=[[d[b,j,c,'ad']/(d[b,j,c,'base']*d[b,j,c,'repeat'])**.5 for b in range(2) for j in range(10)] for c in (cases if target=='core' else [target])]
  def calc(ids):return st.geometric_mean(st.median(v[i] for i in ids) for v in vals)
  q=st.quantiles([calc([b*10+rng.randrange(10) for b in range(2) for _ in range(10)]) for _ in range(3000)],n=40)
  print(batch,target,*[f'{x-1:+.2%}' for x in (calc(range(20)),q[0],q[-1])])
