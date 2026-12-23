"""Report V6/V5 paired CPU ratios. Reject unpaired or malformed evidence."""
import argparse
import csv
from math import isfinite
from pathlib import Path
from statistics import median


def report(path):
    data = {}
    cases = [(seed, route, target) for seed in (6101, 6102)
             for route in ("hit", "delegate", "method")
             for target in ("lua", "host", "pause")]
    with path.open(newline="") as f:
        for row in csv.DictReader(f):
            case = (int(row["seed"]), row["route"], row["target"])
            i, host = int(row["round"]), row["host"]
            key = case, i, host
            value = float(row["cpu_s"])
            if (case not in cases or i not in range(12) or host not in ("v5", "trial")
                    or key in data or not isfinite(value) or value <= 0
                    or int(row["n"]) != (120000 if case[2] == "pause" else 600000)):
                raise ValueError(f"{path}: invalid row {row}")
            data[key] = value
    if len(data) != len(cases)*24:
        raise ValueError(f"{path}: incomplete pairs")
    for case in cases:
        ratios = [data[case, i, "trial"]/data[case, i, "v5"] for i in range(12)]
        center = median(ratios)
        wins = sum(x < 1 for x in ratios)
        losses = sum(x > 1.05 for x in ratios)
        verdict = "regressed" if losses >= 10 else (
            "improved" if wins >= 10 and center <= .95 else "inconclusive")
        yield (*case, round(center, 4), round(median(abs(x-center) for x in ratios), 4),
               wins, losses, verdict)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("csv", type=Path)
    args = parser.parse_args()
    for entry in report(args.csv):
        print(*entry)
