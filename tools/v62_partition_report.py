"""Summarize paired builds for growth and business controls."""
import csv
from pathlib import Path
from statistics import median
import sys

root = Path(sys.argv[1])


def summarize(path, before, after, roles, groups):
    with path.open() as f:
        rows = list(csv.DictReader(f))
    data = {(r.get("seed", path.stem), int(r["round"]), r["case"], r.get("role", r.get("host")),
             int(r.get("sub", 0))): float(r.get("ns", r.get("cpu_ms"))) for r in rows}
    if len(rows) != len(data) or len(data) != groups:
        raise ValueError("invalid sample count")
    for seed in sorted({key[0] for key in data}):
        for case in sorted({key[2] for key in data}):
            def ratio(i, other):
                def cost(host):
                    return median(data[seed, i, case, host, j] for j in range(roles))
                return cost(after) / cost(other)

            x = [ratio(i, before) for i in range(12)]
            print(seed, case, round(median(x), 4), sum(v < 1 for v in x),
                  sum(v > 1.05 for v in x))


summarize(root / "time.csv", "c", "rs", 3, 1728)
for seed in (4201, 4202):
    summarize(root / f"{seed}.csv", "main", "v5", 1, 576)
