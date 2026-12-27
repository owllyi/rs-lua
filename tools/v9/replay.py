"""Replay each core case once using the repetitions from a normal suite run."""
import csv
from pathlib import Path
import subprocess
import sys

exe, timing = sys.argv[1:]
source = (Path(__file__).resolve().parents[2] / "benchmarks/lua-suite/cases.lua").read_text()
seen = set()
with open(timing) as records:
    for row in csv.DictReader(records):
        key = row["case"]
        if key in seen:
            continue
        seen.add(key)
        if not key.isalpha():
            raise ValueError(key)
        script = f"local case,reps='{key}',{int(row['reps'])}\n" + source
        result = subprocess.run([exe, "-E", "-"], input=script, text=True,
                                capture_output=True, check=True, timeout=30)
        label, short, fits = result.stderr.split()
        if label != "capacity" or result.stdout.split()[:2] != [row["warm"], row["checksum"]]:
            raise ValueError(key)
        print(key, short, fits)
