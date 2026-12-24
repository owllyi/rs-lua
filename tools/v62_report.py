"""Read a complete v62_cost run from stdin."""
import csv
import statistics
import sys

rows = list(csv.DictReader(sys.stdin))
cases = sorted({r["case"] for r in rows})
times = {(int(r["seed"]), int(r["round"]), r["case"], r["role"]): float(r["cpu_ms"])
         for r in rows}
if len(times) != len(rows) or len(rows) != 1824 or len(cases) != 19:
    raise ValueError("incomplete run or duplicate key")
median = statistics.median
print("seed case candidate/C candidate/base >5%slower candidate/repeat gap_ms")
for seed in (6201, 6202):
    def values(case, role):
        return [times[seed, i, case, role] for i in range(12)]

    def ratio(case, other):
        return [a / b for a, b in zip(values(case, "candidate"), values(case, other))]

    def gap(case, role="candidate"):
        return [a - b for a, b in zip(values(case, role), values(case, "c"))]

    for case in cases:
        print(seed, case, round(median(ratio(case, "c")), 3),
              round(median(ratio(case, "base")), 3),
              sum(v > 1.05 for v in ratio(case, "base")),
              round(median(ratio(case, "repeat")), 3), round(median(gap(case)), 3))
    for case in cases:
        if not case.endswith(".original"):
            continue
        for variant in ("direct", "reuse", "both"):
            other = case.removesuffix("original") + variant
            effects = [a - b for a, b in zip(gap(case), gap(other))]
            noise = max(abs(a - b - c + d) for a, b, c, d in zip(
                gap(case), gap(other), gap(case, "repeat"), gap(other, "repeat")))
            print(seed, case, variant, "gap reduction ms", round(median(effects), 3),
                  "positive", sum(x > 0 for x in effects), "AA max", round(noise, 3))
