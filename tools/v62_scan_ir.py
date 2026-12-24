"""Callgrind slopes including process startup residual, separate from timing."""
import csv
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

luac, c, rs = sys.argv[1:4]
growth = sys.argv[4:] == ["growth"]
source = "tests/v62_growth.lua" if growth else "tests/v62_scan.lua"
names = ([k + "_" + mode for k in ("reuse", "empty", "sized", "list") for mode in ("run", "stop")]
         if growth else "plain bound hit proxy byte method explicit substring submethod reuse fresh".split())
vg = Path(os.environ["VG_ROOT"])
os.environ["VALGRIND_LIB"] = str(vg / "libexec/valgrind")
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow("case role short long slope".split())
with tempfile.TemporaryDirectory() as tmp:
    chunk = Path(tmp) / "scan.lc"
    trace = Path(tmp) / "trace"
    subprocess.run([luac, "-o", chunk, source], check=True)
    for case in names:
        for role, host in [("c", c), ("rs", rs)]:
            counts = []
            for n in (400, 8400):
                subprocess.check_output([vg / "bin/valgrind", "-q", "--tool=callgrind",
                    f"--callgrind-out-file={trace}", host, "-E", chunk, str(n), case], timeout=45)
                counts.append(int(re.search(r"^summary: (\d+)", trace.read_text(), re.M)[1]))
            writer.writerow([case, role, *counts, (counts[1] - counts[0]) / 8000])
