import csv
rows={(r['layout'],r['batch'],r['group']):r for r in csv.DictReader(open('data/summary.csv'))}
assert len(rows)==360
with open('LAYOUT.md','a') as f:
 for j in ['all','1','2']:
  print('\n## '+{'1':'第一批','2':'第二批','all':'两批合并'}[j]+'耗时变化（%）\n',file=f)
  print('| 布局 | 核心 | 目标组 | combat | orders | template | middleclass | 库 | 压力 |\n|---|---:|---:|---:|---:|---:|---:|---:|---:|',file=f)
  for k in ['default','layout17','layout83']:
   print('| '+' | '.join([k]+[rows[k,j,c]['change'] for c in 'core target combat orders template middleclass libraries stress'.split()])+' |',file=f)
