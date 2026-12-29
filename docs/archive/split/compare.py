import random,statistics as st,sys,os,csv
from pathlib import Path
sys.path.insert(0,os.environ['R']+'/benchmarks/lua-suite')
import report
rng=random.Random(491)
with open('data/effects.csv','w') as f:
 w=csv.writer(f)
 w.writerow('group case role reference batch0 batch1 pooled lo hi'.split())
 for group in ['split','full','focus']:
  m,d=report.read(Path('data')/group)
  pairs={'split':[('G','base'),('ITDG','ITD'),('ITDYG','ITDG'),('ITDYGA','ITDYG')],'full':[('final','base'),('repeat','base'),('final','old')],'focus':[('ITD','base'),('final','base'),('final','ITD'),('repeat','base'),('i3','zero'),('i4','i3'),('i5','i4'),('i5scan','i5'),('i5scan','i3')]}[group]
  for c in ('template','middleclass'):
   for a,b in pairs:
    n=m['rounds']
    v=[[d[i,j,c,a]/d[i,j,c,b] for j in range(n)] for i in range(2)]
    q=st.quantiles([st.median(rng.choices(v[0],k=n)+rng.choices(v[1],k=n)) for _ in range(4000)],n=40)
    row=[group,c,a,b,*[round(x,4) for x in [*map(st.median,v),st.median(v[0]+v[1]),q[0],q[-1]]]]
    w.writerow(row)
    if group=='focus': print(*row)
