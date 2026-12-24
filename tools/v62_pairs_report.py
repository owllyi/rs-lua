"""Compute within-process paired effects from v62_pairs.py."""
from collections import defaultdict
import csv
import random
from statistics import median
import sys

data = defaultdict(list)
for row in csv.DictReader(sys.stdin):
    x, y, z, w = (float(row[k]) for k in "xyzw")
    sign = 1 if row["order"] == "0" else -1
    data[int(row["seed"]), row["case"], int(row["round"]), row["role"]].append(
        sign * (x + w - y - z) * 1e9 / 100000)
if len(data) != 216 or any(len(v) != 8 for v in data.values()):
    raise ValueError("bad sample count")
for seed in (6251, 6252):
    for case in ("byte", "sub", "lua"):
        def diff(i, role):
            return median(data[seed, case, i, "rs"]) - median(data[seed, case, i, role])

        x = [diff(i, "c") for i in range(12)]
        aa = max(abs(diff(i, "aa")) for i in range(12))
        rng = random.Random(seed)
        b = sorted(median(rng.choices(x, k=12)) for _ in range(10000))
        print(seed, case, *(round(v, 3) for v in [median(x), b[249], b[9749], aa]),
              sum(v > 0 for v in x))
