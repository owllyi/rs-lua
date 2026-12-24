import csv,statistics as s,random
data={(int(r['cpu']),int(r['round']),r['case'],r['host']):float(r['ms']) for r in csv.DictReader(open('pool.csv'))}
assert len(data)==1080
rng=random.Random(625)
for case in ('orig','split','chain'):
    for a,b in [('O','V'),('D','V'),('O','D'),('V','C'),('O','C')]+[(f'o{i}',f'v{i}') for i in range(4)]:
        batches=[[data[cpu,r,case,a]/data[cpu,r,case,b] for r in range(15)] for cpu in [2,3]]
        boot=sorted(s.median(rng.choices(batches[0],k=15)+rng.choices(batches[1],k=15)) for _ in range(2000))
        print(case,a,b,*[round(x,4) for x in [*map(s.median,batches),s.median(sum(batches,[])),boot[50],boot[1949]]])
for case in ('orig','split','chain'):
    def aggregate(keys):
        return s.geometric_mean(s.median(data[c,r,case,'o'+i]/data[c,r,case,'v'+i] for c,r in keys) for i in '0123')
    def keys(resample):
        return [(c,r) for c in [2,3] for r in (rng.choices(range(15),k=15) if resample else range(15))]
    boot=sorted(aggregate(keys(True)) for _ in range(2000))
    print(case,'four-layout',*[round(x,4) for x in (aggregate(keys(False)),boot[50],boot[1949])])
