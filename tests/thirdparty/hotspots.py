"""Run in the extracted rocks directory. Arguments are binary and output directory."""
import csv
from pathlib import Path
import subprocess
import sys
import tempfile

from fixture import fixed_decode
from runner import setup, restrict

exe, output = [Path(p).resolve(strict=True) for p in sys.argv[1:]]
patterns = {line.split()[0]: line.split()[1]
            for line in Path(__file__).with_name("cases").read_text().splitlines()}
for pkg in ("dkjson", "json.lua", "lunajson"):
    code = setup(pkg, patterns[pkg]) + ";" + fixed_decode() + """
local sum=0
for i=1,4500 do sum=sum+work() end
assert(sum==4500*528)
"""
    with tempfile.TemporaryDirectory(dir=".") as tmp:
        subprocess.run([exe, "-E", "-e", code], cwd=tmp, preexec_fn=restrict,
                       env={"LC_ALL": "C"}, timeout=60, check=True)
        report = subprocess.check_output(["gprof", "-p", "-b", exe, "gmon.out"],
                                         cwd=tmp, text=True)
    lines = [line.split(maxsplit=3) for line in report.splitlines()
             if line.strip() and line.strip()[0].isdigit()]
    assert lines and float(lines[0][0]) > 0
    with (output / f"{exe.name}-{pkg}.csv").open("w") as out:
        writer = csv.writer(out, lineterminator="\n")
        writer.writerow(["percent", "self_seconds", "symbol"])
        for pct, _, seconds, name in lines:
            if float(seconds):
                writer.writerow([pct, seconds, name])
