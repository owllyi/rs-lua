"""Paired ratios and per-opcode instruction attribution. Read from result folder."""
from pathlib import Path
from statistics import median
import sys
import csv

folder = Path(sys.argv[1])
datafile = sys.argv[2] if len(sys.argv)>2 else "time.csv"
with (folder / datafile).open() as f:
    samples = list(csv.DictReader(f))
t = {(r["host"],r["case"],r["seed"],int(r["round"])):float(r["cpu_ms"]) for r in samples}
if len(t) != 360 or len(samples) != len(t):
    raise ValueError("missing or duplicate samples")
with (folder / "trace.csv").open() as f:
    rows = list(csv.DictReader(f))
    with (folder.parent / "v62-machine" / "trace.csv").open() as g:
        rows.extend(r for r in csv.DictReader(g) if r["host"]=="lua")
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow("host case ir ratio1 ratio2 vs_c1 vs_c2 wins1 wins2".split())
for h in ("lua","base","lazy","outline","pair"):
    for case, path in (("p01","sum"), ("p06","array"),("float","none")):
        parts = [r for r in rows if r["host"]==h and r["case"]==path]
        if path!="none" and len(parts) != (2 if path=="sum" else 3):
            raise ValueError("invalid trace")
        def ratios(other, seed):
            return [t[h,case,seed,i]/t[other,case,seed,i] for i in range(12)]
        seeds = sorted({r["seed"] for r in samples})
        assert len(seeds)==2
        writer.writerow([h,case,sum(int(r["ir"]) for r in parts) if parts else "",
                         *(round(median(ratios(other,s)),4) for other in ("base","lua") for s in seeds),
                         *(sum(v<1 for v in ratios("base",s)) for s in seeds)])
