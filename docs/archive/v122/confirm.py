from measure import *
batch('confirm',{h+s:(h,0) for h in ['base','tm'] for s in 'ab'},cases,[2,3,3,2],1.35)
ref={}
for x in csv.DictReader(open('confirm.csv')):
 c=x['case'];n=int(x['reps'])
 if c not in ref:ref[c]=invoke('C',c,n)[0]
 assert ref[c]==(Decimal(x['warm']),Decimal(x['checksum']))
print('verified',len(ref))
