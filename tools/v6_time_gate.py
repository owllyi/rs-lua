"""Apply the V6 nine-chain CPU screen to raw paired times, before rounding.

This screen alone never approves a build. Layout controls, depth slope,
held-out workloads, correctness and platform checks remain independent.
"""
import argparse
from pathlib import Path
from statistics import median

from v6_factor_report import CASES, GROUPS, read


def assess(samples, group="proof"):
    _, seeds, pairs = GROUPS[group]
    for host, base in pairs:
        if not base.startswith("v5"):
            continue
        passed, regressions = [], []
        for case in CASES:
            if case[0] == "depth":
                continue
            name = "/".join(case)
            both = True
            for seed in seeds:
                ratios = [samples[seed, i, case, host] / samples[seed, i, case, base]
                          for i in range(12)]
                if sum(x > 1.05 for x in ratios) >= 10:
                    regressions.append(f"{name}@{seed}")
                if median(ratios) > 0.95 or sum(x < 1 for x in ratios) < 10:
                    both = False
            if both:
                passed.append(name)
        direct = "hit/lua" in passed
        crossing = any(x.endswith(("/host", "/pause")) for x in passed)
        yield host, base, passed, regressions, direct and crossing and not regressions


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("csv", type=Path)
    ap.add_argument("--group", choices=("proof", "layout", "layout-repeat", "decoder", "ownership", "boundary"), default="proof")
    args = ap.parse_args()
    samples = read(args.csv, args.group)
    for host, base, passed, regressions, ok in assess(samples, args.group):
        print(host, base, "PASS" if ok else "HOLD",
              "wins=" + (",".join(passed) or "none"),
              "regressions=" + (",".join(regressions) or "none"))


if __name__ == "__main__":
    main()
