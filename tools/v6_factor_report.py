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


GROUPS = {
    "factors": (NAMES, (6201, 6202), [
        (host, "gcc2" if host in ("gcc3", "v6") else "v6")
        for host in NAMES if host != "gcc2"
    ]),
    "proof": (("c", "v5", "v6", "proof"), (6401, 6402), [
        ("proof", "v6"), ("proof", "v5"), ("proof", "c"), ("v6", "c")
    ]),
    # Identical opcode sets, with and without an unchecked default.
    # Compare both in the same rounds, including the checked predecessor.
    "decoder": (("c", "v5", "v6", "assumed", "checked"), (6601, 6602), [
        (host, base) for host in ("assumed", "checked") for base in ("v6", "v5", "c")
    ] + [("assumed", "checked")]),
    "boundary": (("c", "v5", "v6", "split", "narrow", "precall", "effects"), (6901, 6902), [
        (host, base) for host in ("split", "narrow", "precall", "effects")
        for base in ("v6", "v5", "c")
    ]),
    "ownership": (("c", "v5", "v6", "primary", "frame"), (6801, 6802), [
        (host, base) for host in ("primary", "frame") for base in ("v6", "v5", "c")
    ] + [("frame", "primary")]),
    "layout": (("v516", "v532", "v616", "v632", "proof16", "proof32"), (6403, 6404), [
        ("proof" + pad, base + pad) for pad in ("16", "32") for base in ("v6", "v5")
    ]),
}
# Reserve a separate pair for replication. Keep the original samples and
# gate intact, even when the replication goes the other way.
GROUPS["layout-repeat"] = (GROUPS["layout"][0], (6405, 6406), GROUPS["layout"][2])


def read(path, group="factors"):
    names, seeds, _ = GROUPS[group]
    samples = {}
    with path.open(newline="") as f:
        for row in csv.DictReader(f):
            seed, i = int(row["seed"]), int(row["round"])
            case, host = (row["route"], row["target"]), row["host"]
            key = (seed, i, case, host)
            expected = 80000 if case[0] == "depth" else (120000 if case[1] == "pause" else 600000)
            seconds = float(row["cpu_s"])
            if (key in samples or seed not in seeds or i not in range(12)
                    or case not in CASES or host not in names or int(row["n"]) != expected
                    or not isfinite(seconds) or seconds <= 0):
                raise ValueError(f"Invalid measurement {row}")
            samples[key] = seconds
    if len(samples) != 2*12*len(CASES)*len(names):
        raise ValueError("Expected two complete batches")
    return samples


def summarize(samples, group="factors"):
    _, seeds, pairs = GROUPS[group]
    for seed in seeds:
        for case in CASES:
            for host, base in pairs:
                vals = [samples[seed,i,case,host]/samples[seed,i,case,base] for i in range(12)]
                m = median(vals)
                yield [seed,*case,host,base,round(m,4),round(median(abs(x-m) for x in vals),4),
                       sum(x < 1 for x in vals),sum(x > 1.05 for x in vals)]


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("csv", type=Path)
    ap.add_argument("--group", choices=GROUPS, default="factors")
    args = ap.parse_args()
    data = read(args.csv, args.group)
    out = csv.writer(sys.stdout, lineterminator="\n")
    out.writerow(["seed","route","target","host","base","median","mad","wins","losses_gt5"])
    out.writerows(summarize(data, args.group))
