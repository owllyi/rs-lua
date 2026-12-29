"""Stratified round bootstrap. Conditional on these two batches, cases, and binaries."""
from pathlib import Path
import csv,os,sys,random,statistics as st,collections
sys.path.insert(0,str(Path(os.environ['R'])/'benchmarks/lua-suite'))
import report
rng=random.Random(725179)
N=3000
hits=collections.Counter()
for r in csv.DictReader(open('data/calls.csv')):
    hits[r['case']]+=int(r['calls_per_seed17'])*int(r['experimental_route'])
with open('data/intervals.csv','w') as stream:
    w=csv.writer(stream)
    w.writerow('source subset cases role reference ratio p025 p975'.split())
    for group in ('suite','recheck'):
        meta,raw=report.read(Path('data')/group)
        n=meta['rounds'];nb=len(meta['cpus'])
        draws=[[b*n+rng.randrange(n) for b in range(nb) for i in range(n)] for _ in range(N)]
        cases=meta['cases']
        if group=='suite':
            subset=[c for c,k in cases.items() if k not in ('stress','libraries')]
            assert len(subset)==24 and set(collections.Counter(cases[c] for c in subset).values())=={2}
            sets={'core':subset,'core_hit':[c for c in subset if hits[c]],'core_no_hit':[c for c in subset if not hits[c]]}
        else:
            sets={c:[c] for c in cases}
        for host,ref in [('on','off'),('static','main'),('repeat','main')]:
            sims={}; med={}
            for c in cases:
                vals=[raw[b,r,c,host]/raw[b,r,c,ref] for b in range(nb) for r in range(n)]
                med[c]=st.median(vals)
                sims[c]=[st.median(vals[i] for i in s) for s in draws]
            for label,scope in sets.items():
                theta=st.geometric_mean(med[c] for c in scope)
                means=[st.geometric_mean(sims[c][k] for c in scope) for k in range(N)]
                pct=st.quantiles(means,n=40,method='inclusive')
                w.writerow([group,label,len(scope),host,ref,*[f'{v:.5f}' for v in (theta,pct[0],pct[-1])]])
