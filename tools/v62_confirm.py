"""Interleave three subrounds to check the json.lua result against A/A noise."""
import csv
import os
from pathlib import Path
import random
import sys

from v62_cost import pipelines, run, variants

pack, cpu, c, candidate = sys.argv[1:]
os.sched_setaffinity(0, {int(cpu)})
scripts = dict(variants(pipelines(Path(pack).resolve())["json.lua"]))
hosts = {"c": Path(c), "candidate": Path(candidate), "repeat": Path(candidate)}
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow("seed round sub case role result cpu_ms wall_ms".split())
for seed in (6211, 6212):
    rng = random.Random(seed)
    for i in range(12):
        for sub in range(3):
            for case in rng.sample(["original", "reuse"], 2):
                for h in rng.sample(list(hosts), 3):
                    value, cpu_ms, wall = run(hosts[h], case, scripts, None)
                    if int(value) != 277950 or cpu_ms <= 0:
                        raise ValueError(value)
                    writer.writerow([seed, i, sub, case, h, value, cpu_ms, wall])
        sys.stdout.flush()
