"""Recompute paired ratios from recorded CPU seconds, or run in an empty folder."""
import csv
import itertools
import random
import statistics
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent
orders = list(itertools.permutations(range(3)))


def measure(name, seed, widths, hosts):
    rng = random.Random(seed)
    if name == "isolate":
        cases = "base read write reuse relink replace pad0 pad8 pad32 pad96".split()
        script = ROOT / "isolate.lua"
    else:
        cases = [f"gc_{mode}_{size}_new" for mode in ("inc", "gen", "stop")
                 for size in (16, 256, 4096)]
        cases.append("gc_inc_256_reuse")
        cases.extend(f"{kind}{width}" for kind in ("self", "alternate") for width in widths)
        script = ROOT / "probe.lua"
    with open(name + ".csv", "x", newline="") as output:
        writer = csv.writer(output, lineterminator="\n")
        writer.writerow(["case", "round", "c", "release", "pgo", "result"])
        for j in range(12):
            rng.shuffle(cases)
            for case in cases:
                n = 100000 if case.startswith("gc_") else 400000
                expected = n * (n + 3) // 2
                if case.startswith("gc_"):
                    size = int(case.split("_")[2])
                    expected += n // size * size
                elif case.startswith(("pad", "alternate", "self")):
                    expected = 1
                elif case == "read":
                    expected = 2 * n
                times = [None] * 3
                for i in orders[j % 6]:
                    result, t = subprocess.check_output(
                        [hosts[i], "-E", script, case, str(n)], text=True, timeout=15).split()
                    if int(result) != expected:
                        raise ValueError((case, hosts[i], result))
                    times[i] = t
                writer.writerow([case, j, *times, result])


def report(path):
    groups = defaultdict(list)
    with path.open() as data:
        for row in csv.DictReader(data):
            groups[row["case"]].append([float(row[k]) for k in ("c", "release", "pgo")])
    print(path.name, "C_ms Release_ms PGO_ms Release/C PGO/C")
    for case, rows in sorted(groups.items()):
        if len(rows) != 12:
            raise ValueError(case)
        times = [1000 * statistics.median(col) for col in zip(*rows)]
        ratios = [statistics.median(r[i] / r[0] for r in rows) for i in (1, 2)]
        print(case, *(f"{v:.3f}" for v in times + ratios))


if __name__ == "__main__":
    if len(sys.argv) not in (1, 4):
        raise SystemExit("review.py [C_LUA RELEASE PGO]")
    for batch, seed, widths in (("samples", 915, [1, 4, 16]), ("isolate", 915, []),
                                ("repeat", 927, [1, 2, 3, 4, 5, 16])):
        if len(sys.argv) == 4:
            measure(batch, seed, widths, sys.argv[1:])
        report((ROOT if len(sys.argv) == 1 else Path.cwd()) / (batch + ".csv"))
