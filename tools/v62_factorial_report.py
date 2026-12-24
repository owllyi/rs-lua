"""Report paired ratios. Interaction is both*base/(lookup*partition)."""
import csv
import statistics
import sys

rows = list(csv.DictReader(sys.stdin))
data = {}
values = {}
cases = set()
for r in rows:
    case = r["case"]
    cases.add(case)
    key = int(r["seed"]), int(r["round"]), case, r["role"]
    if key in data or values.setdefault(case, r["result"]) != r["result"]:
        raise ValueError(key)
    data[key] = float(r["cpu_ms"])
if len(cases) != 24 or len(data) != 2880:
    raise ValueError("missing samples")
out = csv.writer(sys.stdout, lineterminator="\n")
out.writerow("seed case base_C lookup_base partition_base both_base both_C interaction wins slow5".split())
for seed in (6261, 6262):
    for case in sorted(cases):
        samples = []
        for i in range(12):
            c, b, a, p, ab = [data[seed, i, case, role]
                              for role in ("c", "base", "lookup", "partition", "both")]
            samples.append((b/c, a/b, p/b, ab/b, ab/c, ab*b/(a*p)))
        out.writerow([seed, case, *(round(statistics.median(col), 4) for col in zip(*samples)),
                      sum(r[3] < 1 for r in samples), sum(r[3] > 1.05 for r in samples)])
