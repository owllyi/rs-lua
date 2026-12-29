import csv,statistics as st
from collections import defaultdict
d=defaultdict(dict)
for x in csv.DictReader(open('data/micro/time.csv')):
 d[x['case'],x['batch'],x['round']][x['role']]=float(x['ns_per_iteration'])
with open('data/micro/results.csv','w') as f:
 w=csv.writer(f); w.writerow('case batch main_C repeat_main base_main combo_main combo_base on_off'.split())
 for c in sorted({k[0] for k in d}):
  for batch in ['0','1','all']:
   z=[v for (k,b,r),v in d.items() if k==c and (b==batch or batch=='all')]
   assert len(z)==(16 if batch=='all' else 8)
   w.writerow([c,batch,*[round(st.median(s[a]/s[b] for s in z),4) for a,b in [('main','C'),('repeat','main'),('base','main'),('combo','main'),('combo','base'),('on','off')]]])
