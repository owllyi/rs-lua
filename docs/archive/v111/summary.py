import csv,statistics as s
groups=dict(key='pool combat objects',call='routing objects closure ast',meta='objects middleclass',mem='combat churn')
for batch in ['one','two']:
 scores={(r['host'],r['name']):float(r['ratio']) for r in csv.DictReader(open('data/'+batch+'.csv')) if r['batch']=='all' and r['level']!='group'}
 for k,n in groups.items():
  for h in [k,'repeat']:
   scores[h,k+'_target']=s.geometric_mean(scores[h,c] for c in n.split())
 print(batch)
 for k in [*groups,'repeat']:
  names=['core','extended','template','middleclass','orders','matrix']+([] if k=='repeat' else [k+'_target']+groups[k].split())
  print(k,' '.join('%s:%+.2f'%(c,100*(scores[k,c]-1)) for c in names))
 for k in groups:
  print(k,'target repeat',round((scores['repeat',k+'_target']-1)*100,2))
