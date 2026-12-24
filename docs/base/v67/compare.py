"""Recheck paired regressions without comparing ratios from different batches."""
import csv
from pathlib import Path
root=Path(__file__).resolve().parent
for file in ("paired","recheck","confirm-paired"):
    with (root/(file+".csv")).open() as f:
        ratios={(b,name,h):float(value) for b,level,name,h,ref,value in list(csv.reader(f))[1:]
                if level in ("case","total")}
    for h in sorted({k[2] for k in ratios}-{"C","repeat"}):
        name="core" if file=="recheck" else "extended"
        print(file,h,*(ratios[b,name,h] for b in ("0","1","all")))
        for b,k,host in ratios:
            if b=="0" and host==h and all(ratios[j,k,h]>1+max(.05,abs(ratios[j,k,"repeat"]-1)) for j in "01"):
                print("  recheck",k,ratios["0",k,h],ratios["1",k,h])
