from pathlib import Path
import csv,sys,random,statistics as st
name=sys.argv[1]
z={};rng=random.Random(422)
for row in csv.DictReader(open('data/'+name+'-micro.csv')):
 z[int(row['cpu']),int(row['round']),row['case'],row['host']]=float(row['seconds'])
with open('data/'+name+'-intervals.csv','w') as f:
 w=csv.writer(f);w.writerow('case host cpu2 cpu3 ratio low high'.split())
 for k,h in sorted(set((k,h) for _,_,k,h in z if h!='base')):
  a,b=[[z[c,i,k,h]/z[c,i,k,'base'] for i in range(10)] for c in [2,3]]
  q=st.quantiles([st.median(rng.choices(a,k=10)+rng.choices(b,k=10)) for _ in range(2000)],n=40)
  w.writerow([k,h,*[round(x,4) for x in (st.median(a),st.median(b),st.median(a+b),q[0],q[-1])]])
