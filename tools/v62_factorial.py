"""Five-host paired CPU runs for Lua 5.5.1 and a two-factor Rust experiment."""
import csv
import os
from pathlib import Path
import random
import subprocess
import sys
import tempfile
from v5_matrix import pipelines, run
from v5_matrix_report import WORKLOADS

cpu, pack, luac, *paths = sys.argv[1:]
hosts = dict(zip(("c", "base", "lookup", "partition", "both"), map(Path, paths), strict=True))
os.sched_setaffinity(0, {int(cpu)})
scripts = pipelines(Path(pack).resolve())
expected = {}
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow("seed round case role result cpu_ms".split())
with tempfile.TemporaryDirectory() as tmp:
    path = Path(tmp)
    chunks = {}
    for name in ("scan", "growth"):
        chunks[name] = path / name
        subprocess.run([luac, "-o", chunks[name], f"tests/v62_{name}.lua"], check=True)
    for seed in (6261, 6262):
        rng = random.Random(seed)
        for i in range(12):
            cases = [*WORKLOADS, "scan", "growth"]
            rng.shuffle(cases)
            for case in cases:
                order = ("method byte submethod substring proxy hit plain bound".split()
                         if case == "scan" else "empty_run sized_run list_run reuse_run".split())
                rng.shuffle(order)
                for role in rng.sample(list(hosts), len(hosts)):
                    if case in chunks:
                        n = 200000 if case == "scan" else 60000
                        args = [hosts[role], "-E", chunks[case], str(n), *order]
                        lines = subprocess.check_output(args, text=True, timeout=40).splitlines()
                        data = []
                        for key, line in zip(order, lines, strict=True):
                            label, value, sec = line.split()
                            if label != key:
                                raise ValueError(line)
                            data.append((key, value, float(sec)*1000))
                    else:
                        value, ms, _ = run(hosts[role], case, scripts, path)
                        data = [(case, value, ms)]
                    for key, value, ms in data:
                        if ms <= 0 or expected.setdefault(key, value) != value:
                            raise ValueError((role, key, value))
                        writer.writerow([seed, i, key, role, value, ms])
            sys.stdout.flush()
