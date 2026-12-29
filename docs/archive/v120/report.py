import csv,math,statistics as st,collections
from pathlib import Path
for prefix in ['suite','field','rev']:
 if not all(Path(prefix+suffix+'-summary.csv').exists() for suffix in ('','17','83')):continue
 d=collections.defaultdict(list)
 for s in ('','17','83'):
  for x in csv.DictReader(open(prefix+s+'-summary.csv')):
   if x['pair'].endswith('/base') or x['pair']=='baseb/basea':d[x['pair'],x['case']].append(float(x['median']))
 with open('review-'+prefix+'.csv','w') as f:
  w=csv.writer(f);w.writerow('role case default layout17 layout83 equal_layout'.split())
  for (pair,c),v in d.items():
   m=round(st.geometric_mean([100+p for p in v])-100,2)
   w.writerow([pair,c,*v,m])
   if c in ['core','lib','stress','field3','ip5','orders','matrix','ast','motion','middleclass','template'] and 'baseb' not in pair:print(prefix,pair,c,*v,m)
