"""Optimistic K=32 segment lengths. Counts opcode eligibility only."""
from pathlib import Path
import struct
import sys
from statistics import median

for file in sys.argv[1:]:
    lengths = []
    run = 0
    for word, in struct.iter_unpack('<I',Path(file).read_bytes()):
        if word & 127 in {0,1,2,5,7,21,34}:
            run += 1
            if run < 32:
                continue
        if run:
            lengths.append(run)
            run = 0
    if run:
        lengths.append(run)
    print(Path(file).name, len(lengths), sum(lengths), median(lengths),
          round(lengths.count(1)/len(lengths),4), max(lengths))
