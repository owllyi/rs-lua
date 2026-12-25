from collections import Counter
from pathlib import Path
import csv
from statistics import median

def read(h,op):
    lines=Path(f'v632-{h}-{op}.txt').read_text().splitlines()
    return Counter({int(x.split()[1],16):int(x.split()[0]) for x in lines})
for h in ['C','V6']:
    full=read(h,'full')
    assert full==sum((read(h,k) for k in ['FORLOOP','MULK']+['MOVE']*4+['ADD']*2),Counter())
    ranges=[(0x1edc5,0x1edd5),(0x1ee0c,0x1ee0f),(0x1f6d0,0x1f6ea),
            (0x1fb29,0x1fb39),(0x1fbc0,0x1fbca)] if h=='C' else [(0xb8d40,0xb8e35)]
    total=sum(full.values())
    prefix=sum(n for a,n in full.items() if any(lo<=a<=hi for lo,hi in ranges))
    print(h,total,prefix,total-prefix)
    assert (total,prefix)==dict(C=(222,70),V6=(317,144))[h]
rows=list(csv.DictReader(open('business.csv')))
assert len(rows)==24
print('median',median(float(r['normal_prefix_Ir_pct']) for r in rows))
rows=list(csv.DictReader(open('split.csv')))
for c,v in zip(rows[::2],rows[1::2]):
    assert c['case']==v['case']
    gap=int(v['Ir'])-int(c['Ir'])
    print(c['case'],gap,round(100*int(v['prefix'])/gap,1))
