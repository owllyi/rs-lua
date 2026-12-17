"""Rotate old, intermediate and final builds, comparing the same sum."""
import csv
import itertools
import os
from statistics import median
import subprocess
import sys

if len(sys.argv) != 4:
    raise SystemExit("integer_pairs.py BEFORE INTERMEDIATE FINAL")
os.sched_setaffinity(0, {1})
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow(["round", "before", "intermediate", "final"])
source = ("local t=os.clock() local x=0 for i=1,10000000 do x=x+i end "
          "print(os.clock()-t,x)")
samples = []
for i, order in enumerate(list(itertools.permutations(range(3))) * 6):
    times = [0.0]*3
    for j in order:
        seconds, value = subprocess.check_output(
            [sys.argv[j+1], "-E", "-e", source], timeout=15).split()
        if int(value) != 50000005000000:
            raise RuntimeError((i, j, value))
        times[j] = float(seconds)
    if i >= 6:
        writer.writerow([i-5, *times])
        samples.append(times)
for j in (1, 2):
    ratios = sorted(row[j]/row[0] for row in samples)
    print(sys.argv[j+1], "median", median(ratios), "order10/21",
          ratios[9], ratios[20], file=sys.stderr)
