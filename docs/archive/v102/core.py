from pathlib import Path
import csv,os,sys,random,statistics as st
sys.path.insert(0,os.environ['R']+'/benchmarks/lua-suite')
import report
m,d=report.read(Path('data/full'))
rng=random.Random(612)
n=m['rounds']
cases=[k for k,v in m['cases'].items() if v not in ['libraries','stress']]
assert len(cases)==24
with open('data/core.csv','w') as f:
 w=csv.writer(f);w.writerow('role ref ratio p025 p975'.split())
 for a,b in [('both','main'),('both','lean'),('repeat','main'),('math','main'),('both','math')]:
  vals=[[d[i,j,c,a]/d[i,j,c,b] for i in range(2) for j in range(n)] for c in cases]
  def calc(start):return st.geometric_mean(st.median(v[i] for i in start) for v in vals)
  q=st.quantiles([calc([i*n+rng.randrange(n) for i in range(2) for _ in range(n)]) for _ in range(3000)],n=40)
  w.writerow([a,b,calc(range(n*2)),q[0],q[-1]])
