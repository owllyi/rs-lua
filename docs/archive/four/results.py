import csv,json,math,statistics as st
from collections import defaultdict,Counter
from itertools import permutations
from decimal import Decimal
from pathlib import Path
m=json.load(open('data/meta.json'))
cases=m['cases']
rows=list(csv.DictReader(open('data/time.csv')))
assert len(rows)==5184,len(rows)
out=defaultdict(dict);sums={}
for r in rows:
 j,t,c,h=int(r['batch']),int(r['round']),r['case'],r['host']
 assert int(r['cpu'])==[2,3,3,2][j] and int(r['reps'])==m['reps'][c]
 v=Decimal(r['warm']),Decimal(r['checksum'])
 assert sums.setdefault(c,v)==v and h not in out[j,t,c]
 assert all(float(r[k])>0 for k in ('cpu_ms','wall_ms'))
 out[j,t,c][h]=r
for c in cases:
 for j in range(4):
  order=[list(out[j,t,c]) for t in range(6)]
  assert all(set(row)==set(m['roles']) for row in order)
  assert all(len(set(col))==6 for col in zip(*order))
  assert Counter(p for row in order for p in zip(row,row[1:]))==Counter(permutations(m['roles'],2))
core=[c for c,g in cases.items() if g not in ('stress','libraries')]
assert len(core)==24
groups={'core24':core,'libraries8':[c for c in cases if cases[c]=='libraries'],'stress4':[c for c in cases if cases[c]=='stress'],'all36':list(cases)}
groups.update({k:[c for c in core if cases[c]==k] for k in dict.fromkeys(cases[c] for c in core)})
names=['C','rs','rust','omni']
def calc(clock,js):
 x={}
 for c in cases:
  v=defaultdict(list)
  for j in js:
   for t in range(6):
    z={k:math.log(float(r[clock])) for k,r in out[j,t,c].items()}
    a=(z['C']+z['C2'])/2
    b=(z['rs']+z['rs2'])/2
    for k,q in dict(C=0,rs=b-a,rust=z['rust']-a,omni=z['omni']-a,rs_rust=b-z['rust'],rs_omni=b-z['omni'],rust_omni=z['rust']-z['omni'],Cnoise=z['C2']-z['C'],rsnoise=z['rs2']-z['rs']).items():v[k].append(q)
  x[c]={k:math.exp(st.median(vals)) for k,vals in v.items()}
 for g,cs in groups.items():
  x['group_'+g]={k:st.geometric_mean(x[c][k] for c in cs) for k in x[cs[0]]}
 return x
for clock in ['cpu_ms','wall_ms']:
 full=calc(clock,range(4))
 parts=[calc(clock,[j]) for j in range(4)]
 with open('data/'+clock+'.csv','w') as f:
  w=csv.writer(f);w.writerow(['case','category',*full['combat'],*[k+'_'+str(j+1) for k in names[1:] for j in range(4)]])
  for c in ['group_'+g for g in groups]+list(cases):
   w.writerow([c,cases.get(c,'summary'),*[round(q,6) for q in full[c].values()],*[round(p[c][k],6) for k in names[1:] for p in parts]])
 print(clock)
 for g in list(groups)[:4]:
  c='group_'+g
  print(g,*[round(q,4) for q in full[c].values()])
  if g=='core24':
   for k in names[1:]:print(k,[round(p[c][k],4) for p in parts])
 for k in ['Cnoise','rsnoise']:
  print(k,'median abs %',round(st.median(abs(full[c][k]-1)*100 for c in cases),2))
 print('wins',Counter(min(names,key=full[c].get) for c in core))
