"""Validate paired runs and print per-batch median ratios, MADs and wins."""
import argparse
import csv
from math import isfinite
from statistics import median
from v6_loop_dependencies import CASES, N, ROUNDS


def read(path):
    times, order = {}, {}
    with open(path) as f:
        for row in csv.DictReader(f):
            key = int(row["seed"]), int(row["round"]), row["case"]
            case, host, elapsed = key[2], row["host"], float(row["cpu_s"])
            expected = (N*(N+1) if case.endswith("chain") else 2*N) + case.startswith("float")
            pos = int(row["order"])
            if (int(row["n"]) != N or int(row["twice_result"]) != expected
                    or not isfinite(elapsed) or elapsed <= 0 or pos not in range(len(CASES))
                    or order.setdefault(key, pos) != pos or host in times.setdefault(key, {})):
                raise ValueError(row)
            times[key][host] = elapsed
    seeds = sorted({s for s, _, _ in times})
    hosts = set(next(iter(times.values())))
    if (len(seeds) != 2 or len(times) != len(seeds)*ROUNDS*len(CASES)
            or not all(set(row) == hosts for row in times.values())):
        raise ValueError("unequal coverage")
    for s in seeds:
        for i in range(ROUNDS):
            if len({order[s, i, case] for case in CASES}) != len(CASES):
                raise ValueError("order")
    return seeds, times


def report(path, pairs):
    seeds, times = read(path)
    print("pair,case,seed,ratio,mad,wins")
    for pair in pairs:
        a, b = pair.split("/")
        for case in CASES:
            for seed in seeds:
                rows = [times[seed, i, case] for i in range(ROUNDS)]
                ratios = [row[a]/row[b] for row in rows]
                m = median(ratios)
                mad = median(abs(x-m) for x in ratios)
                print(f"{pair},{case},{seed},{m:.4f},{mad:.4f},{sum(x < 1 for x in ratios)}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("path")
    parser.add_argument("pairs", nargs="+", metavar="A/B")
    args = parser.parse_args()
    report(args.path, args.pairs)
