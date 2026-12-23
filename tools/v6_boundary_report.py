"""Cross-check complete-process slopes against dispatch traces and paired CPU results."""
import argparse
import csv
from pathlib import Path
from statistics import median

from v6_boundary_cost import CASES, LIMITS


def load(path):
    with path.open(newline="") as stream:
        return list(csv.DictReader(stream))


def counts(directory):
    for build in range(625, 630):
        rows = [r for r in load(directory/f"{build}-map.csv") if r["host"] == "v5"]
        total, = [r for r in rows if r["region"] == "all"]
        sections = [int(r["total"]) for r in rows if r["region"] != "all"]
        n = int(total["total"])
        text = (directory/f"{build}-ir.txt").read_text()
        slopes = [float(line.split()[-1]) for line in text.splitlines() if "Ir/layer" in line]
        if (len(sections) != 6 or sum(sections) != n or len(slopes) != 2
                or not all(abs(v - n) < 0.5 for v in slopes)):
            raise ValueError((build, sections, n, slopes))
        print(build, *sections, n, total["rsp_reads"], total["rsp_writes"])


def costs(directory):
    ir, times = {}, {}
    for row in load(directory/"effects.csv"):
        key = row["case"], row["host"]
        delta = int(row["long_ir"]) - int(row["short_ir"])
        n = int(row["extra_iterations"])
        if (n != LIMITS[1] - LIMITS[0] or key in ir or delta <= 0
                or round(delta/n, 3) != float(row["ir_per_iteration"])):
            raise ValueError(row)
        ir[key] = delta/n
    for row in load(directory/"elapsed.csv"):
        case, n = row["case"], int(row["iterations"])
        key = case, int(row["seed"]), int(row["round"]), row["host"]
        elapsed = float(row["cpu_s"])
        if (key in times or not 0 < elapsed < 30 or int(row["result"]) != n*(n+1)//2
                or n != (350000 if case in ("vararg", "meta", "generic") else 1400000)):
            raise ValueError(row)
        times[key] = elapsed
    if len(ir) != len(CASES)*6 or len(times) != len(CASES)*72:
        raise ValueError("Expected six profiles and three timed builds per case")
    for case in CASES:
        print(case, *[round(ir[case, k], 2) for k in ("c", "base", "split", "narrow", "precall", "effects")])
        for seed in (6951, 6952):
            for baseline in ("base", "c"):
                ratios = [times[case, seed, i, "effects"]/times[case, seed, i, baseline] for i in range(12)]
                m = median(ratios)
                print(case, seed, baseline, f"{m:.4f}", f"{median(abs(r-m) for r in ratios):.4f}",
                      sum(r < 1 for r in ratios))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    root = parser.parse_args().directory
    counts(root)
    costs(root)
