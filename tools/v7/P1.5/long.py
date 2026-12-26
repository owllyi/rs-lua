"""Summarize paired long retests, keeping same-binary noise visible."""
import csv
from pathlib import Path
from statistics import median
import sys

root = Path(sys.argv[1])
flags = {}
for layout in ('0','7131','7132'):
    with (root/f'00-{layout}.csv').open() as f:
        for row in csv.DictReader(f):
            h,_,suffix = row['host'].partition('-')
            if suffix!=layout or row['level']!='case' or row['batch']=='all':
                continue
            v = float(row['ratio'])
            if v>1.10 or (h=='rep' and abs(v-1)>.10):
                flags.setdefault((layout,row['name']),{'00','rep','C'}).add(h)
d = {}
with (root/'long.csv').open() as f:
    for row in csv.DictReader(f):
        k = (row['layout'],row['case'],row['host'],int(row['batch']),int(row['round']))
        if k in d:
            raise ValueError(k)
        d[k] = float(row['ms'])
if set(d)!={(l,c,h,b,i) for (l,c),hosts in flags.items() for h in hosts
            for b in range(2) for i in range(20)}:
    raise ValueError('incomplete retest')
for (l,c),hosts in sorted(flags.items()):
    for h in sorted(hosts-{'00','C'}):
        ratios = [median(d[l,c,h,b,i]/d[l,c,'00',b,i] for i in range(20)) for b in range(2)]
        print(l,c,h,*[round(x,5) for x in ratios])
