import csv,collections,statistics as st,math
by=collections.defaultdict(list)
for t in ['combo','combo17','combo83']:
 for row in csv.DictReader(open(t+'-summary.csv')):
  by[row['ratio'],row['case']].append(float(row['median']))
with open('layout.csv','w') as f:
 w=csv.writer(f);w.writerow('pair case default seed17 seed83 equal'.split())
 for (pair,c),v in by.items():
  assert len(v)==3
  w.writerow([pair,c,*v,round(st.geometric_mean([x+100 for x in v])-100,2)])
