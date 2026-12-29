import csv,random,statistics as st,math,collections,sys
rng=random.Random(112)
def gen(name):
 data=collections.defaultdict(dict);refs={}
 for x in csv.DictReader(open(name+'.csv')):
  c=x['case']; j=int(x['batch']);r=int(x['round'])
  assert refs.setdefault(c,(x['warm'],x['sum']))==(x['warm'],x['sum'])
  k=(x['variant'],x['host'])
  assert k not in data[c,j,r]
  data[c,j,r][k]=math.log(float(x['ms']))
 with open(name+'-summary.csv','w') as f:
  w=csv.writer(f);w.writerow('case variant ratio median low high half1 half2'.split())
  for c in refs:
   rows=[d for (cc,j,r),d in sorted(data.items()) if cc==c]
   assert all(set(d)==set(rows[0]) for d in rows)
   for v in sorted({k[0] for k in rows[0]}):
    def out(lab,x):
     n=len(x)//4
     b=sorted(st.median([t for i in range(0,len(x),n) for t in rng.choices(x[i:i+n],k=n)]) for _ in range(2000))
     w.writerow([c,v,lab,*[round(math.exp(y),3) for y in [st.median(x),b[50],b[1949],st.median(x[:2*n]),st.median(x[2*n:])]]])
    if name=='time':
     for h in ['C','rs','omni']:
      if v!='base':out(h,[d[v,h]-d['base',h] for d in rows])
     for h,g in [('rs','omni'),('omni','C'),('rs','C')]:out(h+'/'+g,[d[v,h]-d[v,g] for d in rows])
    else:out('lab',[d[v,'lab']-(d['on','lab']+d['repeat','lab'])/2 for d in rows])
for n in sys.argv[1:]:gen(n)
