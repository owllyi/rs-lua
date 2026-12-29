import csv,statistics as st,random,sys
rng=random.Random(909)
for name in sys.argv[1:]:
 d={(r['case'],int(r['cpu']),int(r['round']),r['role']):float(r['ms']) for r in csv.DictReader(open('data/'+name+'.csv'))}
 n=max(j for k,c,j,h in d)+1
 with open('data/'+name+'-summary.csv','w') as out:
  w=csv.writer(out);w.writerow('case role ref cpu2 cpu3 median low high'.split())
  for k in sorted({k for k,c,j,h in d}):
   for x,y in [('repeat','base-orig')]+[(r,'base-orig') for r in ('base-anchor','ia-orig','ia-anchor','ad-orig','ad-anchor','a-anchor')]+[(r+'-anchor',r+'-orig') for r in ['ia','ad']]+[(r+'-anchor','base-anchor') for r in ['ia','ad','a']]:
    a,b=[[d[k,c,j,x]/d[k,c,j,y] for j in range(n)] for c in (2,3)]
    q=st.quantiles([st.median(rng.choices(a,k=n)+rng.choices(b,k=n)) for _ in range(2000)],n=40)
    w.writerow([k,x,y,*[round(t,4) for t in (st.median(a),st.median(b),st.median(a+b),q[0],q[-1])]])
