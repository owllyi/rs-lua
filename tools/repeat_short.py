"""Diagnose sub-millisecond cases independently of the release gate."""
import argparse
import csv
from pathlib import Path
import statistics
import subprocess

ROOT = Path(__file__).resolve().parents[1]


def measure(binary, case, repeats):
    value, elapsed = subprocess.check_output(
        [binary.resolve(), "-E", "tests/repeat_short.lua", case, str(repeats)],
        cwd=ROOT, text=True, timeout=60,
    ).split()
    seconds = float(elapsed)
    if not 0 < seconds < float("inf"):
        raise ValueError((case, elapsed))
    return value, seconds


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("reference", "before", "after", "output"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    hosts = [("before", args.before), ("after", args.after)]
    with args.output.open("x", newline="") as output:
        writer = csv.writer(output, lineterminator="\n")
        writer.writerow(["case", "round", "result", "repeats", "before_s", "after_s"])
        for case in ("p01", "p05", "p07"):
            # The reference supplies the result only. Its execution time is
            # deliberately excluded from the paired Rust measurements.
            expected, _ = measure(args.reference, case, 1)
            ratios = []
            for i in range(12):
                times = {}
                for host, binary in (hosts if i % 2 == 0 else reversed(hosts)):
                    value, times[host] = measure(binary, case, 5000)
                    if value != expected:
                        raise ValueError((case, host, expected, value))
                writer.writerow([case, i, expected, 5000, times["before"], times["after"]])
                ratios.append(times["after"] / times["before"])
            print(case, "after/before", round(statistics.median(ratios), 4))


if __name__ == "__main__":
    main()
