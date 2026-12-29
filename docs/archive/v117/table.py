import csv
with open('RESULT.md','a') as f:
 for job,keys in [('suite','core short stress libraries orders combat template middleclass'),('steps','orders group reserved read write walk append prealloc sortcopy'),('focus','orders group write combat pool objects template matrix')]:
  rows=list(csv.DictReader(open('data/'+job+'-paired.csv')))
  print('\n## '+job+' 耗时变化（%）\n',file=f)
  names=keys.split()
  print('| 角色 | '+' | '.join(names)+' |\n|---|'+'---:|'*len(names),file=f)
  for h in dict.fromkeys(r['role'] for r in rows):
   a={r['case']:r for r in rows if r['role']==h}
   print('| '+h+' | '+' | '.join(a[k]['pct'] for k in names)+' |',file=f)
