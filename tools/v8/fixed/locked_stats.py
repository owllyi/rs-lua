"""Paired median and percentile interval on independent locked-table samples."""
import csv, sys
from pathlib import Path
import numpy as np

with (Path(sys.argv[1])/'long.csv').open() as f:
    times = {(r['layout'], int(r['batch']), int(r['round']), r['host']): float(r['ms'])
             for r in csv.DictReader(f) if r['case']=='ast'}
for layout in ('table-0', 'table-32'):
    for b in (0, 1):
        draws = np.random.default_rng(7001+b).integers(20, size=(10000,20))
        for h, ref in [('cache','base'), ('pre','base'), ('pre','cache')]:
            ratios = np.array([times[layout,b,i,h]/times[layout,b,i,ref] for i in range(20)])
            ci = np.quantile(np.median(ratios[draws],axis=1), [.025,.975])
            print(layout, b, h, ref, *np.round([np.median(ratios), *ci], 4))
