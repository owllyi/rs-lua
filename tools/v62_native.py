"""Run original P01/P06 in randomized order on a single CPU."""
import csv
import os
from pathlib import Path
import random
import subprocess
import sys

cpu, *hosts = sys.argv[1:]
os.sched_setaffinity(0, {int(cpu)})
expected = {}
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow(["seed","round","case","host","result","cpu_ms"])
for seed in (6271,6272):
    rng = random.Random(seed)
    for i in range(12):
        for case in rng.sample(["p01","p06"],2):
            for binary in rng.sample(hosts,len(hosts)):
                output = subprocess.check_output([binary, "-E", "tests/runtime_matrix.lua", case],
                                                 text=True, timeout=15)
                value, seconds = output.split()
                if expected.setdefault(case, value) != value or float(seconds) <= 0:
                    raise ValueError(output)
                writer.writerow([seed,i,case,Path(binary).name,value,float(seconds)*1000])
        sys.stdout.flush()
