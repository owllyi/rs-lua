"""Summarize confirmation and Callgrind runs from the specified directory."""
import csv
import collections
from pathlib import Path
import random
from statistics import median
import sys

root = Path(sys.argv[1])
with (root / "confirm.csv").open() as f:
    data = {(r["seed"], int(r["round"]), int(r["sub"]), r["case"], r["role"]):
            float(r["cpu_ms"]) for r in csv.DictReader(f)}
if len(data) != 432:
    raise ValueError("incomplete confirmation")
for seed in ("6211", "6212"):
    def delta(i, role):
        def time(case):
            return median(data[seed, i, s, case, role] for s in range(3))
        return time("original") - time("reuse")

    x = [delta(i, "candidate") - delta(i, "c") for i in range(12)]
    noise = max(abs(delta(i, "candidate") - delta(i, "repeat")) for i in range(12))
    rng = random.Random(int(seed))
    b = sorted(median(rng.choices(x, k=12)) for _ in range(10000))
    print(seed, "median, CI, max AA, wins", median(x), b[249], b[9749], noise,
          sum(v > 0 for v in x))

counts = collections.defaultdict(collections.Counter)
with (root / "ir.csv").open() as f:
    for r in csv.DictReader(f):
        sign = 1 if r["case"] == "original" else -1
        counts[r["role"]][r["symbol"]] += sign * float(r["ir_per_batch"])
for role, values in counts.items():
    print(role, values.most_common(15))
