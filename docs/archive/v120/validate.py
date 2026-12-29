import csv,collections,sys
for name in sys.argv[1:]:
 x=collections.defaultdict(list);refs={}
 for r in csv.DictReader(open(name+'.csv')):
  c=r['case'];v=(r['reps'],r['warm'],r['checksum']);assert refs.setdefault(c,v)==v
  x[c,r['batch'],r['round']].append(r['host'])
 expected={'isw':864,'tsw':720,'suite':4608,'float':512,'confirm':768,'holdout':384}.get(name,1152 if name.startswith('field') else 2592)
 for c,j in {(k[0],k[1]) for k in x}:
  rows=[v for (cc,jj,t),v in x.items() if cc==c and jj==j]
  n=len(rows)
  assert all(len(r)==n and len(set(r))==n for r in rows)
  assert all(len(set(r))==n for r in zip(*rows))
  assert len({p for r in rows for p in zip(r,r[1:])})==n*(n-1)
 count=sum(map(len,x.values()))
 print(name,count,len(refs))
 assert count==expected
