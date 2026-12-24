import csv,sys
from statistics import median
from pathlib import Path
root=Path(__file__).parent
def read(path,keys,col):
    rows=list(csv.DictReader((root/path).open()))
    d={tuple(r[k] for k in keys.split()):float(r[col]) for r in rows}
    assert len(rows)==len(d)
    return d
t=read("time.csv","mode offset host cpu round","ms")
ir=read("ir.csv","mode offset host n","ir")
assert len(ir)==120 and len(t)==1600
w=csv.writer(sys.stdout,lineterminator="\n")
w.writerow("mode offset host ir_per_iter ns_per_iter cpu2_C cpu3_C pooled_C".split())
for m,k,h,n in ir:
    if n!="5000": continue
    cost=(ir[m,k,h,"25000"]-ir[m,k,h,n])/40000
    def vals(cpu):
        return [t[m,k,h,c,str(i)]/t[m,k,"C",c,str(i)] for c in cpu for i in range(10)]
    ns=median(t[m,k,h,c,str(i)] for c in "23" for i in range(10))*2.5
    w.writerow([m,k,h,round(cost,2),round(ns,2),*[round(median(vals(c)),3) for c in ("2","3","23")]])
trial=read("trial-ir.csv","mode offset host n","ir")
assert len(trial)==40
for m,k,h,n in trial:
    if n=="5000":
        w.writerow([m,k,h,round((trial[m,k,h,"25000"]-trial[m,k,h,n])/40000,2),"","","",""])
