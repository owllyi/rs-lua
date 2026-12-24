"""Resample aligned rounds within CPU batches, retaining all workloads."""
import csv,json,random,statistics as st
from pathlib import Path
meta=json.loads(Path('full/meta.json').read_text())
data={(int(r['batch']),int(r['round']),r['case'],r['host']):float(r['ms'])
      for r in csv.DictReader(open('full/time.csv'))}
rng=random.Random(612)
n=meta['rounds']
def score(pairs,hosts):
    groups={}
    for k,g in meta['cases'].items():
        if g=='stress': continue
        values=[data[b,r,k,hosts[0]]/data[b,r,k,hosts[1]]*
                data[b,r,k,hosts[2]]/data[b,r,k,hosts[3]] for b,r in pairs]
        groups.setdefault(g,[]).append(st.median(values))
    return st.geometric_mean(st.geometric_mean(v) for v in groups.values())
samples=[[(b,rng.randrange(n)) for b in range(2) for _ in range(n)] for _ in range(2000)]
allpairs=[(b,r) for b in range(2) for r in range(n)]
for h in ['write before C C','write repeat C C','split before C C',
          'split repeat C C','split write C C','repeat before C C']:
    a=h.split()
    vals=sorted(score(s,a) for s in samples)
    print(h,*[round(x,5) for x in [score(allpairs,a),vals[50],vals[1949]]])
