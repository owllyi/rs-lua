import csv
with open('DECISION.md','a') as f:
 for job in ['suite','steps']:
  rows=list(csv.DictReader(open('data/'+job+'-paired.csv')))
  names='core libraries stress short calls combat orders template middleclass'.split() if job=='suite' else list(dict.fromkeys(r['case'] for r in rows))
  print('\n## '+('综合复核' if job=='suite' else 'orders 拆分')+'耗时变化（%）\n',file=f)
  print('| 角色 | '+' | '.join(names)+' | '+names[0]+' 第一批 / 第二批 |',file=f)
  print('|---|'+'---:|'*(len(names)+1),file=f)
  for h in dict.fromkeys(r['role'] for r in rows):
   a={r['case']:r for r in rows if r['role']==h}
   print('| '+h+' | '+' | '.join(a[k]['pct'] for k in names)+' | '+a[names[0]]['first']+' / '+a[names[0]]['second']+' |',file=f)
