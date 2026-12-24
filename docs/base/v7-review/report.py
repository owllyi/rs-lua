import csv
from pathlib import Path
from statistics import median, geometric_mean
root=Path(__file__).parent
data={}
cases=[]
for seed in ('4201','4202'):
    rows=list(csv.DictReader((root/(seed+'.csv')).open()))
    assert len(rows)==576
    for r in rows:
        case=r['case']
        if case not in cases: cases.append(case)
        key=case,seed,int(r['round']),r['host']
        assert key not in data and float(r['cpu_ms'])>0
        data[key]=r
assert len(cases)==12
groups=[]
for case in cases:
    out=[]
    for host in ('main','old','c'):
        ratios=[]
        for seed in ('4201','4202'):
            batch=[]
            for i in range(12):
                a,b=(data[case,seed,i,h] for h in ('v5',host))
                assert a['result']==b['result']
                batch.append(float(a['cpu_ms'])/float(b['cpu_ms']))
            ratios.extend(batch)
            out.append(median(batch))
        out.append(median(ratios))
    print(case,*(round(x,4) for x in out))
    if case not in ('p01','p04','p05','p06','p07'): groups.append(out)
print('seven',*(round(geometric_mean(xs),4) for xs in zip(*groups)))
