import csv,math,statistics as st,json,collections
core=list(json.load(open('meta.json'))['cases'])[:24]
with open('sensitivity.csv','w') as f:
 w=csv.writer(f);w.writerow('layout host group dual single1 single2 avg duplicate'.split())
 for file in ['test','test17','test83']:
  rows=collections.defaultdict(dict)
  for r in csv.DictReader(open(file+'.csv')):
   rows[r['case'],r['batch'],r['round']][r['host']]=math.log(float(r['ms']))
  for h in ['t','guard','a','m','am']:
   for label,items in [('core',core),('outside_motion',[c for c in core if c!='motion']),('outside_ast',[c for c in core if c!='ast']),('float',['motion','fp']),('mix',['mix'])]:
    stats=[]
    for c in items:
     sample=[]
     for (cc,j,k),r in rows.items():
      if c!=cc:continue
      x=r[h]-r['base'];y=r[h]-r['repeat']
      sample.append([(x+y)/2,x,y,(x+y)/2,x-y])
     stats.append([st.mean(v) if k==3 else st.median(v) for k,v in enumerate(zip(*sample))])
    w.writerow([file,h,label,*[round(math.expm1(st.mean(v))*100,2) for v in zip(*stats)]])
