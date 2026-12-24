"""Paired Rust-minus-C differences of differences, in ns per iteration."""
import csv
import random
import sys
from statistics import median

rows = list(csv.DictReader(sys.stdin))
t = {(int(r["seed"]), int(r["round"]), int(r["sub"]), r["role"], r["case"]):
     float(r["ns"]) for r in rows}
growth = sys.argv[1:] == ["growth"]
confirm = sys.argv[1:] == ["confirm"]
expected = 1728 if growth else 2376
if len(t) != (3240 if confirm else expected) or len(rows) != len(t):
    raise ValueError("missing or duplicate samples")
pairs = ["bound plain", "hit bound", "proxy hit", "byte bound", "method byte",
         "explicit byte", "submethod substring", "fresh reuse"]
if growth:
    pairs = ["empty_run reuse_run", "empty_stop reuse_stop", "empty_run sized_run",
             "empty_stop sized_stop", "sized_run list_run", "sized_stop list_stop",
             "empty_run empty_stop", "list_run list_stop", "list_run reuse_run",
             "list_stop reuse_stop"]
seeds = (6231, 6232) if growth else (6221, 6222)
if confirm:
    pairs = ["method byte", "submethod substring", "byte bound"]
for seed in ((6241, 6242) if confirm else seeds):
    for pair in pairs:
        a, b = pair.split()
        def delta(i, role):
            def cost(k):
                return median(t[seed, i, j, role, k] for j in range(9 if confirm else 3))
            return cost(a) - cost(b)

        x = [delta(i, "rs") - delta(i, "c") for i in range(12)]
        aa = max(abs(delta(i, "rs") - delta(i, "aa")) for i in range(12))
        rng = random.Random(seed)
        boot = sorted(median(rng.choices(x, k=12)) for _ in range(10000))
        print(seed, a, b, *(round(v, 2) for v in (median(x), boot[249], boot[9749], aa)),
              sum(v > 0 for v in x))
