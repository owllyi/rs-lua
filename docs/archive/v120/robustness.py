import csv,statistics as st,math,collections
from pathlib import Path
cases=list(__import__('json').load(open('meta.json'))['cases'])
with open('robust.csv','w') as f:
 w=csv.writer(f);w.writerow('test candidate group median logmean base_a base_b duplicate_base duplicate_candidate'.split())
 for prefix,hosts in [('suite',['i','t']),('field',['f']),('rev',['ri','rt'])]:
  for s in ('','17','83'):
   test=prefix+s;d=collections.defaultdict(dict)
   if not Path(test+'.csv').exists():continue
   for x in csv.DictReader(open(test+'.csv')):
    d[x['case'],x['batch'],x['round']][x['host']]=math.log(float(x['ms']))
   for h in hosts:
    for g,cs in [('core',cases[:24]),('lib',cases[24:32]),('stress',cases[32:]),('ip5','combat events scheduler path spatial'.split()),('short','combat pool objects'.split()),('type','ast middleclass'.split()),('control','orders matrix motion template'.split())]:
     agg=[]
     for c in cs:
      v=[]
      for (cc,j,r),a in d.items():
       if c!=cc:continue
       b=(a['basea']+a['baseb'])/2;t=(a[h+'a']+a[h+'b'])/2
       v.append([t-b,t-b,t-a['basea'],t-a['baseb'],a['baseb']-a['basea'],a[h+'b']-a[h+'a']])
      agg.append([st.mean(y) if i==1 else st.median(y) for i,y in enumerate(zip(*v))])
     w.writerow([test,h,g,*[round(100*math.expm1(st.mean(k)),2) for k in zip(*agg)]])
