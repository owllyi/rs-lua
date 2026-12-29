import csv,math,random,statistics as st,os,sys
from pathlib import Path
from collections import Counter,defaultdict
from itertools import permutations
sys.path.insert(0,os.environ['S'])
from report import read
def pct(x):return round(100*math.expm1(x),2)
for name in ['suite','steps']:
 root=Path('data')/name
 if not (root/'meta.json').exists():continue
 m,d=read(root)
 hosts=m['hosts']
 assert hosts['base']==hosts['repeat']
 order=defaultdict(list)
 for row in csv.DictReader(open(root/'time.csv')):
  order[int(row['batch']),row['case'],int(row['round'])].append(row['host'])
 n=len(hosts)
 for b in range(2):
  for c in m['cases']:
   for j in range(0,12,n):
    rows=[order[b,c,r] for r in range(j,j+n)]
    assert all(len(set(col))==n for col in zip(*rows))
    assert Counter(pair for row in rows for pair in zip(row,row[1:]))==Counter(permutations(hosts,2))
 groups={c:[c] for c in m['cases']}
 if name=='suite':
  groups.update(core=[c for c,g in m['cases'].items() if g not in ('stress','libraries')],
                libraries=[c for c,g in m['cases'].items() if g=='libraries'],
                stress=['small','wide','hot','skew'],short=['combat','pool','objects'],
                calls=['routing','objects','closure','ast'])
 with open('data/'+name+'-paired.csv','w') as f:
  w=csv.writer(f)
  w.writerow(['role','case','pct','first','second'])
  for h in hosts:
   if h=='base':continue
   vals={}
   for c in m['cases']:
    def sample(b,r):
     a,x,y=[math.log(d[b,r,c,t]) for t in ['base','repeat',h]]
     if h=='repeat':return x-a
     if name=='steps' and h=='check':return y-math.log(d[b,r,c,'field'])
     if name=='steps' and h=='field':y=(y+math.log(d[b,r,c,'check']))/2
     return y-(a+x)/2
    vals[c]=[sample(b,r) for b in range(2) for r in range(12)]
   for g,cases in groups.items():
    result=[pct(st.mean(st.median(vals[c][lo:hi]) for c in cases)) for lo,hi in [(0,24),(0,12),(12,24)]]
    w.writerow([h,g,*result])
