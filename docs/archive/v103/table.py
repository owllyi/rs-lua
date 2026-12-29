import csv
def table(out):
 def rows(f):
  return {(r['level'],r['name'],r['host']):float(r['ratio'])-1 for r in csv.DictReader(open('data/'+f+'.csv')) if r['batch']=='all'}
 x,y=map(rows,['compact','confirm'])
 print('|项目|a 首批对照¹|a 确认|d 初测|d 确认|ad 初测|ad 确认|')
 print('|---|---:|---:|---:|---:|---:|---:|')
 for l,k in [('total','core'),('total','extended'),('group','stress')]+[(l,k) for l,k,h in x if l=='case' and h=='ad']:
  print('|'+k+'|'+'|'.join(f'{z[l,k,h]:+.2%}' for h in ['a','d','ad'] for z in [x,y])+'|')
 print('\n¹ 这里列出 a 在 compact 和 confirm 中的结果，另一次 first 见下表。')
 print('\n|批次|版本|核心变化|95% 区间|\n|---|---|---:|---:|')
 for f in ['first','select','compact','confirm']:
  for r in csv.DictReader(open('data/'+f+'-core.csv')):
   print('|{}|{}|{:+.2%}|{:+.2%} 至 {:+.2%}|'.format(f,r['role'],*[float(r[k])-1 for k in ('ratio','p025','p975')]))
table(None)
