import csv,random,statistics as st,collections,math
rng=random.Random(101)
D=collections.defaultdict(dict)
for x in csv.DictReader(open('paired.csv')):
 D[x['case'],int(x['batch']),int(x['round'])][x['variant'],x['host']]=float(x['ms'])*1e6/int(x['reps'])/(1023 if x['case']=='ast' else 2048)
assert len(D)==64 and all(len(row)==8 for row in D.values())
with open('pairs.csv','w') as f:
 w=csv.writer(f);w.writerow('case variant metric median low high'.split())
 for c in ['ast','pool']:
  rows=[d for (cc,j,r),d in sorted(D.items()) if cc==c]
  for v in sorted(set(t for t,h in rows[0])):
   def out(label,a):
    z=sorted(st.median([t for i in range(0,32,8) for t in rng.choices(a[i:i+8],k=8)]) for _ in range(3000))
    w.writerow([c,v,label,*[round(t,2) for t in [st.median(a),z[75],z[2924]]]])
   out('rs/omni',[d[v,'rs']/d[v,'omni'] for d in rows])
   diffs=[]
   for h in ['rs','omni']:
    xx=[d[v,h]-d['control',h] for d in rows]
    out(h+'-extra-ns',xx);diffs.append(xx)
   out('diff-ns',[a-b for a,b in zip(*diffs)])
