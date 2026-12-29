from bench import *
from collections import defaultdict
d=defaultdict(list); z={}
for x in csv.DictReader(open('paired.csv')):
 c=x['case']
 d[c,x['batch'],x['round']].append((x['host'],x['variant']))
 if c not in z:z[c]=invoke('C',c,int(x['reps']))[0]
 assert z[c]==(Decimal(x['warm']),Decimal(x['sum']))
assert len(d)==64
for g,j in {(g,j) for g,j,r in d}:
 rows=[v for (a,b,r),v in d.items() if (a,b)==(g,j)]
 assert len(rows)==8 and all(len(set(row))==8 for row in rows)
 assert all(len(set(col))==8 for col in zip(*rows))
 assert len(set(pair for row in rows for pair in zip(row,row[1:])))==56
print('paired OK',z)
