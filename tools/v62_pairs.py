"""Run counterbalanced within-process measurements with trusted Lua binaries."""
import csv
import os
from pathlib import Path
import random
import subprocess
import sys
import tempfile

cpu, luac, c, rs = sys.argv[1:]
os.sched_setaffinity(0, {int(cpu)})
hosts = {"c": c, "rs": rs, "aa": rs}
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow("seed round role case order x y z w".split())
with tempfile.TemporaryDirectory() as tmp:
    chunk = Path(tmp) / "pairs.lc"
    subprocess.run([luac, "-o", chunk, "tests/v62_pairs.lua"], check=True)
    for seed in (6251, 6252):
        rng = random.Random(seed)
        for i in range(12):
            order = [k + str(j % 2) for k in ("byte", "sub", "lua") for j in range(8)]
            rng.shuffle(order)
            for role in rng.sample(list(hosts), 3):
                out = subprocess.check_output([hosts[role], "-E", chunk, *order],
                                              timeout=30, text=True)
                for label, row in zip(order, out.splitlines(), strict=True):
                    fields = row.split()
                    if len(fields) != 6 or "".join(fields[:2]) != label:
                        raise ValueError(row)
                    writer.writerow([seed, i, role, *fields])
            sys.stdout.flush()
