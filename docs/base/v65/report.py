import csv
from pathlib import Path
from statistics import median,geometric_mean
root=Path(__file__).parent
rows=list(csv.DictReader((root/"time.csv").open()))
d={(r["cpu"],r["round"],r["case"],r["host"]):float(r["ms"]) for r in rows}
assert len(d)==len(rows)==1960
business="dkjson json.lua lunajson lua-cjson orders callback".split()
names="main V6 direct call capture plus".split()
def ratio(case,h,b,cpu):
    return median(d[c,str(i),case,h]/d[c,str(i),case,b] for c in cpu for i in range(10))
for b in ("C","V6"):
    for cpu in ("2","3","23"):
        print("reference",b,"cpu",cpu,*names)
        for case in "p01 p04 p05 p06 p07 coroutine gc_inc gc_gen".split()+business:
            print(case,*(f"{ratio(case,h,b,cpu):.6f}" for h in names))
        print("business",*(f"{geometric_mean(ratio(k,h,b,cpu) for k in business):.5f}" for h in names))
