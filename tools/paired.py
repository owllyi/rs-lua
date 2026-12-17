"""Alternate C and Rust on one CPU. The runners emit a digest and CPU ns."""
import csv
import os
import statistics
import subprocess
import sys

HOST_CASES = {"H01": [0, 7000000], "E01": [1, 2000000],
              "E02": [2, 1000000], "E03": [3, 500000]}


def measure(programs, cases, path):
    cpu = int(os.getenv("BENCH_CPU", min(os.sched_getaffinity(0))))
    os.sched_setaffinity(0, {cpu})
    with open(path, "w", newline="") as out:
        writer = csv.writer(out, lineterminator="\n")
        writer.writerow(["case", "cpu", "pair", "order", "digest", "c_ns", "rust_ns"])
        for name, args in cases.items():
            c, rust = [], []
            for i in range(-2, 30):
                row = {}
                order = ("c", "rs") if i % 2 == 0 else ("rs", "c")
                for engine in order:
                    cmd = [programs[engine], *map(str, args)]
                    digest, ns = subprocess.check_output(cmd, timeout=30, text=True).split()
                    row[engine] = digest, int(ns)
                if row["c"][0] != row["rs"][0]:
                    raise ValueError((name, i, row))
                if i >= 0:
                    c.append(row["c"][1])
                    rust.append(row["rs"][1])
                    writer.writerow([name, cpu, i + 1, "-".join(order),
                                     row["c"][0], c[-1], rust[-1]])
            out.flush()
            ratios = sorted(r / b for b, r in zip(c, rust))
            # Distribution-free 95.72% interval for the paired median
            # when observations are independent, order statistics 10 and 21.
            print(f"{name}: C {statistics.median(c)/1e6:.3f} ms, "
                  f"Rust {statistics.median(rust)/1e6:.3f} ms, "
                  f"R/C {statistics.median(ratios):.4f} "
                  f"[{ratios[9]:.4f}, {ratios[20]:.4f}]", flush=True)


if __name__ == "__main__":
    measure({"c": sys.argv[1], "rs": sys.argv[2]}, HOST_CASES, sys.argv[3])
