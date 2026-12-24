"""Callgrind exclusive counts for a verified pure Lua json.lua fixture."""
import collections
import csv
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

from v5_matrix import pipelines
from v62_cost import variants

pack, c, candidate = sys.argv[1:]
vg = Path(os.environ["VG_ROOT"])
os.environ["VALGRIND_LIB"] = str(vg / "libexec/valgrind")
scripts = dict(variants(pipelines(Path(pack).resolve())["json.lua"]))
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow(["case", "role", "symbol", "one", "five", "ir_per_batch"])
with tempfile.TemporaryDirectory() as tmp:
    path = Path(tmp) / "trace"
    for case in ("original", "reuse"):
        for role, binary in (("c", c), ("candidate", candidate)):
            pair = []
            for n in (1, 5):
                script = scripts[case].replace("for i=1,25 do", f"for i=1,{n} do")
                result = subprocess.check_output(
                    [vg / "bin/valgrind", "-q", "--tool=callgrind",
                     f"--callgrind-out-file={path}", binary, "-E", "-e", script],
                    cwd=tmp, timeout=60)
                if int(result.split()[1]) != n * 11118:
                    raise ValueError(result)
                data = subprocess.check_output([vg / "bin/callgrind_annotate",
                    "--threshold=100", "--auto=no", path], text=True)
                counts = collections.Counter()
                for row in data.splitlines():
                    match = re.match(r"\s*([\d,]+)\s+\([^)]*\)\s+(.*)", row)
                    if match:
                        symbol = match[2].split(" [")[0].removeprefix("???:")
                        counts[symbol] += int(match[1].replace(",", ""))
                if not counts["PROGRAM TOTALS"]:
                    raise ValueError("missing totals")
                pair.append(counts)
            x, y = pair
            for f in sorted(set(x) | set(y)):
                if y[f] != x[f]:
                    writer.writerow([case, role, f, x[f], y[f], (y[f]-x[f])/4])
