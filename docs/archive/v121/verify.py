from measure import *
for file,n in [('switch',864),('long',1152),('test',4864),('test17',4864),('test83',4864)]:
 rows=list(csv.DictReader(open(file+'.csv')))
 assert len(rows)==n
 if file in ('switch','long'):
  for c in set(x['case'] for x in rows):
   x=next(x for x in rows if x['case']==c)
   assert invoke('C',c,int(x['reps']))[0]==(Decimal(x['warm']),Decimal(x['checksum']))
 else:assert sum(x['host']=='C' for x in rows)==608
print('Verified')
