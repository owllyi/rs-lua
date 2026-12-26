"""Paired no-probe timing. Do not overlap with other timings."""
import csv
import os
from pathlib import Path
import random
import statistics
import subprocess
import sys

root,c = map(Path,sys.argv[1:])
ring = Path(__file__).with_name('ring.lua')
hosts = {'C':c}
for layout in ('0','7131','7132'):
    for kind in ('original','compact'):
        name = kind+'-'+layout
        hosts[name] = root/name
expected = sum(k+k%101 for k in range(1,262145))
writer = csv.writer(sys.stdout)
writer.writerow(['cpu','round','live','policy','host','seconds'])
for cpu in (2,3):
    os.sched_setaffinity(0,{cpu})
    rng = random.Random(cpu+7140)
    data = {}
    for i in range(10):
        jobs = [(live,policy,h) for live in (64,4096) for policy in ('fresh','reuse') for h in hosts]
        rng.shuffle(jobs)
        for live,policy,h in jobs:
            checksum,time = subprocess.check_output(
                [hosts[h],ring,str(live),'262144',policy],text=True,timeout=30).split()
            if int(checksum) != expected or float(time)<=0:
                raise ValueError((checksum,time))
            data[live,policy,h,i] = float(time)
            writer.writerow([cpu,i,live,policy,h,time])
    for live in (64,4096):
        for h in hosts:
            ratios = [statistics.median(data[live,p,h,i]/data[live,q,r,i] for i in range(10))
                      for p,q,r in [('fresh','fresh','C'),('reuse','reuse','C'),('reuse','fresh',h)]]
            print(cpu,live,h,*map(lambda x:round(x,3),ratios),file=sys.stderr)
