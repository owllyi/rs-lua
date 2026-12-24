import csv,statistics as st,random
med=st.median
def read(f):return csv.DictReader(open(f))
X={(int(r['seed']),int(r['round']),r['case'],r['role']):float(r['ns']) for r in read('samples.csv')}
ir={(r['case'],r['host']):float(r['slope']) for r in read('ir.csv') if r['symbol']=='PROGRAM TOTALS'}
for seed in [6121,6122]:
 def v(k,b,i):return X[seed,i,k,b]
 def g(k,i):return v(k,'r',i)-v(k,'c',i)
 def m(f):return round(med(f(i) for i in range(12)),2)
 for k in dict.fromkeys(k for _,_,k,_ in X):
  print(seed,k,m(lambda i:v(k,'r',i)),m(lambda i:v(k,'c',i)),m(lambda i:g(k,i)),*[round(ir.get((k,h),0)) for h in 'rc'])
 for k,j in [('pass','lua'),('none','empty'),('abs','pass'),('copy','pass'),('global','assert'),('assert','out'),('both','out'),('many','both'),('each','batch')]:
  rng=random.Random(1)
  x=[g(k,i)-g(j,i) for i in range(12)]
  a=sorted(abs(v(k,'r',i)-v(k,'a',i)-v(j,'r',i)+v(j,'a',i)) for i in range(12))
  y=sorted(med(rng.choices(x,k=12)) for _ in range(10000))
  print(k,j,*[round(z,2) for z in (med(x),y[249],y[9749],a[-1])])
