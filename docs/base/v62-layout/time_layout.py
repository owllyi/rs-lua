"""Randomized within-round comparison, pinned to one logical CPU per batch."""
import csv, os, random, subprocess, sys
from pathlib import Path

root, lua = map(Path, sys.argv[1:])
hosts = [root / (m + str(k)) for m in ("base", "lazy", "outline") for k in range(0,64,16)]
hosts.append(lua)
w = csv.writer(sys.stdout, lineterminator="\n")
w.writerow("cpu round case host value ms".split())
expected = {}
for cpu in (2,3):
    os.sched_setaffinity(0, {cpu})
    rng = random.Random(6400 + cpu)
    for n in range(12):
        for case in rng.sample(["p01","p06"], 2):
            for host in rng.sample(hosts,len(hosts)):
                value, seconds = subprocess.check_output(
                    [host, "-E", "tests/runtime_matrix.lua", case], timeout=15, text=True
                ).split()
                if expected.setdefault(case,value) != value or float(seconds) <= 0:
                    raise ValueError((host,case,value,seconds))
                w.writerow([cpu,n,case,host.name,value,1000*float(seconds)])
            sys.stdout.flush()
