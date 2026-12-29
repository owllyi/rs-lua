import collections,csv,math,statistics as st
r=collections.defaultdict(dict)
for x in csv.DictReader(open('switch.csv')):
 k=x['case'],x['batch'],x['round']
 assert x['variant'] not in r[k]
 r[k][x['variant']]=float(x['ms'])
assert len(r)==96 and all(len(z)==8 for z in r.values())
with open('sensitivity.csv','w') as f:
 w=csv.writer(f);w.writerow('case variant median_on median_repeat median_double geomean_double batch1 batch2 batch3 batch4'.split())
 for c in ('objects','pool','ast'):
  rows=[v for (cc,j,t),v in sorted(r.items()) if cc==c]
  for name in sorted(rows[0]):
   a=[v[name]/v['on'] for v in rows];b=[v[name]/v['repeat'] for v in rows]
   d=[math.sqrt(x*y) for x,y in zip(a,b)]
   def med(z):return math.exp(st.median(map(math.log,z)))
   w.writerow([c,name,*[round(100*(t-1),2) for t in (med(a),med(b),med(d),st.geometric_mean(d),*[med(d[i:i+8]) for i in range(0,32,8)])]])
with open('coverage.csv','w') as f:
 w=csv.writer(f);ks='TFORCALL TFORPREP SETFIELD SETTABLE ShortUpdate CALL LuaFrame'.split()
 w.writerow(['case']+ks)
 for x in csv.DictReader(open('counters.csv')):
  if x['trial']=='0':w.writerow([x['case']]+[x[k] for k in ks])
