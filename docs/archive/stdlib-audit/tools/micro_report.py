from collections import defaultdict
from pathlib import Path
import csv,statistics as st,json
p=Path('data/micro')
data=defaultdict(dict)
meta=json.loads((p/'meta.json').read_text())
with (p/'time.csv').open() as f:
    for r in csv.DictReader(f):
        idx=int(r['batch']),int(r['round']),r['case']
        assert r['role'] not in data[idx]
        data[idx][r['role']]=float(r['ns_per_iteration'])
with (p/'summary.csv').open('w') as f:
    w=csv.writer(f)
    w.writerow('case batch C_ns main_ns repeat_ns static_ns main_vs_C repeat_vs_main static_vs_main on_vs_off'.split())
    for case in meta['cases']:
        for b in [0,1,'all']:
            series=[v for (batch,run,c),v in data.items() if c==case and (batch==b or b=='all')]
            assert len(series)==meta['rounds']*(2 if b=='all' else 1)
            med=[round(st.median(s[r] for s in series),3) for r in ['C','main','repeat','static']]
            ratios=[round(st.median(s[t]/s[r] for s in series),5) if t in series[0] else '' for t,r in [('main','C'),('repeat','main'),('static','main'),('on','off')]]
            w.writerow([case,b,*med,*ratios])
