"""Validate matched V6 controls, report ratio of paired times, not ratio of medians."""
import argparse
import csv
from math import isfinite
from pathlib import Path
from statistics import median
import sys

NAMES = ("v6", "lookup", "cursor", "boundary", "rust2", "gcc2", "gcc3")
CASES = [("depth", "lua")] + [(r,t) for r in ("hit","delegate","method")
                               for t in ("lua","host","pause")]


def read(path):
    samples = {}
    with path.open(newline="") as f:
        for row in csv.DictReader(f):
            seed, i = int(row["seed"]), int(row["round"])
            case, host = (row["route"], row["target"]), row["host"]
            key = (seed, i, case, host)
            expected = 80000 if case[0] == "depth" else (120000 if case[1] == "pause" else 600000)
            seconds = float(row["cpu_s"])
            if (key in samples or seed not in (6201,6202) or i not in range(12)
                    or case not in CASES or host not in NAMES or int(row["n"]) != expected
                    or not isfinite(seconds) or seconds <= 0):
                raise ValueError(f"Invalid measurement {row}")
            samples[key] = seconds
    if len(samples) != 2*12*len(CASES)*len(NAMES):
        raise ValueError("Expected two complete batches")
    return samples


def summarize(samples):
    for seed in (6201,6202):
        for case in CASES:
            for host in NAMES:
                if host == "gcc2":
                    continue
                base = "gcc2" if host in ("gcc3", "v6") else "v6"
                vals = [samples[seed,i,case,host]/samples[seed,i,case,base] for i in range(12)]
                m = median(vals)
                yield [seed,*case,host,base,round(m,4),round(median(abs(x-m) for x in vals),4),
                       sum(x < 1 for x in vals),sum(x > 1.05 for x in vals)]


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("csv", type=Path)
    args = ap.parse_args()
    data = read(args.csv)
    out = csv.writer(sys.stdout, lineterminator="\n")
    out.writerow(["seed","route","target","host","base","median","mad","wins","losses_gt5"])
    out.writerows(summarize(data))
