"""Paired scan, table and allocation controls. Supply trusted binaries."""
import csv
import os
import random
import subprocess
import sys
import tempfile
from pathlib import Path

cpu, luac, c, candidate = sys.argv[1:5]
growth = sys.argv[5:] == ["growth"]
source = "tests/v62_growth.lua" if growth else "tests/v62_scan.lua"
names = ([k + "_" + mode for k in ("reuse", "empty", "sized", "list") for mode in ("run", "stop")]
         if growth else "plain bound hit proxy byte method explicit substring submethod reuse fresh".split())

confirm = sys.argv[5:] == ["confirm"]
if confirm:
    names = ["byte", "bound", "method", "substring", "submethod"]
hosts = {"c": c, "rs": candidate, "aa": candidate}
os.sched_setaffinity(0, {int(cpu)})
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow("seed round sub role case n result ns".split())
with tempfile.TemporaryDirectory() as tmp:
    chunk = Path(tmp) / "scan.lc"
    subprocess.run([luac, "-o", chunk, source], check=True)
    n = 40000 if growth else 100000
    seeds = (6231, 6232) if growth else (6221, 6222)
    for seed in ((6241, 6242) if confirm else seeds):
        rng = random.Random(seed)
        for i in range(12):
            for sub in range(9 if confirm else 3):
                order = rng.sample(names, len(names))
                for role in rng.sample(list(hosts), len(hosts)):
                    output = subprocess.check_output(
                        [hosts[role], "-E", chunk, str(n), *order], text=True, timeout=30)
                    for key, line in zip(order, output.splitlines(), strict=True):
                        case, value, seconds = line.split()
                        if key != case or float(seconds) <= 0:
                            raise ValueError(line)
                        writer.writerow([seed, i, sub, role, case, n, value,
                                         float(seconds) * 1e9 / n])
            sys.stdout.flush()
