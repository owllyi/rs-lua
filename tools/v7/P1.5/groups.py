"""Group-level main effects and interaction. Oracle may choose different binaries."""
import csv
from pathlib import Path
from statistics import geometric_mean as gm, median
import sys

root = Path(sys.argv[1])
with (root/'C.csv').open() as f:
    d = {(r['batch'],r['name'],r['host']):float(r['ratio']) for r in csv.DictReader(f)
         if r['level']=='group' and r['name']!='stress'}
groups = sorted({g for _,g,_ in d})
if len(groups)!=13:
    raise ValueError(groups)
w = csv.writer(sys.stdout)
w.writerow('batch layout group base exec node both interaction best'.split())
for b in ('0','1'):
    for l in ('0','7131','7132'):
        rows = []
        for g in groups:
            a,x,y,z = [d[b,g,k+'-'+l] for k in ('00','10','01','11')]
            rows.append([a,x,y,z,z*a/(x*y),min(a,x,y,z)])
            w.writerow([b,l,g,*rows[-1]])
        w.writerow([b,l,'extended',*map(gm,zip(*rows))])
    print('best across layouts',b,gm(min(v for (i,k,h),v in d.items()
          if i==b and k==g and h[:2] in ('00','10','01','11')) for g in groups),file=sys.stderr)

with (root/'scale.csv').open() as f:
    t = {(r['batch'],r['case'],r['host'],r['round']):float(r['ms']) for r in csv.DictReader(f)}
if len(t)!=780:
    raise ValueError(len(t))
for b in ('0','1'):
    for l in ('0','7131','7132'):
        for g in ('motion','pool','churn'):
            def ratio(h,r):
                return median(t[b,g,h,str(i)]/t[b,g,r,str(i)] for i in range(10))
            print(b,l,g,*[round(ratio('11-'+l,r),4) for r in ('C','00-'+l)],file=sys.stderr)
