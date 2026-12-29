import csv, math, sys, os
from collections import defaultdict,Counter
from itertools import permutations
from pathlib import Path
from statistics import median,mean
sys.path.insert(0,os.environ['S'])
from report import read

def load(k,j):
    root=Path(f'data/{k}-{j}')
    m,d=read(root)
    h=m['hosts']
    assert h['base']==h['repeat']!=h['field']==h['check']
    assert m['rounds']==4 and m['balanced']
    o=defaultdict(list)
    for row in csv.DictReader(open(root/'time.csv')):
        o[int(row['batch']),int(row['round']),row['case']].append(row['host'])
    for b in range(2):
        for c in m['cases']:
            rows=[o[b,r,c] for r in range(4)]
            assert all(len(set(col))==4 for col in zip(*rows))
            assert Counter(p for row in rows for p in zip(row,row[1:]))==Counter(permutations(h,2))
    return m,d

def pct(v):return round(100*math.expm1(v),2)
w=csv.writer(sys.stdout)
w.writerow('layout batch group change base_repeat field_repeat'.split())
for k in ['default','layout17','layout83']:
    raw=[]
    for j in (1,2):
        if Path(f'data/{k}-{j}.csv').exists():
            m,d=load(k,j)
            raw.append(d)
    if not raw:continue
    groups={'core':[c for c,g in m['cases'].items() if g not in ('libraries','stress')],
            'target':['pool','combat','objects']}
    for g in ['libraries','stress']:
        groups[g]=[c for c,v in m['cases'].items() if v==g]
    assert len(groups['core'])==24
    groups.update({c:[c] for c in m['cases']})
    for j,runs in [('1',raw[:1])]+([('2',raw[1:]),('all',raw)] if len(raw)==2 else []):
        values={}
        for c in m['cases']:
            rows=[]
            for d in runs:
                for b in range(2):
                    for r in range(4):
                        a,x,y,z=[math.log(d[b,r,c,h]) for h in ['base','repeat','field','check']]
                        rows.append(((y+z-a-x)/2,x-a,z-y))
            values[c]=list(map(median,zip(*rows)))
        for name,cases in groups.items():
            w.writerow([k,j,name,*[pct(mean(v)) for v in zip(*(values[c] for c in cases))]])
