"""Held-out retest of two adjacent VM placements selected by ordering.py."""
import csv
import os
from pathlib import Path
import random
import subprocess
import sys

root = Path(sys.argv[1])
pads = list(map(int,sys.argv[7:])) or [96,112]
pool = dict(zip("CAB", sys.argv[2:5]))
pool.update({h+str(p): root/h/f"vm{p}" for p in pads for h in "AB"})
rng = random.Random(int(sys.argv[5]) if len(sys.argv)>5 else 12932)
src = Path("benchmarks/lua-suite/cases.lua").read_text()
writer = csv.writer(sys.stdout)
writer.writerow(["cpu","case","round","host","ms"])
ref = None
for cpu in (1,2):
    os.sched_setaffinity(0,{cpu})
    for j in range(int(sys.argv[6]) if len(sys.argv)>6 else 16):
        if j%2 == 0:
            order = list(pool)
            rng.shuffle(order)
        for key in order[::1 if j%2==0 else -1]:
            out = subprocess.check_output([pool[key],"-E","-"],text=True,
                input="local case,reps='matrix',260\n"+src,timeout=15)
            x,y,t = out.split()
            if ref is None:
                ref = x,y
            assert ref == (x,y)
            writer.writerow([cpu,"matrix",j,key,float(t)*1000])
            sys.stdout.flush()
