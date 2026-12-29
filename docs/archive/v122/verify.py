from combo import *
ref={}
for suffix in ('','17','83'):
 rows=list(csv.DictReader(open('combo'+suffix+'.csv')))
 assert len(rows)==2736
 for x in rows:
  c=x['case'];n=int(x['reps'])
  if (c,n) not in ref:ref[c,n]=invoke('C',c,n)[0]
  assert ref[c,n]==(Decimal(x['warm']),Decimal(x['checksum']))
print('C verified',len(ref))
