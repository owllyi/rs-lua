"""Run with BEFORE AFTER OUTPUT.csv, using two builds of string_api.c."""
import csv
import os
import statistics
import subprocess
import sys


def main(before, after, output):
    cpu = min(os.sched_getaffinity(0))
    os.sched_setaffinity(0, {cpu})
    ratios = []
    with open(output, "w", newline="") as stream:
        writer = csv.writer(stream, lineterminator="\n")
        writer.writerow(["round", "before_read", "after_read", "before_len", "after_len"])
        for i in range(34):
            times = [None, None]
            for j in ((0, 1) if i % 2 else (1, 0)):
                raw = subprocess.check_output([(before, after)[j]])
                times[j] = tuple(map(float, raw.split()))
            if i >= 4:
                (read_a, len_a), (read_b, len_b) = times
                writer.writerow([i - 3, read_a, read_b, len_a, len_b])
                ratios.append((read_b / read_a, len_b / len_a))
    print("tolstring, rawlen", [round(statistics.median(z), 4) for z in zip(*ratios)])


if __name__ == "__main__":
    main(*sys.argv[1:])
