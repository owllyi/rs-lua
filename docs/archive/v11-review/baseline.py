import csv,sys,hashlib,statistics as st,random
from pathlib import Path
S=Path('../../rs-lua/benchmarks/lua-suite')
sys.path.insert(0,str(S))
import report
m,d=report.read(Path('../v103/data/confirm'))
for p,h in [(S/'run.py',m['runner']),(S/'cases.lua',m['source']),(Path('../v103-final/bin/a'),m['hosts']['a']),(Path('../deps/lua-5.5.1/src/lua'),m['hosts']['C'])]:
 assert hashlib.sha256(p.read_bytes()).hexdigest()==h
print(len(d),m['cpus'])
rng=random.Random(110)
idx=[list(range(20)),list(range(10)),list(range(10,20))]+[[10*b+rng.randrange(10) for b in [0,1] for _ in range(10)] for _ in range(3000)]
cs=m['cases']
core=[k for k in cs if cs[k] not in ['stress','libraries']]
assert len(core)==24
with open('baseline.csv','w') as f:
 w=csv.writer(f);w.writerow(['case','ratio','cpu3','cpu2','low','high'])
 for k in ['core']+list(cs):
  vs=[[d[b,j,c,'a']/d[b,j,c,'C'] for b in (0,1) for j in range(10)] for c in (core if k=='core' else [k])]
  calc=[st.geometric_mean(st.median(v[i] for i in r) for v in vs) for r in idx]
  q=st.quantiles(calc[3:],n=40);w.writerow([k,*[round(x,4) for x in calc[:3]+[q[0],q[-1]]]])
