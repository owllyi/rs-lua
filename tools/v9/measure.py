"""Run from scratch directory containing four and five trace files."""
import csv
import os
import random
import subprocess
import sys
import tempfile
from pathlib import Path

metric = sys.argv[1]
assert metric in ('ir', 'ns')
rng = random.Random(9041)
writer = csv.writer(sys.stdout)
writer.writerow(['case','order','cpu','round','mode',metric])
checks = {}
def run(case, order, mode, n, prefix=()):
    result = subprocess.check_output([*prefix,'./four',case,mode,str(n),order], text=True)
    size, events, digest, ns = map(int, result.split())
    key = (case, order, n)
    value = (size, events, digest)
    if size == 0 or checks.setdefault(key,value) != value:
        raise ValueError((key,value))
    return size,ns

def count(case,order,mode):
    with tempfile.TemporaryDirectory() as d:
        p = Path(d)/'cg'
        counts = []
        for n in [2,12]:
            size,_ = run(case,order,mode,n,('valgrind','-q','--tool=cachegrind',
                                           '--cachegrind-out-file='+str(p)))
            counts.append(int(p.read_text().split('summary:')[-1]))
        return (counts[1]-counts[0])/(10*size)

pairs = [(c,o) for c in ('behavior','closure','motion','combat','join') for o in os.getenv('ORDERS','f fs all').split()]
for cpu in ([1] if metric=='ir' else [1,2]):
    os.sched_setaffinity(0,{cpu})
    for rep in range(1 if metric=='ir' else 9):
        rng.shuffle(pairs)
        for case, order in pairs:
            for mode in rng.sample(os.environ.get('MODES','ABCD'),4):
                if metric=='ir':
                    cost = count(case,order,mode)
                else:
                    n = 96 if order=='f' else 28
                    size,ns = run(case,order,mode,n)
                    cost = ns/(size*n)
                writer.writerow([case,order,cpu,rep,mode,cost])
            sys.stdout.flush()
