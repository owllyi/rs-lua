from measure import *
names=['base','t','a','m','am','ta','tm','tam']
items='ast motion closure middleclass orders matrix fp mix'.split()
batch('focus',{h:(h,0) for h in names},items,[3,2,2,3],1.35)
ref={}
for x in csv.DictReader(open('focus.csv')):
 c=x['case'];n=int(x['reps'])
 if c not in ref:ref[c]=invoke('C',c,n)[0]
 assert ref[c]==(Decimal(x['warm']),Decimal(x['checksum']))
print('verified',len(ref))
