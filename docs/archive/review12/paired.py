import csv, collections, statistics as st, math
hit={x['case'] for x in csv.DictReader(open('hits.csv')) if int(x['ip_hits'])}
with open('iterator.csv','w') as f:
 w=csv.writer(f);w.writerow(['test','case','double','single1','single2'])
 for name in ('main','focus'):
  d=collections.defaultdict(dict)
  for x in csv.DictReader(open(name+'.csv')):
   c=x['case']
   if name=='main' and c not in [z['case'] for z in list(csv.DictReader(open('coverage.csv')))[:24]]:continue
   d[c,x['batch'],x['round']][x['host']]=math.log(float(x['cpu_ms']))
  vals={}
  for c in sorted({k[0] for k in d}):
   rows=[r for k,r in d.items() if k[0]==c]
   vals[c]=[st.median(r['noI']-r['on']*a-r['repeat']*(1-a) for r in rows) for a in (.5,1,0)]
  for label,scope in [('all',set(vals)),('hit',set(vals)&hit),('miss',set(vals)-hit)]:
   vals[label]=[st.mean(vals[c][i] for c in scope) for i in range(3)]
  for c,row in vals.items():w.writerow([name,c,*[round(math.exp(t),4) for t in row]])
