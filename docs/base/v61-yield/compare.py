from statistics import median as m
import csv,random
def read(f):return csv.DictReader(open(f))
d={(r['seed'],r['round'],r['case'],r['role']):float(r['ns']) for r in read('modes.csv')}
ir={(r['case'],r['host']):float(r['slope']) for r in read('modes-ir.csv') if r['symbol']=='PROGRAM TOTALS'}
for s in ['6141','6142']:
 for k in 'zero out lua native abs global each batch pass'.split():
  def t(h,k=k):return [d[s,str(i),k,h] for i in range(12)]
  x=t('full'); a=t('full2'); y=t('rust-api') if k!='pass' else t('full','lua')
  delta=[p-q for p,q in zip(x,y)]
  rng=random.Random(12)
  b=sorted(m(rng.choices(delta,k=12)) for _ in range(10000))
  print(s,k,*[round(v,2) for v in [m(x),m(y),m(delta),b[249],b[9749],max(abs(p-q) for p,q in zip(x,a)),m(p/q for p,q in zip(y,x))]],*[round(ir.get((k,h),float('nan')),0) for h in ('full','rust-api')])
