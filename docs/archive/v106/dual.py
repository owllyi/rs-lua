from pathlib import Path
import sys,os,csv,statistics as st,random
sys.path.insert(0,os.environ['S'])
import report
rng=random.Random(991)
with open('data/summary.csv','w') as out:
 w=csv.writer(out);w.writerow('batch host ref case median low high'.split())
 for batch in sys.argv[1:]:
  m,d=report.read(Path('data/'+batch))
  groups=m['cases']
  core=[k for k,v in groups.items() if v not in ['stress','libraries']]
  for h in ['base-anchor','ia-anchor','ad-anchor','a-anchor']:
   if h in ('base','repeat'):continue
   for ref in ['dual']:
    vs={k:[d[b,j,k,h]/((d[b,j,k,'base']*d[b,j,k,'repeat'])**0.5 if ref=='dual' else d[b,j,k,ref]) for b in (0,1) for j in range(10)] for k in groups}
    for key in ['core','stress','combat','motion','matrix','path','spatial','hot','small','config','middleclass','join']:
     cases=core if key=='core' else [k for k,v in groups.items() if v=='stress'] if key=='stress' else [key]
     def calc(ids):return st.geometric_mean(st.median(vs[c][i] for i in ids) for c in cases)
     q=st.quantiles([calc([10*b+rng.randrange(10) for b in (0,1) for _ in range(10)]) for _ in range(1500)],n=40)
     w.writerow([batch,h,ref,key,*[round(t,5) for t in (calc(range(20)),q[0],q[-1])]])
