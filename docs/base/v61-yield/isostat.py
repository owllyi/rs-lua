import csv,random,statistics as st,collections
m=st.median
D=collections.defaultdict(list)
for row in csv.DictReader(open('iso.csv')):
 D[row['seed'],row['case'],row['role'],int(row['round'])].append(float(row['ns']))
for seed in ['6161','6162']:
 for k in 'zero global lua each batch many'.split():
  def v(h):return [m(D[seed,k,h,i]) for i in range(12)]
  off,on,aa,c=map(v,['off','on','aa','c'])
  gap=[x-y for x,y in zip(off,on)]
  rng=random.Random(1)
  b=sorted(m(rng.choices(gap,k=12)) for _ in range(10000))
  print(seed,k,*[round(x,3) for x in (m(off),m(on),m(c),m(gap),b[249],b[9749],max(abs(x-y) for x,y in zip(off,aa)),m(x/y for x,y in zip(on,off)),m(x/y for x,y in zip(on,c)),sum(x>0 for x in gap))])
