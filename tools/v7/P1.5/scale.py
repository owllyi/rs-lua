"""Run preselected larger inputs separately from the main score."""
import csv
import os
from pathlib import Path
import random
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[3]/'benchmarks/lua-suite'))
import run
from report import read

root, a, b, c = map(Path, sys.argv[1:])
meta, _ = read(root/'trial')
hosts = {'C': c}
for l in ('0','7131','7132'):
    hosts.update({'00-'+l:a/('00-'+l), '10-'+l:a/('11-'+l),
                  '01-'+l:b/('compact-'+l), '11-'+l:root/('both-'+l)})
for h,path in hosts.items():
    if meta['hosts'][h] != run.digest(path):
        raise ValueError(h)
cases = dict(motion=8192,pool=2048,churn=2048)
for case,n in cases.items():
    start = run.SOURCE.index(f'function cases.{case}(seed)')
    end = run.SOURCE.index('\nend',start)
    part = run.SOURCE[start:end]
    if part.count(f'for i=1,{n} do') != 1:
        raise ValueError(case)
    run.SOURCE = run.SOURCE[:start]+part.replace(f'for i=1,{n} do',f'for i=1,{3*n} do')+run.SOURCE[end:]
out = csv.writer(sys.stdout)
out.writerow('batch round case host reps warm checksum ms'.split())
reps, checks = {}, {}
for batch,cpu in enumerate((2,3)):
    os.sched_setaffinity(0,{cpu})
    rng = random.Random(7150+batch)
    for i in range(10):
        for case in rng.sample(list(cases),len(cases)):
            if case not in reps:
                _,ms,err = run.invoke(c,case,10)
                if err or ms <= 0:
                    raise ValueError(case)
                reps[case] = max(1,round(250/ms))
            for h in rng.sample(list(hosts),len(hosts)):
                check,ms,err = run.invoke(hosts[h],case,reps[case])
                if err or ms<=0 or checks.setdefault(case,check)!=check:
                    raise ValueError((case,h))
                out.writerow([batch,i,case,h,reps[case],*check,ms])
