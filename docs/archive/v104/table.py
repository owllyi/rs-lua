import csv
def read(batch):
 return {(r['name'],r['host']):float(r['ratio'])-1 for r in csv.DictReader(open('data/'+batch+'.csv')) if r['batch']=='all' and r['level']!='group' or r['batch']=='all' and r['name']=='stress'}
a,b,c=map(read,['solo','joint','second'])
print('|项目|A 单测|I 同批|A 同批|IA 同批|A 复测|IA 复测|\n|---|---:|---:|---:|---:|---:|---:|')
for k in ['core','extended','stress']+[k for k,h in a if h=='a' and k not in ('core','extended','stress')]:
 print('|'+k+'|'+'|'.join(f'{v[k,h]:+.2%}' for v,h in [(a,'a'),(b,'i'),(b,'a'),(b,'ia'),(c,'a'),(c,'ia')])+'|')
