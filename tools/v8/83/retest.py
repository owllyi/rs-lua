"""Long retest of every candidate/layout/case with >10% paired regression."""
import csv
import os
from pathlib import Path
import random
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[3]/'benchmarks/lua-suite'))
from run import digest, invoke, LIBS, EXTRA
from report import read

root, pack, c = map(Path,sys.argv[1:4])
meta, _ = read(root/'trial')
if digest(c) != meta['hosts']['C']:
    raise ValueError('reference mismatch')
libs = {}
for name, pattern in (LIBS | EXTRA).items():
    path, = pack.glob(pattern)
    if digest(path) != meta['fixtures'][name]:
        raise ValueError(name)
    libs[name] = path
flags = {}
for layout in os.environ.get('V83_LAYOUTS','0,7131,7132').split(','):
    with (root/f'base-{layout}.csv').open() as f:
        for row in csv.DictReader(f):
            cell, _, suffix = row['host'].partition('-')
            if suffix != layout or row['level'] != 'case' or row['batch']=='all':
                continue
            value = float(row['ratio'])
            if (cell == 'rep' and abs(value-1) > .10) or value > 1.10:
                flags.setdefault((layout,row['name']),set()).add(cell)
if sys.argv[4:]==["--locked"]:
    for layout in ("0","32"):
        for case in ("ast","motion","orders","hot","join"):
            flags["table-"+layout,case]={"cache","pre"}
        for name in ("cache","pre","base","rep"):
            key = ("base" if name=="rep" else name)+"-"+layout
            meta["hosts"][name+"-table-"+layout]=digest(root/"locked"/key)
if sys.argv[4:]==["--confirm"]:
    flags={("0",case):{"cache","pre"} for case in ("ast","hot","orders","join")}
counts = {}
checks = {}
w = csv.writer(sys.stdout)
w.writerow('batch round layout case host reps warm checksum ms'.split())
for batch, cpu in enumerate((2,3)):
    os.sched_setaffinity(0,{cpu})
    rng = random.Random(7133+batch)
    for i in range(20):
        for layout,case in rng.sample(sorted(flags),len(flags)):
            if case not in counts:
                _,ms,err = invoke(c, case, 12, libs.get(case))
                if err or ms <= 0:
                    raise ValueError(case)
                counts[case] = max(1, round(60*12/ms))
            names = sorted(flags[layout,case] | {'base','rep','C'})
            for name in rng.sample(names,len(names)):
                directory = root/"locked" if layout.startswith("table-") else root
                exe = c if name == "C" else directory/(("base" if name=="rep" else name)+"-"+layout.removeprefix("table-"))
                if name != 'C' and digest(exe) != meta['hosts'][name+'-'+layout]:
                    raise ValueError(name)
                check,ms,err = invoke(exe,case,counts[case],libs.get(case))
                if err or ms<=0 or checks.setdefault(case,check)!=check:
                    raise ValueError(case)
                w.writerow([batch,i,layout,case,name,counts[case],*check,ms])
            sys.stdout.flush()
