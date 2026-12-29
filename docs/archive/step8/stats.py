import csv,statistics as st,math,json,sys
from collections import defaultdict
allcs=list(json.load(open('meta.json'))['cases'])
for name in sys.argv[1:]:
 for metric in ['cpu_ms','wall_ms']:
  data=defaultdict(dict)
  for x in csv.DictReader(open(name+'.csv')):
   k=(x['case'],x['batch'],x['round'])
   assert x['host'] not in data[k]
   data[k][x['host']]=float(x[metric])
  roles=list(next(iter(data.values())))
  assert all(set(v)==set(roles) for v in data.values())
  pairs=[(h,'on') for h in sorted(roles) if h!='on']
  if name=='main':pairs+=[('rs','omni'),('omni','C'),('rs','C'),('rs','both'),('both','noI'),('both','noQ')]
  cs=[c for c in allcs if any(k[0]==c for k in data)]
  groups={'core':cs[:24],'lib':cs[24:32],'stress':cs[32:],'all':cs} if name=='main' else {}
  with open(name+metric+'.csv','w') as f:
   w=csv.writer(f);w.writerow(['batch','case']+[a+'/'+b for a,b in pairs])
   for batch in ['all']+sorted(set(k[1] for k in data)):
    d={}
    for c in cs:
     rows=[v for (case,j,r),v in data.items() if case==c and batch in ('all',j)]
     d[c]=[st.median(math.log(v[a]/v[b]) for v in rows) for a,b in pairs]
    for g,ss in groups.items():d[g]=[st.mean(z) for z in zip(*(d[c] for c in ss))]
    for c,row in d.items():w.writerow([batch,c]+[round(math.exp(z),4) for z in row])
