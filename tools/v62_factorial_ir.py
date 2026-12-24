"""Callgrind long-short delta on the same bytecode in five binaries."""
import csv
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

luac, *paths = sys.argv[1:]
hosts = dict(zip(("c", "base", "lookup", "partition", "both"), paths, strict=True))
vg = Path(os.environ["VG_ROOT"])
os.environ["VALGRIND_LIB"] = str(vg / "libexec/valgrind")
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow(["case", *hosts])
with tempfile.TemporaryDirectory() as tmp:
    chunk = Path(tmp) / "chunk"
    trace = Path(tmp) / "trace"
    suites = [("scan", "byte method substring submethod hit proxy"),
                         ("growth", "empty_run list_run")]
    if os.getenv("V62_CONTROL"):
        suites = [("control", "sum array")]
    for suite, cases in suites:
        subprocess.run([luac, "-o", chunk, f"tests/v62_{suite}.lua"], check=True)
        for case in cases.split():
            row = [case]
            for binary in hosts.values():
                totals = []
                for n in ((1, 33) if case == "array" else (400, 8400)):
                    subprocess.check_output([vg / "bin/valgrind", "-q", "--tool=callgrind",
                        f"--callgrind-out-file={trace}", binary, "-E", chunk, str(n), case],
                        timeout=60)
                    totals.append(int(re.search(r"^summary: (\d+)", trace.read_text(), re.M)[1]))
                row.append((totals[1]-totals[0])/(8192 if case == "array" else 8000))
            writer.writerow(row)
            sys.stdout.flush()
