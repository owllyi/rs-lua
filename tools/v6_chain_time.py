"""Paired native CPU timings of the nine unchanged V6 chain scenarios."""
import argparse
import csv
import os
from pathlib import Path
import random
from statistics import median
import subprocess
import sys
import tempfile

from base_ir import ROOT

CLOCK = 'local fn=assert(loadfile(arg[1])); table.remove(arg,1); local t=os.clock(); fn(); print(os.clock()-t)'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for key in ("luac", "c", "v5"):
        parser.add_argument(key, type=Path)
    parser.add_argument("--cpu", required=True, type=int)
    parser.add_argument("--trial", action="store_true",
                        help="compare frozen V5 to a candidate instead of C to V5")
    args = parser.parse_args()
    labels = {"c": "v5", "v5": "trial"} if args.trial else {"c": "c", "v5": "v5"}
    os.sched_setaffinity(0, {args.cpu})
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(["seed", "round", "route", "target", "host", "n", "cpu_s"])
    with tempfile.TemporaryDirectory() as tmp:
        chunk = Path(tmp) / "chain.lc"
        subprocess.run([args.luac, "-o", chunk, ROOT / "tests/v6_chain.lua"], check=True)
        pairs = [(r, t) for r in ("hit", "delegate", "method") for t in ("lua", "host", "pause")]
        for seed in (6101, 6102):
            rng = random.Random(seed)
            ratios = {p: [] for p in pairs}
            for i in range(12):
                for route, target in rng.sample(pairs, len(pairs)):
                    n = 120000 if target == "pause" else 600000
                    times = {}
                    for host in rng.sample(["c", "v5"], 2):
                        p = subprocess.run([getattr(args, host), "-E", "-e", CLOCK, "-",
                                            chunk, str(n), route, target],
                                           stdin=subprocess.DEVNULL, capture_output=True,
                                           timeout=60, text=True, check=True)
                        result, calls, seconds = p.stdout.split()
                        if (p.stderr or int(result) != n*(n+1)//2 or float(seconds) <= 0
                                or int(calls) != (n if route == "method" else 0)):
                            raise ValueError((p.stdout, p.stderr))
                        times[host] = float(seconds)
                        writer.writerow([seed, i, route, target, labels[host], n, seconds])
                    ratios[route, target].append(times["v5"]/times["c"])
            for pair, values in ratios.items():
                print(seed, *pair, round(median(values), 3), file=sys.stderr)


if __name__ == "__main__":
    main()
