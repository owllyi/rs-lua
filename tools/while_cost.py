"""Measure marginal instruction costs for Lua while loops with Cachegrind."""
import csv
import itertools
from pathlib import Path
import subprocess
import sys
import tempfile

cases = {"increment": "", "add": "s=s+i", "mask": "s=s+(i&3)",
         "lookup": "s=s+a[i&3]", "field": "s=s+a.x"}
events = ["Ir", "Dr", "Dw", "Bc", "Bi"]
writer = csv.writer(sys.stdout, lineterminator="\n")
def script(body, n, timed):
    timer = "local t=os.clock()" if timed else ""
    output = "print(os.clock()-t,i,s)" if timed else "print(i,s)"
    return f"""local a={{[0]=1,2,3,4,x=8}}
local i,s=0,0
{timer}
while i<{n} do i=i+1 {body} end
{output}"""


if sys.argv[1] == "--time":
    paths = sys.argv[2:]
    assert len(paths) == 3
    writer.writerow(["case", "round", "c", "before", "after", "sum"])
    for name, body in cases.items():
        code = script(body, 3000000, True)
        for i, order in enumerate(list(itertools.permutations(range(3))) * 3):
            times = [None]*3
            totals = set()
            for j in order:
                elapsed, count, total = subprocess.check_output(
                    [paths[j], "-E", "-e", code], text=True, timeout=20).split()
                assert count == "3000000"
                totals.add(total)
                times[j] = float(elapsed)
            assert len(totals) == 1
            if i >= 6:
                writer.writerow([name, i-5, *times, totals.pop()])
        sys.stdout.flush()
    sys.exit(0)


writer.writerow(["case", "binary", *events])
for name, body in cases.items():
    results = {}
    for binary in sys.argv[1:]:
        samples = []
        for n in (10000, 110000):
            code = script(body, n, False)
            with tempfile.TemporaryDirectory() as tmp:
                out = Path(tmp) / "cg"
                result = subprocess.check_output([
                    "valgrind", "--tool=cachegrind", "--cache-sim=yes",
                    "--branch-sim=yes", f"--cachegrind-out-file={out}",
                    binary, "-E", "-e", code], timeout=45)
                assert result == results.setdefault(n, result)
                lines = out.read_text().splitlines()
                keys = next(line.split()[1:] for line in lines if line.startswith("events:"))
                counts = next(line.split()[1:] for line in lines if line.startswith("summary:"))
                samples.append(dict(zip(keys, map(int, counts), strict=True)))
        writer.writerow([name, Path(binary).name,
                         *(round((samples[1][k]-samples[0][k])/100000, 3) for k in events)])
        sys.stdout.flush()
