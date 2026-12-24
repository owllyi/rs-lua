import csv,sys,statistics,random
from pathlib import Path
from collections import defaultdict
data=defaultdict(dict)
for directory in sys.argv[1:]:
    with (Path(directory)/"timing.csv").open() as f:
        for r in csv.DictReader(f):
            key=(r['case'],r['cpu'],r['host'])
            n=int(r['round'])
            if n in data[key]: raise ValueError("duplicate round")
            data[key][n]=(int(r['ns']),r['sha256'],r['result'],r['inner_iterations'])
rng=random.Random(5800)
w=csv.writer(sys.stdout,lineterminator="\n")
w.writerow("case cpu host reference ms ratio mad lo95 hi95 wins".split())
for (case,cpu,h),v in sorted(data.items()):
    if h=="official": continue
    for ref in ["official"]+(["full"] if h=="variant" else []):
        b=data[case,cpu,ref]
        if sorted(v)!=list(range(12)) or b.keys()!=v.keys() or any(v[i][1:]!=b[i][1:] for i in v):
            raise ValueError("incomplete or mismatched pairs")
        r=[v[i][0]/b[i][0] for i in v]
        m=statistics.median(r)
        boot=sorted(statistics.median(rng.choices(r,k=12)) for _ in range(10000))
        w.writerow([case,cpu,h,ref,round(statistics.median(x[0] for x in v.values())/1e6,3),
                    round(m,5),round(statistics.median(abs(x-m) for x in r),5),
                    round(boot[249],5),round(boot[9749],5),sum(x<1 for x in r)])
