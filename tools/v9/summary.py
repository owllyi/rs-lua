"""Summarise measure.py CSV. Ratios below 1 favour the numerator."""
import csv
from statistics import geometric_mean as gm, median
from collections import defaultdict
import sys
import os

modes = os.environ.get("MODES", "ABCD")

for path in sys.argv[1:]:
    with open(path) as f:
        reader = csv.reader(f)
        metric = next(reader)[-1]
        rows = defaultdict(list)
        for case, order, cpu, rep, mode, value in reader:
            rows[case, order, mode].append(float(value))
    cases = sorted({k[0] for k in rows})
    w,x,y,z = modes
    print(path,metric,*modes,f'{x}/{w} {z}/{y} {y}/{w} {z}/{x} {z}/{w} cross-product')
    for order in os.getenv('ORDERS','f fs all').split():
        costs = [[median(rows[k,order,m]) for m in modes] for k in cases]
        for name, values in [*zip(cases,costs),('mean',list(map(gm,zip(*costs))))]:
            if name != 'mean' and order != 'f':
                continue
            a,b,c,d = values
            print(order,name,*(f'{v:.4f}' for v in [a,b,c,d,b/a,d/c,c/a,d/b,d/a,d*a/(b*c)]))
