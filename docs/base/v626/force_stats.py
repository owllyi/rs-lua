import csv,statistics as s,random
data={(int(r['cpu']),int(r['round']),r['case'],r['host']):float(r['ms']) for r in csv.DictReader(open('forced.csv'))}
assert len(data)==480
rng=random.Random(625)
for case in ('orig','split','chain'):
    for a,b in [('O','V'),('D','V'),('O','D'),('V','C'),('O','C')]:
        batches=[[data[cpu,r,case,a]/data[cpu,r,case,b] for r in range(20)] for cpu in [2,3]]
        boot=sorted(s.median(rng.choices(batches[0],k=20)+rng.choices(batches[1],k=20)) for _ in range(2000))
        print(case,a,b,*[round(x,4) for x in [*map(s.median,batches),s.median(sum(batches,[])),boot[50],boot[1949]]])
