"""Run in the extracted rocks directory with absolute or relative Lua CLI paths."""
import csv
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from fixture import fixed_decode
from runner import setup, restrict

patterns = {line.split()[0]: line.split()[1]
            for line in Path(__file__).with_name("cases").read_text().splitlines()}
events = ["Ir", "Dr", "Dw", "Bc", "Bi"]
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow(["package", "binary", *events])
for pkg in ("json.lua", "dkjson", "lunajson"):
    initial = setup(pkg, patterns[pkg]) + ";" + fixed_decode() + "\nwork()\ncollectgarbage()\n"
    for path in sys.argv[1:]:
        exe = Path(path).resolve(strict=True)
        samples = []
        for n in (0, 12):
            code = initial + f"local s=0 for i=1,{n} do s=s+work() end assert(s==528*{n})"
            with tempfile.TemporaryDirectory(dir=".") as tmp:
                result = Path(tmp).resolve() / "counts"
                env = {k: os.environ[k] for k in ("PATH", "VALGRIND_LIB") if k in os.environ}
                subprocess.run(["valgrind", "--tool=cachegrind", "--cache-sim=yes",
                                "--branch-sim=yes", f"--cachegrind-out-file={result}",
                                exe, "-E", "-e", code], cwd=tmp, preexec_fn=restrict,
                               env=dict(env, LC_ALL="C"), timeout=60, check=True)
                lines = result.read_text().splitlines()
                keys = next(line.split()[1:] for line in lines if line.startswith("events:"))
                counts = next(line.split()[1:] for line in lines if line.startswith("summary:"))
                samples.append(dict(zip(keys, map(int, counts), strict=True)))
        writer.writerow([pkg, exe.name,
                         *(round((samples[1][k]-samples[0][k])/12) for k in events)])
        sys.stdout.flush()
