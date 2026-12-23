"""Summarize paired CPU and wall times from the V5 four-host matrix."""
import argparse
import csv
import math
from pathlib import Path
from statistics import median

from runtime_matrix import CASES

WORKLOADS = (*CASES, "dkjson", "json.lua", "lunajson", "lua-cjson")
HOSTS = ("c", "main", "old", "v5")


def read_batch(path, results):
    samples = {}
    with path.open(newline="") as stream:
        for row in csv.DictReader(stream):
            case, index, host = row["case"], int(row["round"]), row["host"]
            key = case, index, host
            if (case not in WORKLOADS or index not in range(12)
                    or host not in HOSTS or key in samples):
                raise ValueError(f"{path}: unexpected or duplicate sample {key}")
            if not row["result"] or results.setdefault(case, row["result"]) != row["result"]:
                raise ValueError(f"{path}: inconsistent result {key}")
            times = float(row["cpu_ms"]), float(row["wall_ms"])
            if not all(math.isfinite(t) and t > 0 for t in times):
                raise ValueError(f"{path}: invalid duration {key}")
            samples[key] = times
    if len(samples) != len(WORKLOADS) * 12 * len(HOSTS):
        raise ValueError(f"{path}: incomplete batch")
    return samples


def ratios(samples, case, host, metric):
    values = [samples[case, i, "v5"][metric] / samples[case, i, host][metric]
              for i in range(12)]
    center = median(values)
    return center, median(abs(x - center) for x in values), sum(x > 1.05 for x in values)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("batches", nargs=2, type=Path)
    args = parser.parse_args()
    if args.batches[0].samefile(args.batches[1]):
        parser.error("provide two different batches")
    results = {}
    batches = [read_batch(path, results) for path in args.batches]
    for case in WORKLOADS:
        fields = [case]
        for metric, host in ((0, "c"), (1, "c"), (0, "main"), (0, "old")):
            for samples in batches:
                center, mad, count = ratios(samples, case, host, metric)
                fields.append(f"{center:.3f} ± {mad:.3f}" if host == "c"
                              else f"{center:.3f} ({count})")
        print("|" + "|".join(fields) + "|")


if __name__ == "__main__":
    main()
