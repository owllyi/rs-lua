"""Conditional paired, batch-stratified intervals for the confirmation and isolated probes."""
from pathlib import Path
import csv,os,sys,random,statistics as st,json
sys.path.insert(0,str(Path(os.environ['R'])/'benchmarks/lua-suite'))
import report
rng=random.Random(419720)
N=3000
rows=list(csv.DictReader(open('data/calls.csv')))
iters={r['case'] for r in rows if r['library_function'] in ('base.next','base.ipairs','base.ipairsaux')}
targets={r['case'] for r in rows if int(r['experimental_route'])}
with open('data/extra-intervals.csv','w') as stream:
    w=csv.writer(stream)
    w.writerow('source subset cases role reference ratio p025 p975'.split())
    for group in ('confirm','local'):
        if group=='confirm':
            meta,raw=report.read(Path('data/confirm'))
            cases=list(meta['cases'])
            assert len(cases)==24
            sets={'core':cases,'iter_hits':[c for c in cases if c in iters],'core_hit':[c for c in cases if c in targets],'core_no_hit':[c for c in cases if c not in targets]}
            sets.update({c:[c] for c in cases})
            pairs=[('on','off'),('iter','off'),('again','off'),('on','iter')]
        else:
            meta=json.loads(Path('data/local/meta.json').read_text())
            cases=list(meta['cases'])
            sets={c:[c] for c in cases}
            pairs=[('on','off'),('repeat','off')]
            raw={}
            for r in csv.DictReader(open('data/local/time.csv')):
                raw[int(r['batch']),int(r['round']),r['case'],r['role']]=float(r['ns_per_iteration'])
        n=meta['rounds'];nb=len(meta['cpus'])
        draws=[[b*n+rng.randrange(n) for b in range(nb) for i in range(n)] for _ in range(N)]
        for host,ref in pairs:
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
