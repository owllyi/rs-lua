"""Paired ratios and per-opcode instruction attribution. Read from result folder."""
from pathlib import Path
from statistics import median
import sys
import csv

folder = Path(sys.argv[1])
with (folder / "time.csv").open() as f:
    samples = list(csv.DictReader(f))
t = {(r["host"],r["case"],r["seed"],int(r["round"])):float(r["cpu_ms"]) for r in samples}
if len(t) != 240 or len(samples) != len(t):
    raise ValueError("missing or duplicate samples")
with (folder / "trace.csv").open() as f:
    rows = list(csv.DictReader(f))
    with (folder.parent / "v62-machine" / "trace.csv").open() as g:
        rows.extend(r for r in csv.DictReader(g) if r["host"]=="lua")
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow("host case ir ratio1 ratio2 vs_c1 vs_c2 wins1 wins2".split())
for h in ("lua","control","direct","cold","split"):
    for case, path in (("p01","sum"), ("p06","array")):
        parts = [r for r in rows if r["host"]==h and r["case"]==path]
        if len(parts) != (2 if path=="sum" else 3):
            raise ValueError("invalid trace")
        def ratios(other, seed):
            return [t[h,case,seed,i]/t[other,case,seed,i] for i in range(12)]
        seeds = ["6271","6272"]
        writer.writerow([h,case,sum(int(r["ir"]) for r in parts),
                         *(round(median(ratios(other,s)),4) for other in ("control","lua") for s in seeds),
                         *(sum(v<1 for v in ratios("control",s)) for s in seeds)])
