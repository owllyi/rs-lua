import csv,collections,json
for name in ['main','focus','cross','confirm']:
 d=collections.defaultdict(list); checks=collections.defaultdict(set)
 for x in csv.DictReader(open(name+'.csv')):
  k=x.get('case','combat')
  d[k,x['batch'],x['round']].append((x['host'],x.get('variant')))
  checks[k].add((x['warm'],x['checksum'],x['reps']))
 assert all(len(v)==1 for v in checks.values())
 for c,j in {(c,j) for c,j,r in d}:
  rows=[v for (a,b,r),v in d.items() if a==c and b==j]
  n=len(rows)
  assert all(len(set(col))==n for col in zip(*rows))
  assert len(set(pair for v in rows for pair in zip(v,v[1:])))==n*(n-1)
 print(name,sum(map(len,d.values())),len(checks),'OK')
