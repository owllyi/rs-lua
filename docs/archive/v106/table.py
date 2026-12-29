import csv,sys
for name in sys.argv[1:]:
 d={}
 for r in csv.DictReader(open('data/'+name+'.csv')):
  if r['batch']=='all' and r['level']!='group' or r['batch']=='all' and r['name']=='stress':
   d.setdefault(r['host'],{})[r['name']]=float(r['ratio'])-1
 keys=['core','extended','stress','combat','motion','matrix','hot','join','template','middleclass']
 print('|'+name+'|'+'|'.join(keys)+'|')
 print('|---|'+'---:|'*len(keys))
 for k,v in d.items():
  print('|'+k+'|'+'|'.join(f'{v[j]:+.2%}' for j in keys)+'|')
