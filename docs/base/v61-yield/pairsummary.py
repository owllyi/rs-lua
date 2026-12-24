import csv,statistics as st,random,collections
m=st.median
d=collections.defaultdict(list)
for r in csv.DictReader(open("paired.csv")): d[r['seed'],int(r['round']),r['case'],r['role']].append(float(r['ns']))
for seed in ['6151','6152']:
 def t(k,h):return m(d[seed,i,k,h])
 def gap(h):return t('each',h)-t('batch',h)
 x=[];a=[]
 for i in range(12):
  x.append(gap('r')-gap('c'));a.append(abs(gap('r')-gap('a')))
 rng=random.Random(7)
 y=sorted(m(rng.choices(x,k=12)) for _ in range(10000))
 print(seed,m(x),y[249],y[9749],max(a))
