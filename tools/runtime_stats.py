"""Validate, combine and summarize all 47 paired runtime cases from Make."""
import argparse
from collections import defaultdict
import csv
from pathlib import Path
from statistics import median

FILES = [
    "bc/runtime-rs", "bc/mixed", "bc/varargs",
    *(f"bc/p{i}" for i in range(10, 17)),
    "host/transition-timings", "host/y-timings",
    "host/timings", "host/heap", "bc/pipeline", "corpus/timings",
]
CASES = [
    *(f"p{i:02d}" for i in range(1, 17)),
    "Y-lua-leaf", "Y-one-C", "Y-one-yield", "Y-sync-main", "Y-sync-co", "Y-callk-co",
    "Y-sync-local", "Y-callk-local", "Y-yieldk", "Y-callk", "Y-pcallk", "Y-C-close",
    "Y-Lua-close", "Y-unwind", "Y-handler", "H01", "E01", "E02", "E03",
    "T-read", "T-write", "T-dense", "T-sparse", "M-intern", "M-cycle",
    "text", "binary", "call", "text+call", "all-text", "all-binary",
]
HEADER = "case,cpu,pair,order,digest,c_ns,rust_ns".split(",")


def read(files):
    groups, cpus = defaultdict(list), set()
    for path in files:
        with path.open(newline="") as stream:
            reader = csv.DictReader(stream)
            if reader.fieldnames != HEADER:
                raise ValueError(f"unexpected schema in {path}")
            for row in reader:
                cpus.add(int(row["cpu"]))
                group = groups[row["case"]]
                order = "rs-c" if len(group) % 2 else "c-rs"
                if (int(row["pair"]) != len(group) + 1 or row["order"] != order
                        or min(int(row["c_ns"]), int(row["rust_ns"])) <= 0
                        or not row["digest"] or None in row):
                    raise ValueError(f"invalid pair {row} in {path}")
                group.append(row)
    if len(cpus) != 1 or set(groups) != set(CASES):
        raise ValueError(f"incomplete or mixed runs: {cpus}, {set(groups) ^ set(CASES)}")
    for case, group in groups.items():
        if len(group) != 30 or len({r["digest"] for r in group}) != 1:
            raise ValueError(f"wrong count or digest mismatch in {case}")
    return groups


def summarize(groups, dest):
    dest.mkdir(parents=True, exist_ok=True)
    with (dest / "samples.csv").open("w", newline="") as raw, \
            (dest / "summary.csv").open("w", newline="") as out:
        rows = csv.DictWriter(raw, fieldnames=HEADER, lineterminator="\n")
        rows.writeheader()
        stats = csv.writer(out, lineterminator="\n")
        stats.writerow(["case", "c_ms", "rust_ms", "ratio", "order10", "order21"])
        within = 0
        for case in CASES:
            group = groups[case]
            rows.writerows(group)
            c = [int(r["c_ns"]) for r in group]
            rs = [int(r["rust_ns"]) for r in group]
            ratios = sorted(y / x for x, y in zip(c, rs))
            within += median(ratios) <= 1.10
            nums = [median(c)/1e6, median(rs)/1e6, median(ratios), ratios[9], ratios[20]]
            stats.writerow([case, *(f"{v:.6f}" for v in nums)])
    print(f"{len(groups)} cases x 30 pairs, {within} medians at or below 1.10")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="target directory or merged samples.csv")
    parser.add_argument("dest", type=Path, help="output directory for samples.csv and summary.csv")
    args = parser.parse_args()
    paths = ([args.source] if args.source.is_file() else
             [args.source / (f + ".csv") for f in FILES])
    summarize(read(paths), args.dest)
