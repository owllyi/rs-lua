"""Summarize paired CPU time ratios in four-program bench.py output."""
import csv
from pathlib import Path
from statistics import median, quantiles
import sys


def summarize(path):
    groups = {}
    with path.open(newline="") as stream:
        for row in csv.DictReader(stream):
            rounds = groups.setdefault(row["package"], {})
            index = int(row["round"])
            if index in rounds:
                raise ValueError(f"{path}: duplicate {row['package']} round {index}")
            rounds[index] = tuple(float(row[k]) for k in ("c", "reference", "before", "after"))
    if not groups:
        raise ValueError(f"{path}: empty input")
    for package, rounds in groups.items():
        if set(rounds) != set(range(1, 25)):
            raise ValueError(f"{path}: incomplete {package}")
        rows = list(rounds.values())
        ratios = [after / before for _, _, before, after in rows]
        q1, mid, q3 = quantiles(ratios, method="inclusive")
        values = (median(v[3] / v[0] for v in rows),
                  median(v[2] / v[1] for v in rows),
                  median(v[3] / v[1] for v in rows), q1, mid, q3)
        yield [path.name, package, *[f"{v:.4f}" for v in values],
               sum(ratio < 1 for ratio in ratios)]


if __name__ == "__main__":
    if len(sys.argv) < 2:
        raise SystemExit("paired_summary.py FOUR.csv [FOUR.csv ...]")
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(["input", "package", "after_c", "before_reference", "after_reference",
                     "after_before_q1", "after_before", "after_before_q3", "wins_of_24"])
    for name in sys.argv[1:]:
        writer.writerows(summarize(Path(name)))
