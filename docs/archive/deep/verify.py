from bench import *
from collections import defaultdict
for name,n,k in [('time',3,6),('switch',8,8)]:
 d=defaultdict(list);z={}
 for x in csv.DictReader(open(name+'.csv')):
  c=x['case'];g=c+(x['variant'] if name=='time' else '')
  d[g,x['batch'],x['round']].append(x['host'] if name=='time' else x['variant'])
  val=(Decimal(x['warm']),Decimal(x['sum']))
  if c not in z:z[c]=invoke('C',c,int(x['reps']))[0]
  assert val==z[c]
 assert len(d)==4*k*(22 if n==3 else 3)
 for g,j in {(g,j) for g,j,r in d}:
  rows=[v for (a,b,r),v in d.items() if (a,b)==(g,j)]
  assert len(rows)==k and all(len(set(row))==n for row in rows)
  assert all(len(set(col))==n for col in zip(*rows))
  assert len(set(pair for row in rows for pair in zip(row,row[1:])))==n*(n-1)
 print(name,len(d)*n,z)
