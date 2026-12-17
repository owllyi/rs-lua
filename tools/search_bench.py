"""Compare search, coroutine and runtime microbenchmarks on three Lua builds."""
import argparse
import csv
from pathlib import Path
from statistics import median
import subprocess
import sys


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binaries", nargs=3, help="stock, baseline, candidate")
    cases = {
        "search_cost": ("plain", "pattern"),
        "resume_cost": ("single", "pair", "wrap"),
        "runtime_cost": ("vm", "call", "gc", "dense"),
        "dispatch_cost": ("returns", "fields"),
        "branch_mix": ("branches",),
        "register_cost": ("nilslots", "frames"),
        "architecture_cost": ("guards", "suspended", "tables"),
    }
    scripts = {mode: script for script, modes in cases.items() for mode in modes}
    parser.add_argument("mode", choices=scripts)
    args = parser.parse_args()
    case = scripts[args.mode]
    script = Path(__file__).resolve().parents[1] / "tests" / (case + ".lua")
    argument = "1000000" if case == "branch_mix" else args.mode
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(["round", "c", "before", "after", "checksum"])
    samples = []
    expected = None
    for i in range(12):
        row = [0.0] * 3
        order = [(i + k) % 3 for k in range(3)]
        for j in order[::1 if i % 2 else -1]:
            command = [args.binaries[j], "-E", script, argument]
            check, seconds = subprocess.check_output(command, text=True, timeout=60).split()
            if expected is None:
                expected = check
            row[j] = float(seconds)
            if check != expected or not 0 < row[j] < float("inf"):
                raise ValueError((command, check, expected, seconds))
        writer.writerow([i, *row, expected])
        samples.append(row)
    ratios = [median(row[2] / row[j] for row in samples) for j in (0, 1)]
    print(f"{args.mode} new/c={ratios[0]:.4f} new/before={ratios[1]:.4f}", file=sys.stderr)


if __name__ == "__main__":
    main()
